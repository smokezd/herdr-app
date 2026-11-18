use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::{App, Global, Task};

use super::{LEASE, Policy, assertion::Assertion, lid::LidRequest};
use crate::hc::{Core, EventLines, Stream};

const RENEW_AFTER: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Controller {
    policy: Policy,
    hold: Option<(Assertion, Instant)>,
    confirmed: Option<Instant>,
    attempted: Option<Instant>,
    task: Option<Task<()>>,
    lid: Arc<LidRequest>,
    lid_enabled: bool,
    lid_task: Option<Task<()>>,
}

impl Global for Controller {}

impl Controller {
    fn reconcile(&mut self) {
        let now = Instant::now();
        let lease = self
            .confirmed
            .and_then(|confirmed| self.policy.lease_remaining(confirmed, now));
        self.lid
            .set(lease.filter(|_| self.lid_enabled).map(|remaining| now + remaining));
        let Some(remaining) = lease else {
            self.hold = None;
            self.attempted = None;
            return;
        };
        if self
            .attempted
            .is_some_and(|last| now.duration_since(last) < RENEW_AFTER)
        {
            return;
        }
        self.attempted = Some(now);
        match Assertion::acquire(remaining) {
            Ok(assertion) => self.hold = Some((assertion, now + remaining)),
            Err(error) => tracing::warn!("{error}"),
        }
    }
}

struct Feed {
    core: Arc<Core>,
    channel: u32,
    events: async_channel::Receiver<Stream>,
    lines: EventLines,
    last_seen: Instant,
}

impl Feed {
    fn open(core: Arc<Core>) -> anyhow::Result<Self> {
        let (channel, events, snapshot) = core.subscribe()?;
        Ok(Self {
            core,
            channel,
            events,
            lines: EventLines::new(&snapshot),
            last_seen: Instant::now(),
        })
    }

    fn working(&mut self) -> (Option<(bool, Instant)>, bool) {
        // Reset ends at zero even if the next agent starts in the same event batch.
        let mut saw_idle = !self.lines.has_local_work();
        while let Ok(event) = self.events.try_recv() {
            let Stream::Data(bytes) = event else {
                return (None, saw_idle);
            };
            self.last_seen = Instant::now();
            self.lines
                .push_observing(&bytes, |lines| saw_idle |= !lines.has_local_work());
            self.core.credit(self.channel, bytes.len());
        }
        self.lines.take_seen();
        // Core sends a heartbeat every 15s while the subscription is quiet.
        let working = (!self.events.is_closed() && self.last_seen.elapsed() < LEASE)
            .then(|| (self.lines.has_local_work(), self.last_seen));
        (working, saw_idle)
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.core.detach(self.channel);
    }
}

#[derive(Default)]
struct Monitor {
    mtime: Option<SystemTime>,
    enabled: bool,
    lid_enabled: bool,
    core: Option<Arc<Core>>,
    feed: Option<Feed>,
}

impl Monitor {
    fn poll(&mut self) -> (bool, bool, Option<(bool, Instant)>, bool) {
        let mtime = std::fs::metadata(crate::settings::path())
            .and_then(|m| m.modified())
            .ok();
        if mtime != self.mtime {
            self.mtime = mtime;
            let person = mtime
                .and_then(|_| crate::settings::load_person().ok())
                .unwrap_or_default();
            self.enabled = person.keep_awake_while_agents_work;
            self.lid_enabled = person.keep_awake_with_lid_closed;
        }
        if !self.enabled {
            self.feed = None;
            return (false, false, None, false);
        }

        if self.feed.is_none() {
            if self.core.is_none() {
                self.core = Core::connect().ok();
            }
            if let Some(core) = self.core.clone() {
                self.feed = Feed::open(core).ok();
                if self.feed.is_none() {
                    self.core = None;
                }
            }
        }
        let (working, saw_idle) = self.feed.as_mut().map_or((None, false), Feed::working);
        if working.is_none() {
            self.feed = None;
        }
        (true, self.lid_enabled, working, saw_idle)
    }
}

