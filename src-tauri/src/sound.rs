//! Short, local effects. The UI never supplies a path or sound bytes. The
//! eight match cues are selected by the native overlay, except for previews.
use serde_json::Value;
use std::{
    sync::{mpsc, OnceLock},
    time::{Duration, Instant},
};
use windows::{
    core::PCSTR,
    Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Tap,
    Switch,
    Main,
    Star,
    Lock,
    Release,
    Buy,
    Deploy,
    Restore,
    Equip,
    Position,
    Hold,
    Level,
    Roll,
}

impl Cue {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Tap => include_bytes!("../sounds/tap.wav"),
            Self::Switch => include_bytes!("../sounds/switch.wav"),
            Self::Main => include_bytes!("../sounds/main.wav"),
            Self::Star => include_bytes!("../sounds/star.wav"),
            Self::Lock => include_bytes!("../sounds/lock.wav"),
            Self::Release => include_bytes!("../sounds/release.wav"),
            Self::Buy => include_bytes!("../sounds/buy.wav"),
            Self::Deploy => include_bytes!("../sounds/deploy.wav"),
            Self::Restore => include_bytes!("../sounds/restore.wav"),
            Self::Equip => include_bytes!("../sounds/equip.wav"),
            Self::Position => include_bytes!("../sounds/position.wav"),
            Self::Hold => include_bytes!("../sounds/hold.wav"),
            Self::Level => include_bytes!("../sounds/level.wav"),
            Self::Roll => include_bytes!("../sounds/roll.wav"),
        }
    }
}

pub fn from_ui(msg: &Value, preview: bool) -> Option<Cue> {
    Some(match msg["cue"].as_str()? {
        "tap" => Cue::Tap,
        "switch" => Cue::Switch,
        "main" => Cue::Main,
        "star" => Cue::Star,
        "lock" => Cue::Lock,
        "release" => Cue::Release,
        "buy" if preview => Cue::Buy,
        "deploy" if preview => Cue::Deploy,
        "restore" if preview => Cue::Restore,
        "equip" if preview => Cue::Equip,
        "position" if preview => Cue::Position,
        "hold" if preview => Cue::Hold,
        "level" if preview => Cue::Level,
        "roll" if preview => Cue::Roll,
        _ => return None,
    })
}

// One playback channel, no accumulating queue on scroll, rapid clicks or
// device changes. Initializing a sound device must not block the HUD thread.
pub fn play(cue: Cue) {
    if cfg!(any(test, feature = "smoke")) {
        return;
    }
    static SENDER: OnceLock<mpsc::SyncSender<(Instant, Cue)>> = OnceLock::new();
    let tx = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<(Instant, Cue)>(1);
        let _ = std::thread::Builder::new()
            .name("effects".into())
            .spawn(move || {
                crate::low_priority();
                while let Ok((when, effect)) = rx.recv() {
                    if when.elapsed() > Duration::from_millis(160) {
                        continue;
                    }
                    // SND_MEMORY receives an entire embedded, immutable RIFF file.
                    // Its static storage outlives asynchronous playback.
                    unsafe {
                        let _ = PlaySoundA(
                            PCSTR(effect.bytes().as_ptr()),
                            None,
                            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                        );
                    }
                }
            });
        tx
    });
    let _ = tx.try_send((Instant::now(), cue));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_previews_from_the_ui_can_select_a_match_cue() {
        for name in ["tap", "switch", "main", "star", "lock", "release"] {
            let v = json!({"cue":name});
            assert!(from_ui(&v, false).is_some());
            assert_eq!(from_ui(&v, false), from_ui(&v, true));
        }
        for name in [
            "buy", "deploy", "restore", "equip", "position", "hold", "level", "roll",
        ] {
            let v = json!({"cue":name});
            assert!(from_ui(&v, false).is_none());
            assert!(from_ui(&v, true).is_some());
        }
        for v in [
            json!(null),
            json!({"cue":123}),
            json!({"cue":"hold.wav"}),
            json!({"cue":"../tap"}),
        ] {
            assert!(from_ui(&v, true).is_none());
        }
    }

    #[test]
    fn embedded_files_are_distinct_short_mono_pcm() {
        let mut heard = std::collections::HashSet::new();
        for cue in [
            Cue::Tap,
            Cue::Switch,
            Cue::Main,
            Cue::Star,
            Cue::Lock,
            Cue::Release,
            Cue::Buy,
            Cue::Deploy,
            Cue::Restore,
            Cue::Equip,
            Cue::Position,
            Cue::Hold,
            Cue::Level,
            Cue::Roll,
        ] {
            let wav = cue.bytes();
            assert!(heard.insert(wav), "{cue:?}");
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(&wav[20..24], &[1, 0, 1, 0]);
            assert_eq!(&wav[34..36], &[16, 0]);
            assert_eq!(&wav[36..40], b"data");
            let n = |i| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap()) as usize;
            assert_eq!(n(4) + 8, wav.len());
            assert_eq!(n(40) + 44, wav.len());
            assert_eq!(n(24) * 2, n(28));
            assert!((n(28) / 40..n(28)).contains(&n(40)));
            let (samples, tail) = wav[44..].as_chunks::<2>();
            assert!(tail.is_empty(), "{cue:?}");
            let peak = samples
                .iter()
                .map(|&p| i16::from_le_bytes(p).unsigned_abs())
                .max()
                .unwrap();
            assert!((1000..30000).contains(&peak), "{cue:?}");
        }
    }
}
