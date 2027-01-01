//! Optional prerecorded match lines. Only packaged, valid PCM can reach the player.
use crate::sound::Cue;
use serde_json::Value;
use std::sync::LazyLock;

const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/voice_catalog.rs"));
static LINES: LazyLock<Vec<Clip>> = LazyLock::new(|| clips(FILES));

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Clip {
    id: &'static str,
    pub bytes: &'static [u8],
}

impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id)
    }
}

pub fn effect(id: &str) -> Option<Cue> {
    Some(match id {
        "buy" => Cue::Buy,
        "deploy" => Cue::Deploy,
        "restore" => Cue::Restore,
        "equip" => Cue::Equip,
        "position" => Cue::Position,
        "hold" => Cue::Hold,
        "level" => Cue::Level,
        "roll" => Cue::Roll,
        _ => return None,
    })
}

fn valid(wav: &[u8]) -> bool {
    // PlaySound receives a pointer without a buffer length. Check every
    // chunk boundary and the exact fixed format used by the playback clock.
    let word = |i| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap());
    (46..=44 + 160_000).contains(&wav.len())
        && wav.len().is_multiple_of(2)
        && &wav[..4] == b"RIFF"
        && word(4) == (wav.len() - 8) as u32
        && &wav[8..16] == b"WAVEfmt "
        && word(16) == 16
        && wav[20..24] == [1, 0, 1, 0]
        && word(24) == 32000
        && word(28) == 64000
        && wav[32..36] == [2, 0, 16, 0]
        && &wav[36..40] == b"data"
        && word(40) == (wav.len() - 44) as u32
        && wav[44..].iter().any(|&b| b != 0)
}

pub(crate) fn clips(files: &[(&'static str, &'static [u8])]) -> Vec<Clip> {
    files
        .iter()
        .filter_map(|&(id, bytes)| {
            (effect(id).is_some() && valid(bytes)).then_some(Clip { id, bytes })
        })
        .collect()
}

pub fn catalog() -> Vec<&'static str> {
    LINES.iter().map(|line| line.id).collect()
}

pub fn preview(msg: &Value) -> Option<Cue> {
    preview_from(&LINES, msg)
}

fn preview_from(lines: &[Clip], msg: &Value) -> Option<Cue> {
    if msg["type"] != "previewVoice" || msg.as_object()?.len() != 2 {
        return None;
    }
    let id = msg["cue"].as_str()?;
    lines
        .iter()
        .find(|line| line.id == id)
        .copied()
        .map(Cue::Recorded)
}

pub fn for_action(action: Cue, speak: bool, effects: bool) -> Option<Cue> {
    select(&LINES, action, speak, effects)
}

fn select(lines: &[Clip], action: Cue, speak: bool, effects: bool) -> Option<Cue> {
    if speak {
        if let Some(&line) = lines.iter().find(|line| effect(line.id) == Some(action)) {
            return Some(Cue::Recorded(line));
        }
    }
    effects.then_some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Reuse a known valid PCM buffer to exercise format and routing without a device.
    const PCM: &[u8] = include_bytes!("../sounds/tap.wav");

    #[test]
    fn voice_wins_only_when_available_and_enabled() {
        let lines = clips(&[("buy", PCM), ("hold", b""), ("tap", PCM)]);
        assert_eq!(lines.len(), 1);
        for effects in [false, true] {
            assert_eq!(
                select(&lines, Cue::Buy, true, effects),
                Some(Cue::Recorded(lines[0]))
            );
            assert_eq!(
                select(&lines, Cue::Buy, false, effects),
                effects.then_some(Cue::Buy)
            );
            assert_eq!(
                select(&lines, Cue::Hold, true, effects),
                effects.then_some(Cue::Hold)
            );
            assert_eq!(
                select(&[], Cue::Buy, true, effects),
                effects.then_some(Cue::Buy)
            );
        }
    }

    #[test]
    fn preview_accepts_only_an_available_id_and_no_other_payload() {
        let lines = clips(&[("buy", PCM)]);
        let request = json!({"type":"previewVoice","cue":"buy"});
        assert_eq!(
            preview_from(&lines, &request),
            Some(Cue::Recorded(lines[0]))
        );
        assert_eq!(preview_from(&[], &request), None);
        for msg in [
            json!(null),
            json!({"type":"previewVoice"}),
            json!({"type":"voice","cue":"buy"}),
            json!({"type":"previewVoice","cue":"buy","line":"任意文字"}),
            json!({"type":"previewVoice","cue":"buy","path":"buy.wav"}),
            json!({"type":"previewVoice","cue":"../buy.wav"}),
            json!({"type":"previewVoice","cue":"saluteVoice"}),
            json!({"type":"previewVoice","cue":"hold"}),
            json!({"type":"previewVoice","cue":1}),
        ] {
            assert!(preview_from(&lines, &msg).is_none());
        }
    }

    #[test]
    fn only_complete_short_mono_pcm_lines_are_listed() {
        assert!(valid(PCM));
        assert!(!valid(&PCM[..44]));
        assert!(!valid(&PCM[..PCM.len() - 2]));
        assert!(!valid(include_bytes!("../sounds/saluteVoice.wav")));
        for index in [0, 4, 8, 12, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
            let mut wav = PCM.to_vec();
            wav[index] ^= 1;
            assert!(!valid(&wav));
        }
        let mut silent = PCM.to_vec();
        silent[44..].fill(0);
        assert!(!valid(&silent));
        assert_eq!(catalog().len(), FILES.len(), "录音格式不正确");
        for &(id, bytes) in FILES {
            let line = preview(&json!({"type":"previewVoice","cue":id})).unwrap();
            assert_eq!(line, for_action(effect(id).unwrap(), true, false).unwrap());
            assert!(matches!(line, Cue::Recorded(c) if c.bytes == bytes));
        }
    }
}
