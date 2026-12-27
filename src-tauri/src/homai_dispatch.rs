//! Cancellation is nonblocking; writes and interrupt cleanup remain serialized.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

#[derive(Default)]
pub struct Dispatch {
    cancelled: AtomicBool,
    sent: Mutex<bool>,
}

/// Owned by one PTY session; closing it releases state after in-flight cleanup.
#[derive(Default)]
pub struct SessionState {
    pub execution: tokio::sync::Mutex<()>,
    pub uncertain: AtomicBool,
}

impl Dispatch {
    pub fn ensure_active(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err("Terminal action cancelled before dispatch".into())
        } else {
            Ok(())
        }
    }

    /// Called only on a blocking worker. The PTY marks sent after validation.
    pub fn write<T>(
        &self,
        operation: impl FnOnce(&mut bool) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut sent = self.sent.lock().map_err(|e| e.to_string())?;
        self.ensure_active()?;
        operation(&mut sent)
    }

    /// True means dispatched or still uncertain because a writer owns the gate.
    pub fn cancel(&self) -> bool {
        self.cancelled.store(true, Ordering::Release);
        match self.sent.try_lock() {
            Ok(sent) => *sent,
            Err(_) => true,
        }
    }

    /// Called on a blocking worker after cancel; waits for any in-flight write.
    pub fn cleanup(&self, operation: impl FnOnce(bool)) -> Result<(), String> {
        let sent = self.sent.lock().map_err(|e| e.to_string())?;
        operation(*sent);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{mpsc, Arc},
        time::Duration,
    };

    #[test]
    fn cancel_before_dispatch_never_runs_a_later_writer() {
        let dispatch = Dispatch::default();
        assert!(!dispatch.cancel());
        assert!(dispatch
            .write::<()>(|_| panic!("Cancelled writer ran"))
            .is_err());
        dispatch.cleanup(|sent| assert!(!sent)).unwrap();
    }

    #[test]
    fn cancellation_does_not_wait_for_a_blocked_writer_and_rejects_queued_writes() {
        let dispatch = Arc::new(Dispatch::default());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let writer_dispatch = dispatch.clone();
        let writer = std::thread::spawn(move || {
            writer_dispatch.write(|sent| {
                *sent = true;
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                Ok(())
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let (cancel_tx, cancel_rx) = mpsc::channel();
        let cancel_dispatch = dispatch.clone();
        let cancel = std::thread::spawn(move || cancel_tx.send(cancel_dispatch.cancel()).unwrap());
        assert!(cancel_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("Cancellation must not wait for PTY I/O"));
        let queued_dispatch = dispatch.clone();
        let queued = std::thread::spawn(move || {
            queued_dispatch.write::<()>(|_| panic!("Queued cancelled write ran"))
        });
        release_tx.send(()).unwrap();
        writer.join().unwrap().unwrap();
        cancel.join().unwrap();
        assert!(queued.join().unwrap().is_err());
        dispatch.cleanup(|sent| assert!(sent)).unwrap();
    }
}
