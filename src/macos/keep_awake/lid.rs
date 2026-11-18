use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{App, Task};

const SOCKET: &str = "/var/run/dev.herdr.lid-override.sock";
const UNAVAILABLE: u8 = 5;

#[derive(Default)]
pub(super) struct LidRequest {
    until: Mutex<Option<Instant>>,
    status: AtomicU8,
}

impl LidRequest {
    pub(super) fn set(&self, until: Option<Instant>) {
        *self.until.lock().unwrap() = until;
    }

    pub(super) fn status(&self) -> &'static str {
        match self.status.load(Ordering::Relaxed) {
            1 => "active",
            2 => "battery_cutoff",
            3 => "thermal_cutoff",
            4 => "power_unknown",
            UNAVAILABLE => "helper_unavailable",
            6 => "external_override",
            _ => "idle",
        }
    }

    pub(super) fn start(self: &Arc<Self>, cx: &App) -> Task<()> {
        let request = self.clone();
        cx.spawn(async move |cx| {
            let mut sent = false;
            loop {
                let request = request.clone();
                sent = cx.background_executor().spawn(async move { request.poll(sent) }).await;
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
    }

    fn poll(&self, sent: bool) -> bool {
        let wanted = self.until.lock().unwrap().is_some_and(|until| until > Instant::now());
        if wanted || sent {
            let status = call(wanted).unwrap_or(UNAVAILABLE);
            self.status.store(status, Ordering::Relaxed);
            if !wanted {
                return status == UNAVAILABLE;
            }
        } else {
            self.status.store(0, Ordering::Relaxed);
        }
        wanted
    }
}

fn call(wanted: bool) -> std::io::Result<u8> {
    let mut stream = UnixStream::connect(SOCKET)?;
    let mut uid = 0;
    let mut gid = 0;
    // The helper is a system LaunchDaemon. Accept replies only from root.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 || uid != 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.write_all(&[u8::from(wanted)])?;
    let mut response = [0];
    stream.read_exact(&mut response)?;
    Ok(response[0])
}
