//! GitHub may ask the public release client to wait. Keep deadlines local.
//! Never propagate response bodies, account details or signed download links.
use reqwest::header::{HeaderMap, RETRY_AFTER};
use std::{
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 86_400;

#[derive(Debug)]
pub(super) struct Limited(pub Duration);

impl fmt::Display for Limited {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GitHub 暂时限制检查更新，请稍后重试")
    }
}
impl std::error::Error for Limited {}

impl Limited {
    pub fn parse(headers: &HeaderMap, now: SystemTime) -> Option<Self> {
        let stamp = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
        let seconds = |key: &str| headers.get(key)?.to_str().ok()?.parse::<u64>().ok();
        let after = seconds(RETRY_AFTER.as_str()).filter(|v| (1..=DAY).contains(v));
        let reset = if seconds("x-ratelimit-remaining") == Some(0) {
            seconds("x-ratelimit-reset")
                .and_then(|r| r.checked_sub(stamp))
                .filter(|s| (1..=DAY).contains(s))
        } else {
            None
        };
        // HTTP timestamps have only second precision. Wait past the boundary.
        after.max(reset).map(|s| Self(Duration::from_secs(s + 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_credible_reset_times_and_delays_can_block_a_lookup() {
        let now = UNIX_EPOCH + Duration::from_secs(100);
        let mut h = HeaderMap::new();
        h.insert("x-ratelimit-reset", "4200".parse().unwrap());
        let wait = |h: &HeaderMap| Limited::parse(h, now).map(|x| x.0.as_secs());
        assert_eq!(wait(&h), None);
        h.insert("X-RateLimit-Remaining", "2".parse().unwrap());
        assert_eq!(wait(&h), None);
        h.insert("X-RateLimit-Remaining", "0".parse().unwrap());
        assert_eq!(wait(&h), Some(4101));
        h.insert(RETRY_AFTER, "10".parse().unwrap());
        assert_eq!(wait(&h), Some(4101));
        h.insert(RETRY_AFTER, "5500".parse().unwrap());
        assert_eq!(wait(&h), Some(5501));
        for s in ["99", "0", "abc", "-3", "18446744073709551615"] {
            h.insert("x-ratelimit-reset", s.parse().unwrap());
            assert_eq!(wait(&h), Some(5501));
        }
        for s in ["-1", "0", "86401", "9223372036854775807", "unknown"] {
            h.insert(RETRY_AFTER, s.parse().unwrap());
            assert_eq!(wait(&h), None);
        }
    }
}
