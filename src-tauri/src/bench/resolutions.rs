//! Real PC fixtures plus controlled resampling. Derived images exercise client
//! coordinates and OCR, not the game's own layout at a different resolution.
use super::{px, Path, Reader, RoInitialize, RO_INIT_MULTITHREADED};
use crate::{capture::Pixels, viewport::Viewport};
use anyhow::{Context, Result};
use image::{imageops, Rgba, RgbaImage};

const SIZES: &[(u32, u32, u32, u32)] = &[
    // Client size followed by active content size. Keep the two rounded window
    // sizes intact. Only the last two clients actually contain black margins.
    (2560, 1440, 2560, 1440),
    (1280, 720, 1280, 720),
    (1366, 768, 1366, 768),
    (1600, 900, 1600, 900),
    (1694, 953, 1694, 953),
    (1920, 1080, 1920, 1080),
    (3840, 2160, 3840, 2160),
    (1920, 1200, 1920, 1080),
    (3440, 1440, 2560, 1440),
];

fn client(src: &RgbaImage, (cw, ch, w, h): (u32, u32, u32, u32)) -> RgbaImage {
    let content = if src.dimensions() == (w, h) {
        src.clone()
    } else {
        imageops::resize(src, w, h, imageops::FilterType::Triangle)
    };
    if (cw, ch) == (w, h) {
        return content;
    }
    let mut image = RgbaImage::from_pixel(cw, ch, Rgba([0, 0, 0, 255]));
    imageops::replace(
        &mut image,
        &content,
        ((cw - w) / 2).into(),
        ((ch - h) / 2).into(),
    );
    image
}

fn band<'a>(source: &Pixels<'a>, rect: Viewport) -> Pixels<'a> {
    let (left, top, width, height) = rect.shop();
    Pixels {
        data: &source.data[top * source.stride + left * 4..],
        width,
        height,
        ..*source
    }
}

