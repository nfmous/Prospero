use std::{backtrace::Backtrace,fs::{self,OpenOptions},io::Write,panic::{self,PanicHookInfo},time::{SystemTime,UNIX_EPOCH}};

use crate::data_dir;

fn timestamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|time|time.as_secs()).unwrap_or(0)
}

fn append(line:&str) {
    let path=data_dir().join("diagnostics").join("prospero.log");
    if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
    if let Ok(mut file)=OpenOptions::new().create(true).append(true).open(path){let _=writeln!(file,"{line}");}
}

pub fn install_panic_hook() {
    let previous=panic::take_hook();
    panic::set_hook(Box::new(move |info:&PanicHookInfo<'_>| {
        let thread=std::thread::current();
        let location=info.location().map(|place|format!("{}:{}:{}",place.file(),place.line(),place.column())).unwrap_or_else(||"unknown".into());
        append(&format!("\n[{}] panic pid={} thread={} at {}: {}\n{}",timestamp(),std::process::id(),thread.name().unwrap_or("unnamed"),location,info,Backtrace::force_capture()));
        previous(info);
    }));
}

pub fn record_previous_run() {
    let marker=data_dir().join(".last-run.json");
    if let Ok(contents)=fs::read_to_string(marker){append(&format!("[{}] prior run did not clear its crash marker: {}",timestamp(),contents.chars().take(1000).collect::<String>()));}
    append(&format!("[{}] dev start pid={} version={}",timestamp(),std::process::id(),env!("CARGO_PKG_VERSION")));
}

pub fn record(event:&str) {
    append(&format!("[{}] {event}",timestamp()));
}
