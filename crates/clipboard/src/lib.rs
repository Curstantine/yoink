use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::Sender;
use plugin::extract_urls_from_text;
use tracing::debug;

pub struct ClipboardWatcher {
    enabled: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ClipboardWatcher {
    pub fn start(enabled_initial: bool, url_tx: Sender<Vec<String>>) -> Self {
        let enabled = Arc::new(AtomicBool::new(enabled_initial));
        let stop = Arc::new(AtomicBool::new(false));

        let enabled_bg = enabled.clone();
        let stop_bg = stop.clone();

        let handle = thread::Builder::new()
            .name("yoink-clipboard".to_string())
            .spawn(move || {
                let mut last_seen = String::new();
                while !stop_bg.load(Ordering::Relaxed) {
                    if enabled_bg.load(Ordering::Relaxed) {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            if let Ok(text) = cb.get_text() {
                                if text != last_seen {
                                    last_seen = text.clone();
                                    let urls = extract_urls_from_text(&text);
                                    if !urls.is_empty() {
                                        debug!("Clipboard detected {} URL(s)", urls.len());
                                        let _ = url_tx.send(urls);
                                    }
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(600));
                }
            })
            .ok();

        Self {
            enabled,
            stop,
            handle,
        }
    }

    pub fn set_enabled(&self, val: bool) {
        self.enabled.store(val, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn get_text() -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    pub fn set_text(text: &str) -> bool {
        arboard::Clipboard::new()
            .and_then(|mut cb| cb.set_text(text.to_string()))
            .is_ok()
    }
}

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
