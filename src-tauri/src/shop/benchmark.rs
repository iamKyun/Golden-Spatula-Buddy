//! Frozen native PC inputs only. Repetitions measure CPU/Windows OCR latency,
//! not distinct shops, time-to-highlight, missed stores or player reaction time.
//! Run reader::shop::benchmark::pc_probe_latency with --ignored --nocapture
//! --test-threads=1 in release mode. No image, profile or report is written.
use super::{name_region, Pixels, Reader, Strip, Supplements};
use crate::viewport::Viewport;
use anyhow::{ensure, Context, Result};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const RUNS: usize = 20;
const BURST: Duration = Duration::from_millis(65);

struct Reference {
    file: &'static str,
    gold: u16,
    // Empty string means a verified empty slot. '?' means obscured, not empty.
    slots: [&'static str; 5],
}

// The preparation-phase inputs and independent labels from bench::pc_sample.
// Exclude the combat sample and replay bars: they cannot authorize live probes.
const SHOPS: [Reference; 3] = [
    Reference {
        file: "pc-reference-2",
        gold: 63,
        slots: ["2554", "2560", "3559", "4553", "5566"],
    },
    Reference {
        file: "pc-reference-1",
        gold: 88,
        slots: ["", "5564", "5564", "5564", "5564"],
    },
    Reference {
        file: "pc-reference-3",
        gold: 109,
        slots: ["1556", "4552", "4550", "5564", "5564"],
    },
];

#[derive(Default)]
struct Samples {
    times: Vec<Duration>,
    exact: usize,
    missing: usize,
    wrong: usize,
    misses: [usize; 5],
    mistakes: [usize; 5],
    gold: usize,
}

impl Samples {
    fn record(&mut self, elapsed: Duration, strip: &Strip, reference: &Reference) {
        self.times.push(elapsed);
        let mut exact = true;
        for (i, label) in reference.slots.iter().enumerate() {
            let id = strip.ids[i].as_deref();
            let empty = strip.empty[i];
            let right = match *label {
                "?" => id.is_none() && !empty,
                "" => id.is_none() && empty,
                name => id == Some(name) && !empty,
            };
            if !right {
                exact = false;
                if id.is_none() && !empty {
                    self.missing += 1;
                    self.misses[i] += 1;
                } else {
                    self.wrong += 1;
                    self.mistakes[i] += 1;
                }
            }
        }
        self.exact += usize::from(exact);
        self.gold += usize::from(strip.gold == Some(reference.gold));
    }

