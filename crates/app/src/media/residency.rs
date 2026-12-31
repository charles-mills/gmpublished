//! Account for shared media at its owner. Only host-side reservations and
//! pixel storage affect speculation. GPU payloads have separate device limits.
use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use tokio::sync::watch;

const HOST_TARGET: u64 = 256 * 1024 * 1024;
static HOST: LazyLock<watch::Sender<Host>> = LazyLock::new(|| watch::channel(Host::default()).0);

#[derive(Default)]
struct Host {
    committed: u64,
    pressured: bool,
}

impl Host {
    // Serialize only the byte count and the two watermarks. Wake the app on
    // transitions, including releases made by a worker after the view closed.
    fn adjust(&mut self, add: u64, remove: u64) -> bool {
        self.committed = self.committed + add - remove;
        let previous = self.pressured;
        // The gap exceeds the 48 MiB reclaimed by one cache trim.
        if self.committed >= HOST_TARGET * 85 / 100 {
            self.pressured = true;
        } else if self.committed <= HOST_TARGET * 65 / 100 {
            self.pressured = false;
        }
        previous != self.pressured
    }
}

pub fn pressure() -> iced::Subscription<bool> {
    iced::Subscription::run(|| {
        let mut rx = HOST.subscribe();
        if rx.borrow().pressured {
            rx.mark_changed();
        }
        futures::stream::unfold(rx, |mut rx| async move {
            rx.changed().await.ok()?;
            let pressured = rx.borrow_and_update().pressured;
            Some((pressured, rx))
        })
    })
}

pub static PIXELS: Pool = Pool::new(true);
pub static TEXTURE_WORK: Pool = Pool::new(true);
pub static DECODED_TEXTURES: Pool = Pool::new(true);
pub static MODEL_IMAGES: Pool = Pool::new(false);
pub static STAGING: Pool = Pool::new(false);

#[derive(Debug)]
pub struct Pool {
    host: bool,
    live: AtomicU64,
    peak: AtomicU64,
}

impl Pool {
    const fn new(host: bool) -> Self {
        Self {
            host,
            live: AtomicU64::new(0),
            peak: AtomicU64::new(0),
        }
    }

    pub(crate) fn acquire(&'static self, bytes: u64) -> Lease {
        let live = self.live.fetch_add(bytes, Relaxed) + bytes;
        self.peak.fetch_max(live, Relaxed);
        if self.host {
            HOST.send_if_modified(|state| state.adjust(bytes, 0));
        }
        Lease { pool: self, bytes }
    }

    pub(crate) fn pixels(&'static self, data: Vec<u8>) -> bytes::Bytes {
        struct Pixels {
            data: Vec<u8>,
            _lease: Lease,
        }
        impl AsRef<[u8]> for Pixels {
            fn as_ref(&self) -> &[u8] {
                &self.data
            }
        }
        let lease = self.acquire(data.capacity() as u64);
        bytes::Bytes::from_owner(Pixels {
            data,
            _lease: lease,
        })
    }
}

#[derive(Debug)]
pub struct Lease {
    pool: &'static Pool,
    bytes: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.pool.live.fetch_sub(self.bytes, Relaxed);
        if self.pool.host {
            HOST.send_if_modified(|state| state.adjust(0, self.bytes));
        }
    }
}

pub fn log_snapshot() {
    for (class, pool) in [
        ("thumbnail RGBA", &PIXELS),
        ("texture work reservations", &TEXTURE_WORK),
        ("decoded texture admissions", &DECODED_TEXTURES),
        ("model image payloads", &MODEL_IMAGES),
        ("model upload staging", &STAGING),
    ] {
        log::debug!(
            "resource bytes {class}: live={} peak={}",
            pool.live.load(Relaxed),
            pool.peak.load(Relaxed)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_trim_alone_does_not_restart_speculation() {
        let mut host = Host::default();
        let mib = 1024 * 1024;
        assert!(!host.adjust(64 * mib, 0));
        assert!(host.adjust(154 * mib, 0));
        assert!(!host.adjust(0, 48 * mib));
        assert!(host.pressured);
        assert!(host.adjust(0, 154 * mib));
        assert!(!host.pressured);
        assert!(!host.adjust(0, 16 * mib));
        assert_eq!(host.committed, 0);
    }

    #[test]
    fn pixel_charges_survive_eviction_until_the_last_handle_drops() {
        static POOL: Pool = Pool::new(false);
        for _ in 0..20 {
            let pixels = POOL.pixels(vec![0; 256]);
            let handle = iced::widget::image::Handle::from_rgba(8, 8, pixels.clone());
            let visible = handle.clone();
            drop((pixels, handle));
            assert_eq!(POOL.live.load(Relaxed), 256);
            drop(visible);
            assert_eq!(POOL.live.load(Relaxed), 0);
        }
        assert_eq!(POOL.peak.load(Relaxed), 256);
    }
}
