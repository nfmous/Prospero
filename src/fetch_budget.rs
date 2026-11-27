use std::{collections::VecDeque, time::{Duration, Instant}};

// Leave five requests of headroom in each rolling five-minute window.
const WINDOW: Duration = Duration::from_secs(300);
const MAX_REQUESTS: usize = 95;
const SPACING: Duration = Duration::from_millis(3200);

pub struct FetchBudget {
    sent: VecDeque<Instant>,
    pending: VecDeque<(usize, u64)>,
    blocked_until: Option<Instant>,
    last_served: Option<usize>,
}

impl FetchBudget {
    pub fn new() -> Self { Self { sent: VecDeque::new(), pending: VecDeque::new(), blocked_until: None, last_served: None } }

    pub fn enqueue(&mut self, session: usize, request: u64) {
        if !self.pending.iter().any(|item| *item == (session, request)) {
            self.pending.push_back((session, request));
        }
    }

    pub fn remove_session(&mut self, session: usize) {
        self.pending.retain(|(id, _)| *id != session);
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
        self.blocked_until.map(|until| until.saturating_duration_since(now).as_secs()).unwrap_or(0)
    }

    pub fn retry_after(&mut self, seconds: u64) {
        let until = Instant::now() + Duration::from_secs(seconds.min(3600));
        self.blocked_until = Some(self.blocked_until.map_or(until, |old| old.max(until)));
    }

    pub fn next_due(&self, now: Instant) -> Option<Instant> {
        if self.pending.is_empty() { return None; }
        let mut due = now;
        if let Some(until) = self.blocked_until { due = due.max(until); }
        if let Some(last) = self.sent.back() { due = due.max(*last + SPACING); }
        if self.sent.len() >= MAX_REQUESTS {
            if let Some(oldest) = self.sent.front() { due = due.max(*oldest + WINDOW); }
        }
        Some(due)
    }

    pub fn pop_ready(&mut self, now: Instant) -> Option<(usize, u64)> {
        while self.sent.front().is_some_and(|oldest| now.duration_since(*oldest) >= WINDOW) { self.sent.pop_front(); }
        if self.next_due(now)? > now { return None; }
        let index = self.pending.iter().position(|(id, _)| Some(*id) != self.last_served).unwrap_or(0);
        let request = self.pending.remove(index)?;
        self.sent.push_back(now);
        self.last_served = Some(request.0);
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
            if budget.pop_ready(at).is_some() { sent.push(at.duration_since(start).as_secs()); }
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
        assert_eq!(budget.pending_for(1), 1);
        assert_eq!(budget.next_session(), Some(2));
        assert_eq!(budget.pop_ready(start + SPACING), Some((2, 20)));
        assert_eq!(budget.next_session(), Some(1));
    }
}
