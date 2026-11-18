use std::time::{Duration, Instant};

const LEASE: Duration = Duration::from_secs(35);

#[cfg(target_os = "macos")]
mod assertion;
#[cfg(target_os = "macos")]
pub(crate) mod helper_cli;
#[cfg(target_os = "macos")]
mod lid;
#[cfg(target_os = "macos")]
mod service;
#[cfg(target_os = "macos")]
pub(crate) use service::{lid_status, reset, resume, start, status};

#[derive(Default)]
struct Policy {
    enabled: bool,
    working: Option<bool>,
    reset: bool,
}

impl Policy {
    fn enable(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.reset = false;
        }
    }

    fn observe(&mut self, working: Option<bool>) {
        self.working = working;
        if working == Some(false) {
            self.reset = false;
        }
    }

    fn reset(&mut self) {
        self.reset = self.enabled && self.working != Some(false);
    }

    fn resume(&mut self) {
        self.reset = false;
    }

    fn should_hold(&self) -> bool {
        self.enabled && self.working == Some(true) && !self.reset
    }

    fn lease_remaining(&self, confirmed: Instant, now: Instant) -> Option<Duration> {
        let remaining = LEASE.saturating_sub(now.saturating_duration_since(confirmed));
        (self.should_hold() && !remaining.is_zero()).then_some(remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::Policy;

    #[test]
    fn keep_awake_requires_opt_in_and_verified_work() {
        let mut policy = Policy::default();
        policy.reset();
        policy.observe(Some(true));
        assert!(!policy.should_hold());
        policy.enable(true);
        assert!(policy.should_hold());
        policy.observe(None);
        assert!(!policy.should_hold());
        policy.observe(Some(true));
        assert!(policy.should_hold());
        policy.observe(Some(false));
        assert!(!policy.should_hold());
    }

    #[test]
    fn keep_awake_lease_expires_without_new_core_activity() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut policy = Policy::default();
        policy.enable(true);
        policy.observe(Some(true));
        assert_eq!(policy.lease_remaining(start, start), Some(Duration::from_secs(35)));
        assert_eq!(
            policy.lease_remaining(start, start + Duration::from_secs(34)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(policy.lease_remaining(start, start + Duration::from_secs(35)), None);
        policy.reset();
        assert_eq!(policy.lease_remaining(start, start), None);
    }

    #[test]
    fn keep_awake_reset_survives_duplicate_events_and_disconnect() {
        let mut policy = Policy::default();
        policy.enable(true);
        policy.observe(Some(true));
        policy.reset();
        policy.observe(Some(true));
        policy.observe(None);
        policy.observe(Some(true));
        assert!(!policy.should_hold());
        policy.resume();
        assert!(policy.should_hold());
        policy.reset();
        policy.observe(Some(false));
        policy.observe(Some(true));
        assert!(policy.should_hold());
        policy.enable(false);
        assert!(!policy.should_hold());
    }
}