pub(super) fn run() -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).context("missing local PC fixture library")?;
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let live = image::open("../.work/pc-reference-2.png")?.to_rgba8();
    let duplicates = image::open("../.work/pc-reference-1.png")?.to_rgba8();
    let replay = image::open("../.work/pc_replay/s12.png")?.to_rgba8();
    let playing = image::open("../.work/pc_replay/s22-before.png")?.to_rgba8();
    let native = image::open("../.work/pc-reference.png")?.to_rgba8();
    let ids = ["2554", "2560", "3559", "4553", "5566"].map(|id| Some(id.to_owned()));
    let mut failures = Vec::new();
    let mut check = |ok: bool, size: (u32, u32), field: &str| {
        if !ok {
            failures.push(format!("{}×{} {field}", size.0, size.1));
        }
    };
    // This non-16:9 combat frame is full-bleed, not a letterboxed 16:9 image.
    let pixels = px(&native);
    let rect = Viewport::detect(&pixels);
    let dim = native.dimensions();
    check(
        (rect.x, rect.y, rect.width, rect.height) == (0, 0, pixels.width, pixels.height),
        dim,
        "native content",
    );
    let f = reader.scan(rect.pixels(&pixels), true)?;
    check(
        f.matched && f.combat && !f.replay && f.economy.gold == Some(50),
        dim,
        "native combat",
    );
    check(
        f.strip.rail.is_some_and(|r| r.top.abs_diff(1245) <= 3),
        dim,
        "native rail",
    );
    println!(
        "PC native {}×{} combat={} stage={:?} shop={:?}",
        dim.0, dim.1, f.combat, f.round, f.strip.ids
    );
    let expected_icons = [vec!["1002"], vec!["10810", "20810"], vec!["20857"]];
    for &size @ (cw, ch, w, h) in SIZES {
        let dim = (cw, ch);
        let x = ((cw - w) / 2) as usize;
        let y = ((ch - h) / 2) as usize;
        let image = client(&live, size);
        let source = px(&image);
        let rect = Viewport::detect(&source);
        let bounds = (rect.x, rect.y, rect.width, rect.height);
        let expected = (x, y, w as usize, h as usize);
        check(
            rect.client == (cw as usize, ch as usize) && bounds == expected,
            dim,
            "active content",
        );
        let frame = reader.scan(rect.pixels(&source), true)?;
        let strip = &frame.strip;
        let probe = band(&source, rect);
        let top = h as usize * 730 / 1000;
        check(
            rect.shop() == (x, y + top, w as usize, h as usize - top),
            dim,
            "probe region",
        );
        let calls = reader.calls;
        let cached = reader.probe(&probe, true)?;
        check(
            cached == *strip && calls == reader.calls,
            dim,
            "cached shop",
        );
        reader.reset_fast_cache();
        let fresh = reader.probe(&probe, true)?;
        let count =
            |got: &[Option<String>; 5]| got.iter().zip(&ids).filter(|(a, b)| a == b).count();
        let ec = &frame.economy;
        println!(
            "PC {cw}×{ch} rect={bounds:?} stage={:?} L={:?} G={:?}/{:?} HP={:?} XP={:?} T={:?} streak={:?} aug={:?} slots={}/{} full={:?} fresh={:?} rail={:?}",
            frame.round,ec.level,ec.gold,fresh.gold,ec.hp,ec.xp,ec.timer,frame.streak,frame.augment_icons,
            count(&strip.ids), count(&fresh.ids),strip.ids,fresh.ids,strip.rail
        );
        check(
            frame.pc && frame.matched && !frame.replay && !frame.scout && !frame.combat,
            dim,
            "live board",
        );
        check(
            (frame.width, frame.height) == (w as usize, h as usize),
            dim,
            "reader size",
        );
        check(frame.round.as_deref() == Some("4-2"), dim, "round");
        check(
            ec.level == Some(8) && ec.gold == Some(63) && ec.hp == Some(77),
            dim,
            "economy",
        );
        check(ec.xp == Some([28, 68]), dim, "XP");
        check(ec.timer == Some(42), dim, "timer");
        check(frame.streak == Some(-1), dim, "streak");
        check(
            frame.augment_icons == expected_icons,
            dim,
            "selected augments",
        );
        check(
            fresh.gold == ec.gold && fresh.rail == strip.rail,
            dim,
            "fast rail/gold",
        );
        // All five reference slots are now legible even to a cold fast probe.
        // Separate repeated-gold and replay fixtures retain explicit no-guess checks.
        check(
            strip.ids == ids && fresh.ids == ids,
            dim,
            "five exact shop slots",
        );
        check(strip.rail.is_some(), dim, "rail located");
        if let Some(rail) = strip.rail {
            check(
                rail.top.abs_diff((1222 * h as i32 + 720) / 1440) <= 3,
                dim,
                "rail top",
            );
            let centers = [358, 464, 571, 677, 784];
            check(
                rail.centers
                    .iter()
                    .zip(centers)
                    .all(|(&c, n)| c.abs_diff(n) <= 3),
                dim,
                "rail centers",
            );
        }
        // When the toolbar collapses the shop remains visible. Recognition can
        // still describe this local preview, but it must never become live.
        let playing_image = client(&playing, size);
        let pixels = px(&playing_image);
        let playing_rect = Viewport::detect(&pixels);
        let open = reader.scan(playing_rect.pixels(&pixels), false)?;
        if (900..=1440).contains(&h) {
            check(open.economy.xp == Some([2, 10]), dim, "playing XP");
        }
        check(
            open.replay
                && open.pc
                && open.matched
                && !open.scout
                && !open.combat
                && open.round.as_deref() == Some("2-2")
                && open.economy.gold == Some(15)
                && open.strip.ids[2].as_deref() == Some("1560")
                && open.augment_icons.is_empty()
                && open.streak.is_none()
                && open.events.is_empty()
                && open.inferred == 0,
            dim,
            "playing replay isolation",
        );
        let replay_image = client(&replay, size);
        let pixels = px(&replay_image);
        let rr = Viewport::detect(&pixels);
        check(
            (rr.x, rr.y, rr.width, rr.height) == expected,
            dim,
            "replay content",
        );
        let replay_frame = reader.scan(rr.pixels(&pixels), false)?;
        println!(
            "Replay {cw}×{ch} playing={}/{:?} covered={}/{:?} hp={:?} shop={:?}",
            open.replay,
            open.round,
            replay_frame.replay,
            replay_frame.round,
            replay_frame.economy.hp,
            replay_frame.shop
        );
        check(
            replay_frame.replay
                && replay_frame.pc
                && replay_frame.matched
                && !replay_frame.scout
                && replay_frame.round.as_deref() == Some("1-2")
                && replay_frame.economy.hp == Some(100),
            dim,
            "replay isolation",
        );
        check(
            replay_frame.shop.is_empty()
                && replay_frame.strip.ids.iter().all(Option::is_none)
                && replay_frame.economy.gold.is_none()
                && replay_frame.economy.level.is_none()
                && replay_frame.augment_icons.is_empty()
                && replay_frame.streak.is_none()
                && replay_frame.events.is_empty(),
            dim,
            "replay stale data",
        );
        let resumed = reader.scan(rect.pixels(&source), false)?;
        check(
            !resumed.replay
                && resumed.matched
                && resumed.economy == frame.economy
                && resumed.strip == *strip,
            dim,
            "return to live",
        );
        // A separate shop has an empty first slot and four identical gold
        // cards. Record missed names independently; never fill the hole.
        let rolled = client(&duplicates, size);
        let pixels = px(&rolled);
        let roll_rect = Viewport::detect(&pixels);
        let next = reader.scan(roll_rect.pixels(&pixels), false)?;
        reader.reset_fast_cache();
        let quick = reader.probe(&band(&pixels, roll_rect), true)?;
        check(
            !next.replay
                && next.round.as_deref() == Some("6-2")
                && next.economy.level == Some(10)
                && next.economy.gold == Some(88)
                && quick.gold == Some(88)
                && next.economy.hp == Some(48)
                && next.streak == Some(1),
            dim,
            "changed shop economy",
        );
        for observed in [&next.strip.ids, &quick.ids] {
            check(
                observed[0].is_none()
                    && observed[1..].iter().all(|id| id.as_deref() == Some("5564")),
                dim,
                "empty and repeated slots",
            );
        }
        println!(
            "Repeated {cw}×{ch} full={}/4 fast={}/4",
            next.strip.ids.iter().flatten().count(),
            quick.ids.iter().flatten().count()
        );
    }
    assert!(
        failures.is_empty(),
        "PC resolution checks: {}",
        failures.join(", ")
    );
    Ok(())
}
