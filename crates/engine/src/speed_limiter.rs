use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

#[derive(Clone)]
pub struct SpeedLimiter {
    /// Bytes per second limit (`0` = unlimited).
    limit_bps: Arc<AtomicU64>,
    state: Arc<Mutex<BucketState>>,
}

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

impl SpeedLimiter {
    pub fn new(limit_bps: u64) -> Self {
        Self {
            limit_bps: Arc::new(AtomicU64::new(limit_bps)),
            state: Arc::new(Mutex::new(BucketState {
                tokens: limit_bps as f64,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn set_limit_bps(&self, limit_bps: u64) {
        self.limit_bps.store(limit_bps, Ordering::Relaxed);
    }

    pub fn limit_bps(&self) -> u64 {
        self.limit_bps.load(Ordering::Relaxed)
    }

    pub async fn acquire(&self, bytes: usize) {
        let rate = self.limit_bps.load(Ordering::Relaxed);
        if rate == 0 || bytes == 0 {
            return;
        }

        let need = bytes as f64;
        loop {
            let sleep_dur = {
                let mut st = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(st.last_refill).as_secs_f64();
                st.last_refill = now;
                let cap = (rate as f64).max(need);
                st.tokens = (st.tokens + elapsed * rate as f64).min(cap);

                if st.tokens >= need {
                    st.tokens -= need;
                    return;
                }
                let deficit = need - st.tokens;
                Duration::from_secs_f64((deficit / rate as f64).max(0.005))
            };
            tokio::time::sleep(sleep_dur).await;
        }
    }
}
