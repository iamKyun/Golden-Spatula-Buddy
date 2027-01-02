//! Progress for application downloads. No timers or extra threads.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Progress {
    pub size: u64,
    pub received: u64,
    pub bytes_per_second: Option<u64>,
}

impl Progress {
    pub fn start(size: u64) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    pub fn verified(size: u64) -> Self {
        Self {
            received: size,
            ..Self::start(size)
        }
    }

    #[cfg(test)]
    pub fn percent(self) -> u8 {
        (self.received.saturating_mul(100) / self.size.max(1)).min(100) as u8
    }
}

pub(crate) struct Meter {
    started: Instant,
    last: Progress,
    emitted_at: Duration,
    sample: (Duration, u64),
}

impl Meter {
    pub fn new(size: u64) -> Self {
        Self {
            started: Instant::now(),
            last: Progress::start(size),
            emitted_at: Duration::ZERO,
            sample: (Duration::ZERO, 0),
        }
    }

    pub fn received(&mut self, count: u64) -> Option<Progress> {
        self.observe(count, self.started.elapsed())
    }

    fn observe(&mut self, count: u64, elapsed: Duration) -> Option<Progress> {
        // The owner publishes the last update only after verifying EOF and the digest.
        if count <= self.last.received || count >= self.last.size {
            return None;
        }
        let since = elapsed.saturating_sub(self.emitted_at);
        let delta = count - self.last.received;
        // Report new bytes on a slow connection even if a whole percentage point
        // takes a minute. Don't send WebView release notes on every network read.
        if self.last.received > 0
            && (since < Duration::from_millis(200)
                || (delta < (self.last.size / 100).max(1) && since < Duration::from_secs(2)))
        {
            return None;
        }
        let (start, bytes) = self.sample;
        let period = elapsed.saturating_sub(start);
        if period >= Duration::from_secs(1) {
            self.last.bytes_per_second = Some(
                ((count - bytes) as f64 / period.as_secs_f64())
                    .round()
                    .max(1.) as u64,
            );
            self.sample = (elapsed, count);
        }
        self.last.received = count;
        self.emitted_at = elapsed;
        Some(self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_connection_reports_bytes_even_below_one_percent() {
        let mut meter = Meter::new(32 << 20);
        let first = meter.observe(512, Duration::ZERO).unwrap();
        assert_eq!((first.percent(), first.bytes_per_second), (0, None));
        assert!(meter.observe(1024, Duration::from_millis(1999)).is_none());
        let p = meter.observe(8192, Duration::from_secs(2)).unwrap();
        assert_eq!(
            (p.received, p.percent(), p.bytes_per_second),
            (8192, 0, Some(4096))
        );
        assert!(meter.observe(8192, Duration::from_secs(4)).is_none());
        let p = meter.observe(8193, Duration::from_secs(5)).unwrap();
        assert_eq!(p.bytes_per_second, Some(1));
        let p = meter.observe(16385, Duration::from_secs(7)).unwrap();
        assert_eq!(p.bytes_per_second, Some(4096));
    }

    #[test]
    fn fast_connections_are_throttled_and_cannot_claim_completion() {
        let mut meter = Meter::new(1000);
        assert_eq!(
            meter
                .observe(125, Duration::from_millis(10))
                .unwrap()
                .percent(),
            12
        );
        assert!(meter.observe(800, Duration::from_millis(180)).is_none());
        assert_eq!(
            meter
                .observe(999, Duration::from_millis(210))
                .unwrap()
                .percent(),
            99
        );
        for count in [0, 999, 1000, 1001] {
            assert!(meter.observe(count, Duration::from_secs(3)).is_none());
        }
        assert_eq!(Progress::verified(1000).percent(), 100);
        assert_eq!(Progress::start(0).percent(), 0);
    }
}