pub(crate) fn start(core: Arc<Core>, cx: &mut App) {
    if cx.has_global::<Controller>() {
        return;
    }
    let task = cx.spawn(async move |cx| {
        let mut monitor = Monitor {
            core: Some(core),
            ..Monitor::default()
        };
        let mut previous = None;
        loop {
            let (next, (enabled, lid_enabled, working, saw_idle)) = cx
                .background_executor()
                .spawn(async move {
                    let sample = monitor.poll();
                    (monitor, sample)
                })
                .await;
            monitor = next;
            let (working, confirmed) = working.map_or((None, None), |(working, seen)| (Some(working), Some(seen)));
            let sample = (enabled, lid_enabled, working, confirmed);
            if previous != Some(sample) || (saw_idle && working == Some(true)) {
                previous = Some(sample);
                cx.update(|cx| {
                    let controller = cx.global_mut::<Controller>();
                    controller.policy.enable(enabled);
                    controller.lid_enabled = lid_enabled;
                    if saw_idle {
                        controller.policy.observe(Some(false));
                    }
                    controller.policy.observe(working);
                    controller.confirmed = confirmed;
                    controller.reconcile();
                });
            }
            cx.background_executor().timer(Duration::from_millis(500)).await;
        }
    });
    let lid = Arc::new(LidRequest::default());
    let lid_task = lid.start(cx);
    cx.set_global(Controller {
        task: Some(task),
        lid,
        lid_task: Some(lid_task),
        ..Controller::default()
    });
    cx.on_app_quit(|cx| {
        let controller = cx.global_mut::<Controller>();
        controller.task.take();
        controller.lid.set(None);
        controller.lid_task.take();
        controller.hold.take();
        async {}
    })
    .detach();
}

pub(crate) fn reset(cx: &mut App) {
    if cx.has_global::<Controller>() {
        let controller = cx.global_mut::<Controller>();
        controller.policy.reset();
        controller.reconcile();
    }
}

pub(crate) fn resume(cx: &mut App) {
    if cx.has_global::<Controller>() {
        let controller = cx.global_mut::<Controller>();
        controller.policy.resume();
        controller.attempted = None;
        controller.reconcile();
    }
}

pub(crate) fn lid_status(cx: &App) -> &'static str {
    cx.try_global::<Controller>()
        .filter(|controller| controller.lid_enabled)
        .map_or("off", |controller| controller.lid.status())
}

pub(crate) fn status(cx: &App) -> &'static str {
    let Some(controller) = cx.try_global::<Controller>() else {
        return "off";
    };
    if !controller.policy.enabled {
        return "off";
    }
    if controller
        .hold
        .as_ref()
        .is_some_and(|(_, expiry)| *expiry > Instant::now())
    {
        "active_idle_only"
    } else if controller.attempted.is_some() {
        "unavailable"
    } else if controller.policy.reset {
        "reset"
    } else if controller.policy.working.is_none() {
        "waiting_for_core"
    } else {
        "idle"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_awake_heartbeat_renews_a_quiet_live_feed() {
        let (sender, events) = async_channel::unbounded();
        let previous = Instant::now() - LEASE;
        let mut feed = Feed {
            core: crate::hc::offline(),
            channel: 1,
            events,
            last_seen: previous,
            lines: EventLines::new(&serde_json::json!({"terminals": [
                {"address": "t1", "state": "live", "pid": 42, "status": {"state": "working"}}
            ]})),
        };
        assert_eq!(feed.working().0, None);
        sender
            .try_send(Stream::Data(
                b"{\"method\":\"heartbeat\",\"params\":{\"seq\":7}}\n".to_vec(),
            ))
            .unwrap();
        let (working, confirmed) = feed.working().0.unwrap();
        assert!(working);
        assert!(confirmed > previous);
        drop(sender);
        assert_eq!(feed.working().0, None);
    }
}
