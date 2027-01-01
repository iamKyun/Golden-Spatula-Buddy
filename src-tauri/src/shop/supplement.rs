//! Windows OCR supplements only the unknown labels in the newest live strip.
//! No capture, application state, model, UI or network access on this thread.
use super::{parse, Pixels, Reader, Region, Strip};
use std::{
    sync::{mpsc, Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};
use windows::{
    core::h,
    Globalization::Language,
    Media::Ocr::OcrEngine,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

// Two normal probes, or several fast probes. A late answer must wait for the
// next full read rather than identify a slot in a later, potentially new shop.
const MAX_AGE: Duration = Duration::from_millis(450);
type Answers = [Option<String>; 5];
type Keys = [(String, String)];

pub(super) struct Row {
    pub(super) bytes: Vec<u8>,
    pub(super) width: usize,
    pub(super) bgra: bool,
    pub(super) area: Region,
    pub(super) scale: usize,
    pub(super) boost: bool,
}
impl Row {
    // Keep only the narrow name rows; the D3D texture is unmapped at the
    // end of the current probe. Do not retain portraits or the full board.
    pub(super) fn missing(b: &Pixels, strip: &Strip) -> Vec<Self> {
        let mut rows = Vec::with_capacity(2);
        if let Some(row) = Self::names(b, strip, true) {
            rows.push(row);
        }
        for (area, scale, boost) in [
            (Region(235, 804, 899, 1000), 3750, true),
            (Region(246, 844, 886, 998), 4850, false),
        ] {
            if strip.rail.is_some() && boost {
                continue;
            }
            let (x, y, w, height) = area.bounds(b);
            let mut bytes = vec![0; b.width * height * 4];
            for v in 0..height {
                let from = (y + v) * b.stride + x * 4;
                let to = (v * b.width + x) * 4;
                bytes[to..to + w * 4].copy_from_slice(&b.data[from..from + w * 4]);
            }
            rows.push(Self {
                bytes,
                width: b.width,
                bgra: b.bgra,
                area: Region(area.0, 0, area.2, 1000),
                scale,
                boost,
            });
        }
        rows
    }

    pub(super) fn read(
        &self,
        engine: &OcrEngine,
        keys: &Keys,
        strip: &mut Strip,
    ) -> anyhow::Result<()> {
        let image = Pixels {
            data: &self.bytes,
            width: self.width,
            height: self.bytes.len() / (4 * self.width),
            stride: self.width * 4,
            bgra: self.bgra,
        };
        let lines = Reader::ocr_text(engine, &image, self.area, self.scale, self.boost, false)?;
        parse(&lines, self.area, self.scale, strip.pc, keys, strip);
        Ok(())
    }
}

pub(super) struct Pending {
    expires: Instant,
    answer: Arc<OnceLock<Answers>>,
    pub(super) masks: [Vec<u8>; 5],
}
impl Pending {
    pub(super) fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }
    pub(super) fn result(&self) -> Option<&Answers> {
        self.answer.get()
    }
}

struct Job {
    rows: Vec<Row>,
    strip: Strip,
    keys: Arc<Keys>,
    expires: Instant,
    // Losing the reader, changing shop, game or viewport, or starting a full
    // scan drops the sole strong reference. No future request shares its ID.
    answer: Weak<OnceLock<Answers>>,
}
impl Job {
    fn run(mut self, engine: &OcrEngine) {
        for row in self.rows {
            if self.answer.strong_count() == 0 || Instant::now() >= self.expires {
                return;
            }
            let _ = row.read(engine, &self.keys, &mut self.strip);
            if self.strip.fully_read() {
                break;
            }
        }
        if let Some(reply) = self.answer.upgrade() {
            let _ = reply.set(self.strip.ids);
        }
    }
}

struct Mailbox {
    next: Arc<Mutex<Option<Job>>>,
    wake: mpsc::SyncSender<()>,
}
impl Mailbox {
    fn start() -> Option<Self> {
        let next = Arc::new(Mutex::new(None::<Job>));
        let shared = next.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("buddy-shop-ocr".into())
            .spawn(move || {
                crate::low_priority();
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                if let Ok(engine) = Language::CreateLanguage(h!("zh-Hans-CN"))
                    .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
                {
                    while rx.recv().is_ok() {
                        let job = shared.lock().unwrap().take();
                        if let Some(job) = job {
                            job.run(&engine);
                        }
                    }
                }
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self { next, wake })
    }
    fn replace(&self, job: Job) -> bool {
        *self.next.lock().unwrap() = Some(job);
        // A pending wake already covers the newly replaced job.
        !matches!(
            self.wake.try_send(()),
            Err(mpsc::TrySendError::Disconnected(_))
        )
    }
}

#[derive(Default)]
pub(crate) struct Supplements {
    worker: OnceLock<Option<Mailbox>>,
}
impl Supplements {
    #[cfg(any(test, feature = "smoke"))]
    pub(super) fn disabled() -> Self {
        Self {
            worker: OnceLock::from(None),
        }
    }
    pub(super) fn submit(
        &self,
        b: &Pixels,
        strip: &Strip,
        keys: &Keys,
        masks: [Vec<u8>; 5],
    ) -> Option<Pending> {
        let worker = self.worker.get_or_init(Mailbox::start).as_ref()?;
        let answer = Arc::new(OnceLock::new());
        let expires = Instant::now() + MAX_AGE;
        let job = Job {
            rows: Row::missing(b, strip),
            strip: strip.clone(),
            keys: Arc::from(keys),
            expires,
            answer: Arc::downgrade(&answer),
        };
        worker.replace(job).then_some(Pending {
            expires,
            answer,
            masks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Shop;
    use super::*;

    fn shop() -> Shop {
        let mut strip = Strip {
            gold: Some(54),
            ..Strip::default()
        };
        strip.ids[2] = Some("A".into());
        strip.empty[3] = true;
        Shop {
            strip,
            last: vec![192; 9],
            pending: Some(Pending {
                answer: Arc::new(OnceLock::new()),
                expires: Instant::now() + Duration::from_secs(3),
                masks: std::array::from_fn(|i| vec![i as u8; 7]),
            }),
            ..Shop::default()
        }
    }

    fn queued(strip: &Shop) -> Job {
        let pending = strip.pending.as_ref().unwrap();
        Job {
            rows: vec![],
            keys: Arc::from([]),
            strip: strip.strip.clone(),
            expires: pending.expires,
            answer: Arc::downgrade(&pending.answer),
        }
    }

    #[test]
    fn slow_reply_only_fills_unread_names_once() {
        let mut shop = shop();
        let reply = queued(&shop);
        assert!(!shop.complete(Some(54)));
        assert_eq!(shop.strip.names(), ["A"]);
        // The helper cannot replace an existing ID or populate a known hole.
        reply
            .answer
            .upgrade()
            .unwrap()
            .set(["B", "C", "other", "wrong", "A"].map(|v| Some(v.into())))
            .unwrap();
        assert!(shop.complete(Some(54)));
        assert_eq!(
            shop.strip.ids,
            [
                Some("B".into()),
                Some("C".into()),
                Some("A".into()),
                None,
                Some("A".into())
            ]
        );
        assert!(shop.strip.fully_read());
        assert_eq!(shop.known.len(), 1);
        assert!(!shop.complete(Some(54)));
        assert!(reply.answer.upgrade().is_none());
    }

    #[test]
    fn expired_or_different_shops_cannot_consume_a_late_result() {
        for reason in 0..4 {
            let mut first = shop();
            let reply = queued(&first);
            let second = shop();
            if reason == 0 {
                first.pending = None; // superseded by a new strip
            } else if reason == 1 {
                first = Shop::default(); // focus, replay or layout invalidation
            } else {
                reply
                    .answer
                    .upgrade()
                    .unwrap()
                    .set(std::array::from_fn(|_| Some("unexpected".into())))
                    .unwrap();
                if reason == 2 {
                    first.pending.as_mut().unwrap().expires = Instant::now();
                }
                let gold = if reason == 3 { 56 } else { 54 };
                assert!(!first.complete(Some(gold)));
            }
            assert!(reply.answer.upgrade().is_none());
            assert!(first.strip.names().iter().all(|v| v == "A"));
            assert!(second.pending.unwrap().result().is_none());
            assert!(first.known.is_empty() && first.glyphs.is_empty());
        }
    }

    #[test]
    fn overlapping_submissions_only_keep_the_newest_strip() {
        let (wake, rx) = mpsc::sync_channel(1);
        let mailbox = Mailbox {
            next: Arc::default(),
            wake,
        };
        let first = shop();
        let last = shop();
        let old = queued(&first);
        let observer = old.answer.clone();
        let mut new = queued(&last);
        new.strip.gold = Some(52);
        assert!(mailbox.replace(old));
        drop(first);
        assert!(mailbox.replace(new));
        assert!(observer.upgrade().is_none());
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
        let job = mailbox.next.lock().unwrap().take().unwrap();
        assert_eq!(job.strip.gold, Some(52));
        assert!(job
            .answer
            .ptr_eq(&Arc::downgrade(&last.pending.unwrap().answer)));
    }
}
