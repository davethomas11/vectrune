use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub struct Spinner {
    hidden: bool,
    running: Arc<AtomicBool>,
    message: Arc<Mutex<String>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl Spinner {
    pub fn start(message: String) -> Self {
        let hidden = !io::stderr().is_terminal();
        let running = Arc::new(AtomicBool::new(!hidden));
        let msg = Arc::new(Mutex::new(message));

        let handle = if hidden {
            None
        } else {
            let running_bg = Arc::clone(&running);
            let msg_bg = Arc::clone(&msg);
            Some(thread::spawn(move || {
                let mut idx = 0usize;
                while running_bg.load(Ordering::Relaxed) {
                    let text = msg_bg.lock().map(|g| g.clone()).unwrap_or_default();
                    let mut err = io::stderr().lock();
                    let _ = write!(err, "\r\x1b[2K\x1b[36m{}\x1b[0m {}", FRAMES[idx], text);
                    let _ = err.flush();
                    drop(err);
                    idx = (idx + 1) % FRAMES.len();
                    thread::sleep(Duration::from_millis(120));
                }
            }))
        };

        Self {
            hidden,
            running,
            message: msg,
            handle: Mutex::new(handle),
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn set_message(&self, message: String) {
        if let Ok(mut guard) = self.message.lock() {
            *guard = message;
        }
    }

    fn stop_thread(&self) {
        self.running.store(false, Ordering::Relaxed);
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn finish_and_clear(&self) {
        self.stop_thread();
        if !self.hidden {
            let mut err = io::stderr().lock();
            let _ = write!(err, "\r\x1b[2K");
            let _ = err.flush();
        }
    }

    pub fn abandon(&self) {
        self.stop_thread();
        if !self.hidden {
            let mut err = io::stderr().lock();
            let _ = writeln!(err);
            let _ = err.flush();
        }
    }

    pub fn suspend<F, R>(&self, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        if !self.hidden {
            let mut err = io::stderr().lock();
            let _ = write!(err, "\r\x1b[2K");
            let _ = err.flush();
        }
        f()
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.stop_thread();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spinner_lifecycle_and_suspend_work() {
        let s = Spinner::start("working".to_string());
        s.set_message("still working".to_string());
        let val = s.suspend(|| 42);
        assert_eq!(val, 42);
        s.finish_and_clear();
        s.abandon();
    }
}
