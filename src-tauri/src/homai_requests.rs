//! Window-scoped request cancellation, including cancellation before IPC starts.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

const RETENTION: Duration = Duration::from_secs(600);
const MAX_REQUESTS: usize = 1024;
type Key = (String, String);

enum Request {
    Running(oneshot::Sender<()>),
    Closed(Instant),
}

#[derive(Default)]
pub struct Requests {
    entries: HashMap<Key, Request>,
}

impl Requests {
    fn prune(&mut self) {
        self.entries.retain(|_, value| match value {
            Request::Running(_) => true,
            Request::Closed(at) => at.elapsed() < RETENTION,
        });
    }

    pub fn start(&mut self, window: &str, id: &str) -> Result<oneshot::Receiver<()>, String> {
        validate_id(id)?;
        self.prune();
        let key = (window.to_owned(), id.to_owned());
        if self.entries.contains_key(&key) {
            return Err(
                "Request already running, completed or cancelled; use a new request ID".into(),
            );
        }
        if self.entries.len() >= MAX_REQUESTS {
            return Err("Too many recent Homai requests; retry later".into());
        }
        let (sender, receiver) = oneshot::channel();
        self.entries.insert(key, Request::Running(sender));
        Ok(receiver)
    }

    pub fn cancel(&mut self, window: &str, id: &str) -> Result<(), String> {
        validate_id(id)?;
        self.prune();
        let key = (window.to_owned(), id.to_owned());
        if !self.entries.contains_key(&key) && self.entries.len() >= MAX_REQUESTS {
            return Err("Too many recent Homai requests; retry later".into());
        }
        // Retain the ID so an IPC call arriving after Stop cannot start work.
        if let Some(Request::Running(sender)) =
            self.entries.insert(key, Request::Closed(Instant::now()))
        {
            let _ = sender.send(());
        }
        Ok(())
    }

    pub fn finish(&mut self, window: &str, id: &str) {
        let key = (window.to_owned(), id.to_owned());
        if let Some(entry) = self.entries.get_mut(&key) {
            *entry = Request::Closed(Instant::now());
        }
    }
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 {
        Err("Invalid request ID".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_before_start_prevents_late_work() {
        let mut requests = Requests::default();
        requests.cancel("main", "request").unwrap();
        assert!(requests.start("main", "request").is_err());
        assert!(requests.start("other-window", "request").is_ok());
    }

    #[test]
    fn stop_signals_once_and_finished_ids_cannot_restart() {
        let mut requests = Requests::default();
        let mut receiver = requests.start("main", "request").unwrap();
        assert!(requests.start("main", "request").is_err());
        requests.cancel("main", "request").unwrap();
        assert_eq!(receiver.try_recv(), Ok(()));
        requests.cancel("main", "request").unwrap();
        requests.finish("main", "request");
        assert!(requests.start("main", "request").is_err());
        let _receiver = requests.start("main", "next").unwrap();
        requests.finish("main", "next");
        assert!(requests.start("main", "next").is_err());
    }

    #[test]
    fn retention_is_bounded_without_evicting_running_requests() {
        let mut requests = Requests::default();
        let mut receiver = requests.start("main", "running").unwrap();
        for i in 1..MAX_REQUESTS {
            requests.cancel("main", &i.to_string()).unwrap();
        }
        assert!(requests.start("main", "overflow").is_err());
        assert!(requests.cancel("main", "overflow").is_err());
        requests.cancel("main", "running").unwrap();
        assert_eq!(receiver.try_recv(), Ok(()));
        requests.entries.insert(
            ("main".into(), "expired".into()),
            Request::Closed(Instant::now() - RETENTION),
        );
        requests.prune();
        assert!(!requests
            .entries
            .contains_key(&("main".into(), "expired".into())));
        assert!(requests.cancel("main", "").is_err());
    }
}
