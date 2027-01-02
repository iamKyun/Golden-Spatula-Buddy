//! Exactly one low-priority worker owns the scheduled GET. The mutex only
//! protects transitions, never the network operation or the timed wait.
use super::{
    playing, release, AppHandle, Manager, Phase, Release, Result, State, Updates, CURRENT,
};
use std::{
    ffi::OsString,
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(15 * 60);

#[derive(Default, PartialEq, Eq)]
enum Owner {
    #[default]
    None,
    Automatic,
    Manual,
}

#[derive(Default)]
pub(super) struct Schedule {
    enabled: bool,
    running: bool,
    due: Option<Instant>,
    limited: Option<Instant>,
    owner: Owner,
}

impl Schedule {
    pub(super) fn checking(&self) -> bool {
        self.owner == Owner::Automatic
    }

    fn enable(&mut self, enabled: bool) -> bool {
        self.enabled = enabled;
        if !enabled {
            self.cancel();
        }
        enabled && !self.running
    }

    pub(super) fn cancel(&mut self) {
        if self.checking() {
            self.owner = Owner::None;
        }
    }

    // Both checks have identical metadata and distribution. The user's
    // explicit request takes over this response even if auto is turned off.
    pub(super) fn adopt(&mut self) -> bool {
        if !self.checking() {
            return false;
        }
        self.owner = Owner::Manual;
        true
    }

    pub(super) fn success(&mut self) {
        self.limited = None;
        self.due = Some(Instant::now() + INTERVAL);
    }

    // The fallback can lag a release. Retry the primary API on its failure
    // schedule without letting a manual check bypass an explicit rate limit.
    pub(super) fn index_success(&mut self, wait: Option<Duration>) {
        self.defer(wait);
    }

    pub(super) fn retry(&mut self, err: &anyhow::Error) {
        self.defer(err.downcast_ref::<super::backoff::Limited>().map(|e| e.0));
    }

    fn defer(&mut self, wait: Option<Duration>) {
        let now = Instant::now();
        self.limited = self
            .limited
            .filter(|until| *until > now)
            .max(wait.and_then(|delay| now.checked_add(delay)));
        self.due = Some(self.limited.unwrap_or(now).max(now + RETRY));
    }

    pub(super) fn blocked(&self) -> Option<Duration> {
        self.limited?
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
    }
}

impl State {
    fn can_check(&self, playing: bool) -> bool {
        self.automatic.enabled
            && !playing
            && !self.busy()
            && self.phase != Phase::Ready
            && self.ready.is_none()
    }

    fn wait(&self, playing: bool, now: Instant) -> Option<Duration> {
        (self.can_check(playing) && self.automatic.owner == Owner::None).then(|| {
            self.automatic
                .due
                .map_or(Duration::ZERO, |due| due.saturating_duration_since(now))
        })
    }

    // No second scheduled GET can begin before this one returns. If the
    // owner was cleared, a later enable cannot make the stale result valid.
    fn wants_check(&self, playing: bool) -> bool {
        match self.automatic.owner {
            Owner::Automatic => self.can_check(playing),
            Owner::Manual => self.phase == Phase::Checking,
            Owner::None => false,
        }
    }

    fn finish(&mut self, result: Result<Release>, playing: bool) -> bool {
        let wanted = self.wants_check(playing);
        let owner = std::mem::take(&mut self.automatic.owner);
        if !wanted {
            // A discarded response may still carry a valid API retry deadline.
            let wait = match &result {
                Ok(release) => release.retry_after,
                Err(e) => e.downcast_ref::<super::backoff::Limited>().map(|e| e.0),
            };
            if let Some(delay) = wait.filter(|d| !d.is_zero()) {
                self.automatic.defer(Some(delay));
                return true;
            }
            return false;
        }
        match result {
            Ok(release) => self.checked(release),
            Err(e) if owner == Owner::Manual => self.failed(e),
            Err(e) => self.automatic.retry(&e),
        }
        true
    }
}

fn worker(app: AppHandle) {
    crate::low_priority();
    let updates = app.state::<Updates>();
    let mut state = updates.state.lock().unwrap();
    loop {
        if !state.automatic.enabled {
            state.automatic.running = false;
            return;
        }
        match state.wait(playing(&app), Instant::now()) {
            None => state = updates.wake.wait(state).unwrap(),
            Some(Duration::ZERO) => {
                state.automatic.owner = Owner::Automatic;
                let installed = state.installed;
                updates.publish(&app, &state);
                drop(state);
                let result = release::check_if(CURRENT, installed, || {
                    updates.state.lock().unwrap().wants_check(playing(&app))
                });
                state = updates.state.lock().unwrap();
                if state.finish(result, playing(&app)) {
                    updates.publish(&app, &state);
                }
            }
            Some(delay) => state = updates.wake.wait_timeout(state, delay).unwrap().0,
        }
    }
}

fn allowed(smoke: bool, mut args: impl Iterator<Item = OsString>) -> bool {
    !smoke && !args.any(|arg| arg == "--preview-stdin")
}

pub(crate) fn set_automatic(app: &AppHandle, enabled: bool) {
    if !allowed(cfg!(feature = "smoke"), std::env::args_os()) {
        return;
    }
    let updates = app.state::<Updates>();
    let mut state = updates.state.lock().unwrap();
    let was_checking = state.automatic.checking();
    if state.automatic.enable(enabled) {
        let client = app.clone();
        state.automatic.running = thread::Builder::new()
            .name("app-update-check".into())
            .spawn(move || worker(client))
            .is_ok();
    }
    if was_checking && !enabled {
        updates.publish(app, &state);
    } else {
        updates.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_update::{Job, Ready};
    use anyhow::anyhow;

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "更新说明".into(),
            asset: None,
            newer: true,
            from_index: false,
            retry_after: None,
        }
    }

    #[test]
    fn fallback_rechecks_the_api_soon_but_respects_its_rate_limit() {
        for wait in [None, Some(Duration::from_secs(60)), Some(RETRY * 3)] {
            let mut timer = Schedule::default();
            let before = Instant::now();
            timer.index_success(wait);
            let due = timer.due.unwrap();
            let delay = RETRY.max(wait.unwrap_or_default());
            assert!(due >= before + delay && due <= Instant::now() + delay);
            assert_eq!(timer.blocked().is_some(), wait.is_some());
            let limit = timer.limited;
            timer.index_success(None);
            assert_eq!(timer.limited, limit);
            timer.success();
            assert!(timer.blocked().is_none());
            assert!(timer.due.unwrap() >= before + INTERVAL);
        }
    }

    fn applying() -> State {
        let mut s = State::default();
        assert!(s.automatic.enable(true));
        s.automatic.running = true;
        s.automatic.owner = Owner::Automatic;
        s
    }

    #[test]
    fn smoke_and_stdin_previews_never_start_the_worker() {
        let ordinary = ["app.exe".into(), "--tray".into()];
        assert!(allowed(false, ordinary.clone().into_iter()));
        assert!(!allowed(true, ordinary.clone().into_iter()));
        assert!(!allowed(
            false,
            ordinary.into_iter().chain(["--preview-stdin".into()])
        ));
    }

    #[test]
    fn only_a_single_worker_checks_after_enable_and_success_waits_six_hours() {
        let mut s = State::default();
        let at = Instant::now();
        assert_eq!(s.wait(false, at), None);
        assert_eq!(s.snapshot(false)["checkedAt"], 0);
        assert!(s.automatic.enable(true));
        s.automatic.running = true;
        assert!(!s.automatic.enable(true));
        assert_eq!(s.wait(true, at), None);
        assert_eq!(s.wait(false, at), Some(Duration::ZERO));
        s.automatic.owner = Owner::Automatic;
        assert!(!s.busy());
        assert_eq!(s.snapshot(false)["automaticChecking"], true);
        assert_eq!(s.wait(false, at), None);
        assert!(s.finish(Ok(release("8.0.0")), false));
        assert!(s.checked_at > 0);
        assert_eq!(s.snapshot(false)["checkedAt"], s.checked_at);
        assert_eq!(s.snapshot(false)["automaticChecking"], false);
        assert_eq!(s.phase, Phase::Available);
        let due = s.automatic.due.unwrap();
        assert!(due >= at + Duration::from_secs(6 * 3600));
        assert!(due <= Instant::now() + Duration::from_secs(6 * 3600));
        assert_eq!(
            s.wait(false, due - Duration::from_secs(1)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(s.wait(true, due), None);
        assert_eq!(s.wait(false, due), Some(Duration::ZERO));
        assert!(!s.automatic.enable(true));
        assert_eq!(s.automatic.due, Some(due));
    }

    #[test]
    fn failures_are_silent_keep_the_last_release_and_retry_after_fifteen_minutes() {
        let mut s = applying();
        s.checked(release("8.0.0"));
        let mut previous = s.snapshot(false);
        previous["automaticChecking"] = false.into();
        let at = Instant::now();
        assert!(s.finish(Err(anyhow!("临时离线")), false));
        assert_eq!(s.snapshot(false), previous);
        let due = s.automatic.due.unwrap();
        assert!(due >= at + Duration::from_secs(15 * 60));
        assert!(due <= Instant::now() + Duration::from_secs(15 * 60));
        assert_eq!(s.wait(false, due), Some(Duration::ZERO));
        let mut fresh = applying();
        assert!(fresh.finish(Err(anyhow!("静默失败")), false));
        assert_eq!(fresh.phase, Phase::Idle);
        assert_eq!(fresh.checked_at, 0);
        assert!(fresh.message.is_empty());
    }

    #[test]
    fn check_limits_apply_to_manual_and_automatic_checks_without_hiding_available_updates(
    ) -> Result<()> {
        use crate::app_update::backoff::Limited;
        let mut s = applying();
        s.checked(release::fixture()?);
        let before = s.snapshot(false);
        let now = Instant::now();
        let wait = Duration::from_secs(2700);
        assert!(s.finish(Err(Limited(wait).into()), false));
        let data = s.snapshot(false);
        assert_eq!(data["version"], before["version"]);
        assert_eq!(data["checkedAt"], before["checkedAt"]);
        assert_eq!(data["phase"], "available");
        assert!(data["retryAt"].as_u64().unwrap() > s.checked_at);
        assert!(s.wait(false, now).unwrap() >= wait);
        assert!(s.start("checkAppUpdate", false).is_err());
        assert!(matches!(
            s.start("downloadAppUpdate", false)?,
            Job::Download(_)
        ));

        let mut manual = applying();
        assert!(matches!(manual.start("checkAppUpdate", false)?, Job::Adopt));
        assert!(manual.finish(Err(Limited(Duration::from_secs(5)).into()), false));
        assert_eq!(manual.phase, Phase::Error);
        assert!(manual.wait(false, now).unwrap() >= RETRY);
        assert!(manual.start("checkAppUpdate", false).is_err());
        manual.automatic.limited = Some(now);
        assert!(manual.snapshot(false)["retryAt"].is_null());
        assert!(matches!(
            manual.start("checkAppUpdate", false)?,
            Job::Check(_, None)
        ));
        manual.checked(release("8.0.0"));
        assert!(manual.automatic.limited.is_none());
        Ok(())
    }

    #[test]
    fn check_limit_keeps_an_existing_package_and_never_authorizes_install_during_play() -> Result<()>
    {
        let mut s = State {
            phase: Phase::Ready,
            installed: true,
            remote: Some(release::fixture()?),
            ready: Some(Ready {
                file: "stored.exe".into(),
                size: 3,
                hash: "test".into(),
            }),
            ..State::default()
        };
        assert!(matches!(
            s.start("checkAppUpdate", false)?,
            Job::Check(true, Some(_))
        ));
        s.failed(super::super::backoff::Limited(Duration::from_secs(60)).into());
        assert_eq!(s.phase, Phase::Ready);
        assert!(s.ready.is_some() && s.remote.is_some());
        assert!(s.start("installAppUpdate", true).is_err());
        assert!(s.start("checkAppUpdate", false).is_err());
        Ok(())
    }

    #[test]
    fn disable_and_short_matches_discard_inflight_results_even_after_resume() {
        let mut disabled = applying();
        disabled.automatic.enable(false);
        assert!(!disabled.automatic.checking());
        assert!(!disabled.automatic.enable(true));
        assert!(!disabled.finish(Ok(release("7.0.0")), false));
        assert_eq!(disabled.phase, Phase::Idle);
        assert_eq!(disabled.checked_at, 0);
        assert_eq!(disabled.wait(false, Instant::now()), Some(Duration::ZERO));

        let mut game = applying();
        game.automatic.cancel();
        assert!(!game.finish(Ok(release("7.0.0")), false));
        assert_eq!(game.checked_at, 0);
        assert_eq!(game.wait(true, Instant::now()), None);
        let mut changed_during_response = applying();
        changed_during_response.finish(Ok(release("8.0.0")), true);
        assert_eq!(changed_during_response.phase, Phase::Idle);
    }

    #[test]
    fn cancelled_check_discards_release_but_not_the_api_deadline() -> Result<()> {
        use super::super::backoff::Limited;
        let delay = Duration::from_secs(2050);
        for fallback in [true, false] {
            let mut state = applying();
            assert!(state.wants_check(false));
            assert!(!state.wants_check(true));
            state.automatic.cancel();
            assert!(!state.wants_check(false));
            let mut info = release::fixture()?;
            info.retry_after = Some(delay);
            info.from_index = true;
            let result = if fallback {
                Ok(info)
            } else {
                Err(Limited(delay).into())
            };
            assert!(state.finish(result, false));
            assert!(state.remote.is_none() && state.automatic.blocked().is_some());
            assert!(state.start("checkAppUpdate", false).is_err());
            assert!(state.wait(false, Instant::now()).unwrap() >= RETRY);
        }
        let mut manual = applying();
        assert!(matches!(manual.start("checkAppUpdate", false)?, Job::Adopt));
        assert!(manual.wants_check(true));
        Ok(())
    }

    #[test]
    fn manual_check_adopts_the_get_and_resets_the_schedule() -> Result<()> {
        let mut s = applying();
        assert!(matches!(s.start("checkAppUpdate", false)?, Job::Adopt));
        assert!(s.busy());
        assert!(!s.automatic.checking());
        assert!(s.start("checkAppUpdate", false).is_err());
        s.automatic.enable(false);
        assert!(s.finish(Ok(release("8.0.0")), true));
        assert_eq!(s.phase, Phase::Available);
        let due = s.automatic.due.unwrap();
        assert_eq!(s.wait(false, due), None);
        s.automatic.enable(true);
        assert_eq!(s.wait(false, due), Some(Duration::ZERO));
        let mut failed = applying();
        failed.start("checkAppUpdate", false)?;
        assert!(failed.finish(Err(anyhow!("无法访问发布页")), false));
        assert_eq!(failed.phase, Phase::Error);
        assert_eq!(failed.message, "无法访问发布页");
        let retry = failed.automatic.due.unwrap();
        assert!(matches!(
            failed.start("checkAppUpdate", false)?,
            Job::Check(_, None)
        ));
        assert_eq!(failed.wait(false, retry), None);
        failed.checked(release("9.0.0"));
        assert!(failed.automatic.due.unwrap() > retry);
        assert!(failed.message.contains("更新包"));
        let mut cancelled = applying();
        cancelled.automatic.enable(false);
        assert!(matches!(
            cancelled.start("checkAppUpdate", false)?,
            Job::Check(_, None)
        ));
        cancelled.checked(release("8.0.0"));
        cancelled.automatic.enable(true);
        assert!(!cancelled.finish(Ok(release("7.0.0")), false));
        assert_eq!(cancelled.snapshot(false)["version"], "8.0.0");
        Ok(())
    }

    #[test]
    fn manual_download_cancels_the_scheduled_response() -> Result<()> {
        let mut s = applying();
        s.checked(release::fixture()?);
        let previous = s.snapshot(false);
        assert!(matches!(
            s.start("downloadAppUpdate", false)?,
            Job::Download(_)
        ));
        assert!(!s.automatic.checking());
        assert!(!s.finish(Ok(release("9.0.0")), false));
        assert_eq!(s.phase, Phase::Downloading);
        assert_eq!(s.snapshot(false)["name"], previous["name"]);
        assert_eq!(s.snapshot(false)["version"], previous["version"]);
        Ok(())
    }

    #[test]
    fn downloading_installing_and_confirmation_are_protected() -> Result<()> {
        let mut s = applying();
        s.installed = true;
        s.remote = Some(release("8.0.0"));
        s.phase = Phase::Downloading;
        assert_eq!(s.wait(false, Instant::now()), None);
        s.finish(Ok(release("9.0.0")), false);
        assert_eq!(s.phase, Phase::Downloading);
        assert_eq!(s.snapshot(false)["version"], "8.0.0");
        s.phase = Phase::Ready;
        s.ready = Some(Ready {
            file: "ready.exe".into(),
            size: 3,
            hash: "test".into(),
        });
        let ready = s.snapshot(false);
        assert_eq!(s.wait(false, Instant::now()), None);
        s.automatic.owner = Owner::Automatic;
        s.finish(Ok(release("9.0.0")), false);
        assert_eq!(s.snapshot(false), ready);
        assert!(s.ready.is_some());
        assert!(matches!(
            s.start("installAppUpdate", false)?,
            Job::Install(_)
        ));
        assert_eq!(s.wait(false, Instant::now()), None);
        Ok(())
    }
}
