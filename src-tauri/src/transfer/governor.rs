//! One connection budget per account. Measure bytes delivered by actual jobs.
use crate::common::{Mode, Settings};
use parking_lot::Mutex;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub(super) struct Governor {
    pub limit: usize,
    cap: usize,
    adaptive: bool,
    last_sample: Instant,
    last_window: Instant,
    useful: u64,
    window_bytes: u64,
    previous: u64,
    stable: u32,
    cooldown: Option<Instant>,
    probing: bool,
    pub history: VecDeque<u64>,
    pub speed: u64,
    pub throttled: bool,
}
impl Governor {
    pub fn new(now: Instant, p: &Settings) -> Self {
        let cap = p.concurrency().2;
        let adaptive = p.mode == Mode::Auto;
        Self {
            limit: if adaptive { cap.min(4) } else { cap },
            cap,
            adaptive,
            last_sample: now,
            last_window: now,
            useful: 0,
            window_bytes: 0,
            previous: 0,
            stable: 0,
            cooldown: None,
            probing: false,
            history: VecDeque::new(),
            speed: 0,
            throttled: false,
        }
    }
    pub fn configure(&mut self, p: &Settings) {
        let cap = p.concurrency().2;
        let adaptive = p.mode == Mode::Auto;
        if self.adaptive != adaptive || self.cap != cap {
            self.adaptive = adaptive;
            self.cap = cap;
            self.limit = if adaptive { cap.min(4) } else { cap };
            self.previous = 0;
            self.probing = false;
            self.stable = 0;
        }
    }
    pub fn busy(&mut self, now: Instant) {
        if !self.throttled {
            self.limit = self.limit.div_ceil(2);
            self.throttled = true;
        }
        self.cooldown = Some(now + Duration::from_secs(15));
        self.previous = 0;
        self.probing = false;
        self.stable = 0;
    }
    pub fn tick(&mut self, now: Instant, delta: u64, occupied: usize) {
        self.useful += delta;
        self.window_bytes += delta;
        let t = now.duration_since(self.last_sample).as_secs_f64();
        if t >= 1.0 {
            self.speed = (self.useful as f64 / t).round() as u64;
            self.useful = 0;
            self.last_sample = now;
            self.history.push_back(self.speed);
            if self.history.len() > 60 {
                self.history.pop_front();
            }
        }
        let window = now.duration_since(self.last_window).as_secs_f64();
        if window < 5.0 {
            return;
        }
        let rate = (self.window_bytes as f64 / window) as u64;
        self.window_bytes = 0;
        self.last_window = now;
        if self.cooldown.is_some_and(|t| now < t) {
            return;
        }
        self.cooldown = None;
        self.throttled = false;
        if !self.adaptive {
            self.limit = (self.limit + 2).min(self.cap);
            return;
        }
        if occupied == 0 || rate == 0 {
            self.previous = 0;
            self.probing = false;
            return;
        }
        if occupied < self.limit {
            self.previous = rate;
            self.probing = false;
            return;
        }
        // Back off if an extra pair of connections adds contention. Probe again
        // after a few stable windows, since CDN routes and competing use change.
        let gain = rate as f64 / self.previous.max(1) as f64;
        if self.previous > 0 && (gain < 0.84 || (self.probing && gain < 1.04)) {
            self.limit = self.limit.saturating_sub(2).max(1);
            self.cooldown = Some(now + Duration::from_secs(10));
            self.stable = 0;
            self.probing = false;
        } else if self.limit < self.cap && (self.previous == 0 || gain > 1.07 || self.stable >= 3) {
            self.limit = (self.limit + 2).min(self.cap);
            self.probing = true;
            self.stable = 0;
        } else {
            self.stable += 1;
            self.probing = false;
        }
        self.previous = rate;
    }
}

// Allocate in rounds, so a single large download cannot exclude small ones.
pub(super) fn distribute(demand: &[usize], mut budget: usize) -> Vec<usize> {
    let mut requests = vec![0; demand.len()];
    while budget > 0 {
        let before = budget;
        for (got, need) in requests.iter_mut().zip(demand) {
            if budget > 0 && *got < *need {
                *got += 1;
                budget -= 1
            }
        }
        if before == budget {
            break;
        }
    }
    requests
}

pub(super) struct Pacer(Mutex<Instant>);
impl Pacer {
    pub fn new() -> Self {
        Self(Mutex::new(Instant::now()))
    }
    pub async fn pace(&self, bytes: usize, settings: &parking_lot::RwLock<Settings>) {
        let rate = {
            let p = settings.read();
            if p.mode != Mode::Limited {
                return;
            }
            p.speed_limit * 1024
        };
        let due = {
            let mut p = self.0.lock();
            *p = (*p).max(Instant::now()) + Duration::from_secs_f64(bytes as f64 / rate as f64);
            *p
        };
        tokio::time::sleep_until(due.into()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distributes_without_exceeding_demand_or_budget() {
        assert_eq!(distribute(&[32, 2, 1, 15], 10), [4, 2, 1, 3]);
        assert_eq!(distribute(&[1, 1, 1], 2), [1, 1, 0]);
        assert_eq!(distribute(&[1, 0, 2], 32), [1, 0, 2]);
        assert!(distribute(&[], 32).is_empty());
    }
    #[test]
    fn learns_from_useful_bytes_and_backs_off_under_load() {
        let start = Instant::now();
        let t = |s| start + Duration::from_secs(s);
        let mut g = Governor::new(start, &Settings::default());
        g.tick(t(5), 500000, 4);
        assert_eq!(g.limit, 6);
        g.tick(t(10), 800000, 6);
        assert_eq!(g.limit, 8);
        g.tick(t(15), 770000, 8);
        assert_eq!(g.limit, 6);
        g.busy(t(16));
        g.busy(t(17));
        assert_eq!(g.limit, 3);
        g.tick(t(25), 100000, 3);
        assert_eq!(g.limit, 3);
        g.tick(t(33), 200000, 3);
        assert_eq!(g.limit, 5);
        assert!(!g.throttled);
    }
    #[test]
    fn manual_mode_keeps_a_hard_cap() {
        let t = Instant::now();
        let mut g = Governor::new(
            t,
            &Settings {
                mode: Mode::Manual,
                ceiling: 9,
                ..Default::default()
            },
        );
        for n in 1..70 {
            g.tick(t + Duration::from_secs(n), 100, 9)
        }
        assert_eq!(g.limit, 9);
        assert_eq!(g.history.len(), 60);
    }
}