    fn print(&mut self, label: &str) {
        let n = self.times.len();
        if n == 0 {
            return;
        }
        self.times.sort_unstable();
        let ms = |pct: usize| self.times[(pct * n).div_ceil(100) - 1].as_secs_f64() * 1000.;
        println!("{label} n={n} p50={:.3}ms p95={:.3}ms slots_exact={}/{n} missing={} {:?} wrong={} {:?} gold_ok={}/{n}",
            ms(50), ms(95), self.exact, self.missing, self.misses, self.wrong, self.mistakes, self.gold);
    }
}

fn probe_series(reader: &mut Reader, queue: &Supplements, band: &Pixels, expected: &Reference) {
    let calls = reader.calls;
    let identity_calls = reader.local.identity_calls;
    let (mut cold, mut hot, mut settled) =
        (Samples::default(), Samples::default(), Samples::default());
    let mut followup = Samples::default();
    let (mut timeouts, mut not_queued) = (0, 0);
    for run in 0..=RUNS {
        // Keep the full read's rail calibration and already-loaded models;
        // invalidate the real shop, history and glyph caches as a unit.
        reader.reset_fast_cache();
        let started = Instant::now();
        let first = reader.quick_probe(band, true, queue);
        let elapsed = started.elapsed();
        if run > 0 {
            cold.record(elapsed, &first.strip, expected);
            if !first.strip.fully_read() && reader.fast.pending.is_none() {
                not_queued += 1;
            }
        }
        // Exercise the actual single-worker queue and the ordinary matching
        // probe. Count the burst polling delay, including the final probe.
        // Never time discarded results as completed OCR reads.
        let mut polls = 0;
        while let Some(pending) = &reader.fast.pending {
            std::thread::sleep(BURST);
            polls += 1;
            let expired = pending.expired();
            let next = reader.quick_probe(band, true, queue);
            let elapsed = started.elapsed();
            if run > 0 && reader.fast.pending.is_none() {
                if expired {
                    timeouts += 1;
                } else {
                    settled.record(elapsed, &next.strip, expected);
                }
            }
        }
        let t = Instant::now();
        let cached = reader.quick_probe(band, true, queue);
        let elapsed = t.elapsed();
        if run > 0 {
            hot.record(elapsed, &cached.strip, expected);
        }
        // Distinguish an early observation from an OCR result with a real
        // unreadable label. Reprobe the same image through three burst ticks.
        if !cached.strip.fully_read() && !expected.slots.contains(&"?") && polls < 3 {
            let mut last = cached.strip;
            for _ in polls..3 {
                std::thread::sleep(BURST);
                last = reader.quick_probe(band, true, queue).strip;
            }
            if run > 0 {
                followup.record(started.elapsed(), &last, expected);
            }
        }
    }
    assert_eq!(calls, reader.calls, "快读线程不应同步调用 Windows OCR");
    assert_eq!(
        identity_calls, reader.local.identity_calls,
        "商店快读不应识别棋盘身份"
    );
    cold.print("cold");
    hot.print("same");
    settled.print("supplement_at_65ms");
    followup.print("still_incomplete_reprobe_to_tick_3");
    if timeouts + not_queued > 0 {
        println!("supplement_expired={timeouts} not_queued={not_queued}");
    }
    // Missing observations are measured above. An invented name, a shifted
    // slot or an unreadable name classified as empty is never a valid result.
    assert_eq!(
        cold.wrong + hot.wrong + settled.wrong + followup.wrong,
        0,
        "{} 误识别已知卡位或遮挡格",
        expected.file
    );
}

fn measure(reader: &mut Reader, target: &Reference, cnn: bool, queue: &Supplements) -> Result<()> {
    let img = image::open(format!("../.work/{}.png", target.file))?.to_rgba8();
    let source = Pixels {
        data: img.as_raw(),
        width: img.width() as usize,
        height: img.height() as usize,
        stride: img.width() as usize * 4,
        bgra: false,
    };
    let area = Viewport::detect(&source);
    let frame = reader.scan(area.pixels(&source), true)?;
    ensure!(
        frame.matched
            && frame.pc
            && !frame.combat
            && !frame.replay
            && !frame.scout
            && frame.strip.rail.is_some(),
        "{} 不是可快读的己方备战画面",
        target.file
    );
    let mut status = String::new();
    reader.local.status(&mut status);
    ensure!(
        status.contains("卡名 CNN") == cnn,
        "实际预热状态不符，请检查 .work/models/vision 下的 S19 卡名模型和运行库"
    );
    let band = area.shop_pixels(&source);
    println!(
        "{} {}x{} cnn={cnn} slots={:?}",
        target.file, area.width, area.height, target.slots
    );
    if target.file == SHOPS[0].file {
        // A separate forced full-read reference, not the live frame-cache hit.
        let mut full = Samples::default();
        for _ in 0..RUNS {
            let t = Instant::now();
            let frame = reader.scan(area.pixels(&source), true)?;
            full.record(t.elapsed(), &frame.strip, target);
        }
        full.print("full_forced");
    }
    probe_series(reader, queue, &band, target);
    if target.file == SHOPS[0].file {
        // Simulate one unreadable name without erasing the card image or the
        // vacancy indicator. Never write the original or modified input.
        let mut data = band.data.to_owned();
        let (x, y, w, h) = name_region(true, frame.strip.rail, 2, true).bounds(&band);
        for row in y..y + h {
            let start = row * band.stride + x * 4;
            for pixel in data[start..start + w * 4].as_chunks_mut::<4>().0 {
                pixel.copy_from_slice(&[30, 34, 43, 255]);
            }
        }
        let masked = Pixels {
            data: &data,
            ..band
        };
        let mut altered = Reference { ..*target };
        altered.slots[2] = "?";
        println!(
            "{} masked_name_3 (synthetic) cnn={cnn} slots={:?}",
            target.file, altered.slots
        );
        probe_series(reader, queue, &masked, &altered);
    }
    Ok(())
}

#[test]
#[ignore = "requires three native PC shop fixtures, Windows Chinese OCR, S19 library and matching vision pack"]
fn pc_probe_latency() -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let root = Path::new("../.work");
    ensure!(
        !root.join("profile").try_exists()?,
        "请隔离测试资料，基准不读取个人校准"
    );
    let dir = root.join("sync-test");
    let db = crate::data::load(&dir).context("缺少 .work/sync-test/library.json")?;
    ensure!(db["set"] == 19, "原生商店样本仅对应 S19");
    println!("离线静帧。每组预热一次，重复 {RUNS} 次，P50/P95 取最近秩。冷读只清快读缓存，补读含 65ms 轮询。");
    println!(
        "slots_exact 按五格状态核对，missing/wrong 按格累计。无采集、联机、绘制或实战时间轴。"
    );
    let queue = Supplements::default();
    for cnn in [false, true] {
        let mut reader = Reader::new(&db, &dir.join("img"))?;
        if !cnn {
            // Keep the same native OCR, labels, icons and full-board paths.
            // Replace the optional vision backend with its real absent state.
            reader.local = Default::default();
        } else {
            reader.select_replay_identity()?;
        }
        for reference in &SHOPS {
            measure(&mut reader, reference, cnn, &queue)
                .with_context(|| format!("{} 卡名 CNN={cnn}", reference.file))?;
        }
    }
    Ok(())
}
