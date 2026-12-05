use std::{collections::VecDeque, time::{Duration, Instant}};

// Leave five requests of headroom in each rolling five-minute window.
const WINDOW: Duration = Duration::from_secs(300);
const MAX_REQUESTS: usize = 95;
const MINUTE: Duration = Duration::from_secs(60);
const MAX_PER_MINUTE: usize = 19;
const SPACING: Duration = Duration::from_millis(300);
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

pub struct FetchBudget {
    sent: VecDeque<Instant>,
    pending: VecDeque<(usize, u64)>,
    blocked_until: Option<Instant>,
    last_served: Option<usize>,
    in_flight: Option<(usize, u64, Instant)>,
}

impl FetchBudget {
    pub fn new() -> Self { Self { sent: VecDeque::new(), pending: VecDeque::new(), blocked_until: None, last_served: None, in_flight: None } }

    pub fn enqueue(&mut self, session: usize, request: u64) {
        if !self.pending.iter().any(|item| *item == (session, request)) {
            self.pending.push_back((session, request));
        }
    }

    pub fn remove_session(&mut self, session: usize) {
        self.pending.retain(|(id, _)| *id != session);
        if self.in_flight.is_some_and(|(id,_,_)|id==session){self.in_flight=None;}
    }

    pub fn clear_pending(&mut self) { self.pending.clear(); }

    pub fn pending_for(&self, session: usize) -> usize {
        self.pending.iter().filter(|(id, _)| *id == session).count()
    }

    pub fn next_session(&self) -> Option<usize> {
        self.pending.iter().find(|(id, _)| Some(*id) != self.last_served)
            .or_else(|| self.pending.front()).map(|(id, _)| *id)
    }

    pub fn recent_ages_ms(&self, now: Instant) -> Vec<u128> {
        self.sent.iter().filter_map(|at| {
            let age = now.saturating_duration_since(*at);
            (age < Duration::from_secs(60)).then_some(age.as_millis())
        }).collect()
    }

    pub fn pending_total(&self) -> usize { self.pending.len() }

    pub fn blocked_seconds(&self, now: Instant) -> u64 {
        self.blocked_until.map(|until| until.saturating_duration_since(now).as_millis().div_ceil(1000) as u64).unwrap_or(0)
    }

    pub fn retry_after(&mut self, seconds: u64) {
        let until = Instant::now() + Duration::from_secs(seconds.min(3600));
        self.blocked_until = Some(self.blocked_until.map_or(until, |old| old.max(until)));
    }

    pub fn finished(&mut self, session:usize, request:u64, policies:&[(String,String)]) {
        if !self.in_flight.is_some_and(|(id,number,_)|id==session&&number==request){return}
        self.in_flight=None;
        for (limits,states) in policies {
            for (limit,state) in limits.split(',').zip(states.split(',')) {
                let fields:Vec<_>=limit.trim().split(':').filter_map(|part|part.parse::<usize>().ok()).collect();
                let used:Vec<_>=state.trim().split(':').filter_map(|part|part.parse::<usize>().ok()).collect();
                if fields.len()!=3||used.len()!=3||fields[1]!=used[1]||fields[0]==0{continue}
                if used[2]>0{self.retry_after(used[2] as u64);}
                let reserve=if fields[0]>=100{5}else{1};
                if used[0].saturating_add(reserve)>=fields[0] {
                    self.retry_after(fields[1].min(3600) as u64);
                }
            }
        }
    }

    pub fn next_due(&self, now: Instant) -> Option<Instant> {
        if self.pending.is_empty() { return None; }
        if let Some((_,_,started))=self.in_flight {return Some(started+FETCH_TIMEOUT)}
        let mut due = now;
        if let Some(until) = self.blocked_until { due = due.max(until); }
        if let Some(last)=self.sent.back(){due=due.max(*last+SPACING)}
        let minute_sent=self.sent.iter().filter(|at|now.saturating_duration_since(**at)<MINUTE).count();
        if minute_sent>=MAX_PER_MINUTE{if let Some(oldest)=self.sent.iter().find(|at|now.saturating_duration_since(**at)<MINUTE){due=due.max(*oldest+MINUTE)}}
        if self.sent.len() >= MAX_REQUESTS {
            if let Some(oldest) = self.sent.front() { due = due.max(*oldest + WINDOW); }
        }
        Some(due)
    }

    pub fn pop_ready(&mut self, now: Instant) -> Option<(usize, u64)> {
        while self.sent.front().is_some_and(|oldest| now.duration_since(*oldest) >= WINDOW) { self.sent.pop_front(); }
        if self.in_flight.is_some_and(|(_,_,started)|now.saturating_duration_since(started)>=FETCH_TIMEOUT){self.in_flight=None;}
        if self.next_due(now)? > now { return None; }
        let index = self.pending.iter().position(|(id, _)| Some(*id) != self.last_served).unwrap_or(0);
        let request = self.pending.remove(index)?;
        self.sent.push_back(now);
        self.last_served = Some(request.0);
        self.in_flight=Some((request.0,request.1,now));
        Some(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spaces_requests_and_preserves_queue_order() {
        let mut budget = FetchBudget::new();
        budget.enqueue(1, 1);
        budget.enqueue(2, 1);
        assert_eq!(budget.pop_ready(Instant::now()), Some((1, 1)));
        assert!(budget.pop_ready(Instant::now()).is_none());
        assert_eq!(budget.pending.front(), Some(&(2, 1)));
    }

    #[test]
    fn never_sends_twenty_within_one_minute() {
        let mut budget = FetchBudget::new();
        for request in 0..30 { budget.enqueue(1, request); }
        let start = Instant::now();
        let mut sent = Vec::new();
        while let Some(at) = budget.next_due(start) {
            if at >= start + Duration::from_secs(60) { break; }
            if let Some((session,request))=budget.pop_ready(at) {
                sent.push(at.duration_since(start).as_secs());
                budget.finished(session,request,&[]);
            }
        }
        assert_eq!(sent.len(), 19);
        assert_eq!(sent[0], 0);
        assert_eq!(sent[18], 57);
    }

    #[test]
    fn next_search_rotates_when_multiple_searches_wait() {
        let mut budget = FetchBudget::new();
        budget.enqueue(1, 10);
        budget.enqueue(1, 11);
        budget.enqueue(2, 20);
        assert_eq!(budget.next_session(), Some(1));
        let start = Instant::now();
        assert_eq!(budget.pop_ready(start), Some((1, 10)));
        budget.finished(1,10,&[]);
        assert_eq!(budget.pending_for(1), 1);
        assert_eq!(budget.next_session(), Some(2));
        assert_eq!(budget.pop_ready(start + SPACING), Some((2, 20)));
        assert_eq!(budget.next_session(), Some(1));
    }
}
