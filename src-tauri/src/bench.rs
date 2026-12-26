use super::{capture::Pixels, reader::Reader};
use std::{path::Path, time::Instant};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
#[path = "bench_more.rs"]
mod more;

fn px(im: &image::RgbaImage) -> Pixels<'_> {
    Pixels {
        data: im.as_raw(),
        width: im.width() as usize,
        height: im.height() as usize,
        stride: im.width() as usize * 4,
        bgra: false,
    }
}
#[test]
#[ignore = "requires the 12 offline fixtures and Windows Chinese OCR"]
fn offline() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = serde_json::from_slice(&std::fs::read(dir.join("library.json"))?)?;
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    for w in [1280, 1920, 2560] {
        let images: Vec<_> = (0..4)
            .map(|i| {
                image::open(format!("../.work/test-{w}-{i}.png"))
                    .unwrap()
                    .to_rgba8()
            })
            .collect();
        for (i, img) in images.iter().enumerate() {
            let frame = reader.scan(px(img), true)?;
            println!("{}-{} {}", w, i, serde_json::to_string(&frame)?);
            std::fs::write(
                format!("../.work/rust-{w}-{i}.json"),
                serde_json::to_vec(&frame)?,
            )?;
            assert_eq!(frame.matched, i < 3);
            assert!(frame.missions.is_empty(), "false mission in {w}-{i}");
        }
        if w != 2560 {
            continue;
        }
        let measure = |reader: &mut Reader,
                       kind: &str,
                       frames: &[&image::RgbaImage],
                       loops: usize,
                       force: bool|
         -> anyhow::Result<()> {
            let mut times = Vec::new();
            let mut count = 0;
            for i in 0..(loops + frames.len()) {
                let img = frames[i % frames.len()];
                let from = reader.calls;
                let t = Instant::now();
                let out = reader.scan(px(img), force)?;
                let ms = t.elapsed().as_secs_f64() * 1000.;
                assert!(out.matched);
                if i >= frames.len() {
                    times.push(ms);
                    count += reader.calls - from;
                }
            }
            if kind == "same" {
                assert_eq!(count, 0);
            }
            if kind == "shop" {
                assert!(count <= 2 * loops);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{} n={} avg {:.3}ms median {:.3}ms min {:.3}ms max {:.3}ms calls {}",
                kind,
                loops,
                times.iter().sum::<f64>() / loops as f64,
                times[loops / 2],
                times[0],
                times[loops - 1],
                count
            );
            Ok(())
        };
        measure(
            &mut reader,
            "full",
            &[&images[0], &images[1], &images[2]],
            18,
            true,
        )?;
        measure(&mut reader, "same", &[&images[0]], 48, false)?;
        let mut alt = images[0].clone();
        let offset = alt.width() as usize * 4 * (alt.height() as usize * 935 / 1000);
        alt.as_mut()[offset..].copy_from_slice(&images[1].as_raw()[offset..]);
        let first = reader.scan(px(&images[0]), true)?;
        let second = reader.scan(px(&alt), false)?;
        assert_eq!(first.traits, second.traits);
        assert_ne!(first.shop, second.shop);
        measure(&mut reader, "shop", &[&images[0], &alt], 18, false)?;
        measure(
            &mut reader,
            "rotating",
            &[&images[0], &images[1], &images[2]],
            18,
            false,
        )?;
    }
    Ok(())
}
