//! Some names need extra proof from the same card. Preserve the trait
//! region for ambiguous forms and the nameplate for single characters.
//! Keep either kind of proof out of all title-only caches.
use super::{lower_band, normalize, title_slot, Line, Pixels, Rail, Reader, Region, Row, Strip};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Evidence {
    rail: Rail,
    slots: u8,
    panels: u8,
    ink: u64,
}

// The left edge excludes the icon and the bottom edge excludes the title.
// Use the same lower-band coordinates for a full read and for a quick probe.
fn traits(rail: Rail, slot: usize) -> Region {
    let (start, pitch) = rail.grid();
    let left = start + pitch * slot;
    let card = rail.card_height();
    Region(
        (left + pitch * 16 / 100) as u16,
        rail.line(card / 10, true),
        (left + pitch * 70 / 100) as u16,
        rail.line(card * 71 / 100, true),
    )
}

impl Evidence {
    fn capture(band: &Pixels, rail: Rail, slots: u8) -> Self {
        Self::with_panels(band, rail, slots, 0)
    }

    fn with_panels(band: &Pixels, rail: Rail, slots: u8, panels: u8) -> Self {
        use std::hash::{DefaultHasher, Hasher};
        let mut ink = DefaultHasher::new();
        for slot in 0..5 {
            if panels & (1 << slot) != 0 {
                let area = super::name_region(true, Some(rail), slot, true);
                let (x, y, w, h) = area.bounds(band);
                // Include ink and background. A palette-only change may be
                // invisible in the downsampled fast shop brightness key.
                for v in y..y + h {
                    for u in x..x + w {
                        let rgb = super::readouts::rgb(band, u, v);
                        ink.write(&rgb.map(|c| c / 16));
                    }
                }
            }
            if slots & (1 << slot) == 0 {
                continue;
            }
            let (x, y, w, h) = traits(rail, slot).bounds(band);
            for v in y..y + h {
                for u in (x..x + w).step_by(2) {
                    ink.write_u8(u8::from(band.gray(u, v) >= 205));
                }
            }
        }
        Self {
            rail,
            slots,
            panels,
            ink: ink.finish(),
        }
    }

    pub(super) fn changed(self, band: &Pixels) -> bool {
        self != Self::with_panels(band, self.rail, self.slots, self.panels)
    }
}

impl Strip {
    pub(in crate::reader) fn guard_nameplate(&mut self, src: &Pixels, band: bool, slot: usize) {
        let Some(rail) = self.rail else {
            return;
        };
        let (slots, panels) = self.forms.map_or((0, 0), |e| (e.slots, e.panels));
        let crop;
        let band_data = if band {
            src
        } else {
            crop = lower_band(src);
            &crop
        };
        self.forms = Some(Evidence::with_panels(
            band_data,
            rail,
            slots,
            panels | (1 << slot),
        ));
    }

    pub(in crate::reader) fn guarded(&self, slot: usize) -> bool {
        self.forms
            .is_some_and(|proof| (proof.slots | proof.panels) & (1 << slot) != 0)
    }

    pub(in crate::reader) fn changed_form(&self, image: &Pixels) -> bool {
        self.forms
            .is_some_and(|proof| proof.changed(&lower_band(image)))
    }
}

// Use the season catalogue's already disambiguated labels. Common traits
// are deliberately absent. A conflicting pair of hints is not a vote.
fn resolve(
    base: &str,
    lines: &[Line],
    keys: &[(String, String)],
    forms: &BTreeSet<String>,
) -> Option<String> {
    let mut ids = BTreeSet::new();
    for line in lines {
        let hint = normalize(&line.s);
        if hint.is_empty() || hint.contains('费') {
            continue;
        }
        let label = format!("{base}{hint}");
        for (key, id) in keys {
            if *key == label && forms.contains(id) {
                ids.insert(id);
            }
        }
    }
    (ids.len() == 1).then(|| ids.pop_first().unwrap().clone())
}

impl Reader {
    pub(in crate::reader) fn pc_names(
        &mut self,
        b: &Pixels,
        strip: &mut Strip,
    ) -> anyhow::Result<()> {
        let Some(row) = Row::names(b, strip, false) else {
            return Ok(());
        };
        self.calls += 1;
        let lines = row.pass(&self.engine, &self.hero_keys, strip)?;
        let Some(rail) = strip.rail else {
            return Ok(());
        };
        if self.form_bases.is_empty() || strip.fully_read() {
            return Ok(());
        }
        let mut slots = 0;
        let band = lower_band(b);
        for slot in 0..5 {
            if strip.ids[slot].is_some() || strip.empty[slot] {
                continue;
            }
            let mut here = lines
                .iter()
                .filter(|l| title_slot(l, row.area, row.scale, true, Some(rail)) == Some(slot));
            let Some(title) = here.next() else { continue };
            let base = super::super::card_label(&normalize(&title.s));
            if here.next().is_some() || !self.form_bases.contains(&base) {
                continue;
            }
            slots |= 1 << slot;
            // Only a full, low-priority capture may run another OCR pass.
            // Failure to read this hint must not discard the other four cards.
            if let Ok(details) = self.read_text(&band, traits(rail, slot), 4850, false) {
                strip.ids[slot] = resolve(&base, &details, &self.hero_keys, &self.form_ids);
            }
        }
        if slots != 0 {
            strip.forms = Some(Evidence::capture(&band, rail, slots));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Shop, Stamp};
    use super::*;

    #[test]
    fn shared_price_or_conflicting_hints_do_not_name_the_card() {
        let keys = vec![
            ("青羽AB".into(), "1".into()),
            ("青羽A/B".into(), "1".into()),
            ("青羽乐队".into(), "2".into()),
            ("青羽诗人".into(), "2".into()),
            ("青羽5费".into(), "2".into()),
        ];
        let forms = BTreeSet::from(["1".into(), "2".into()]);
        let choose = |texts: &[&str]| {
            let lines = texts
                .iter()
                .map(|s| Line {
                    s: s.to_string(),
                    x: 0.,
                    y: 0.,
                    h: 12.,
                })
                .collect::<Vec<_>>();
            resolve("青羽", &lines, &keys, &forms)
        };
        assert_eq!(choose(&["a／B", "护卫"]), Some("1".into()));
        assert_eq!(choose(&["乐队", "诗人"]), Some("2".into()));
        for hints in [
            &[][..],
            &["护卫"],
            &["5费"],
            &["AB", "乐队"],
            &["非乐队"],
            &["邻格AB"],
        ] {
            assert_eq!(choose(hints), None);
        }
    }

    #[test]
    fn quick_probe_cannot_reuse_a_title_after_its_trait_changes() {
        let rail = Rail {
            top: 850,
            edge: 850,
            clipped: None,
            centers: [340, 447, 554, 661, 768],
        };
        let (w, h) = (1280, 720);
        let mut bytes = vec![0u8; w * h * 4];
        fn pixels(data: &[u8]) -> Pixels<'_> {
            Pixels {
                data,
                width: 1280,
                height: 720,
                stride: 1280 * 4,
                bgra: false,
            }
        }
        let b = pixels(&bytes);
        let band = lower_band(&b);
        let (x, y, _, _) = traits(rail, 1).bounds(&band);
        let (x2, y2, _, _) = traits(rail, 2).bounds(&band);
        let mut strip = Strip {
            pc: true,
            rail: Some(rail),
            ids: ["a", "b", "c", "d", "e"].map(|s| Some(s.to_owned())),
            ..Default::default()
        };
        strip.forms = Some(Evidence::capture(&band, rail, 2));
        let stamp = Stamp::capture(&b, &strip);
        let mut shop = Shop::default();
        shop.prime(vec![99; 20], strip.clone(), Some("3-1".to_owned()));
        shop.remember(&[vec![1], vec![2], vec![3], vec![4], vec![5]], &strip);
        shop.remember_complete();
        assert!(shop.known.is_empty());
        assert_eq!(shop.glyphs.len(), 4);
        assert!(shop.glyphs.iter().all(|(_, id)| id != "b"));
        assert!(!strip.changed_form(&b) && stamp.matches(&band));
        let paint = |data: &mut [u8], x, y| {
            let start = ((h * 730 / 1000 + y) * w + x) * 4;
            data[start..start + 4].fill(255);
        };
        let mut next = bytes.clone();
        paint(&mut next, x2, y2);
        assert!(!strip.changed_form(&pixels(&next)));
        paint(&mut bytes, x, y);
        let fresh = pixels(&bytes);
        assert!(strip.changed_form(&fresh));
        assert!(!stamp.matches(&lower_band(&fresh)));
        strip.ids[1] = None;
        strip.forms = None;
        shop.prime(vec![99; 20], strip, Some("3-1".to_owned()));
        assert!(shop.strip.ids[1].is_none());
    }

    #[test]
    fn single_names_and_forms_keep_both_proofs_out_of_the_title_cache() {
        let rail = Rail {
            top: 614,
            edge: 853,
            clipped: None,
            centers: [350, 457, 564, 671, 778],
        };
        let mut bytes = vec![0u8; 1280 * 720 * 4];
        fn pixels(data: &[u8]) -> Pixels<'_> {
            Pixels {
                data,
                width: 1280,
                height: 720,
                stride: 1280 * 4,
                bgra: true,
            }
        }
        let b = pixels(&bytes);
        let band = lower_band(&b);
        let mut strip = Strip {
            pc: true,
            rail: Some(rail),
            ids: ["a", "b", "c", "d", "e"].map(|s| Some(s.to_owned())),
            forms: Some(Evidence::capture(&band, rail, 2)),
            ..Default::default()
        };
        strip.guard_nameplate(&b, false, 2);
        strip.guard_nameplate(&band, true, 4);
        assert!(strip.guarded(1) && strip.guarded(2) && strip.guarded(4));
        assert!(!strip.guarded(0) && !strip.guarded(3));
        let stamp = Stamp::capture(&b, &strip);
        assert!(stamp.matches(&band));
        let mut shop = Shop::default();
        shop.prime(vec![99; 20], strip.clone(), Some("3-1".to_owned()));
        shop.remember(&[vec![1], vec![2], vec![3], vec![4], vec![5]], &strip);
        shop.remember_complete();
        assert!(shop.known.is_empty());
        assert_eq!(shop.glyphs.len(), 2);
        let area = super::super::name_region(true, Some(rail), 2, true);
        let (x, y, _, _) = area.bounds(&band);
        let pos = ((720 * 730 / 1000 + y) * 1280 + x) * 4;
        // A colour-only change is too dark for the ordinary key.
        bytes[pos..pos + 3].copy_from_slice(&[80, 0, 95]);
        assert!(!stamp.matches(&lower_band(&pixels(&bytes))));
        assert!(strip.changed_form(&pixels(&bytes)));
    }

    #[test]
    #[ignore = "requires PC shop samples and Windows Chinese OCR"]
    fn native_split_title_and_trait() -> anyhow::Result<()> {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let root = std::path::Path::new("../.work/datatft-test");
        let db = crate::data::load(root).unwrap();
        let mut reader = Reader::new(&db, &root.join("img"))?;
        // Use real printed trait and name pixels, deliberately making an
        // ordinary name ambiguous in the test's private dictionary.
        for (file, slot, base, hint, other) in [
            ("pc-reference-2", 0, "古拉加斯", "K/DA", "离子火花"),
            ("pc_replay/s22-before", 1, "凯南", "真实伤害", "海之歌"),
        ] {
            let img = image::open(format!("../.work/{file}.png"))?.to_rgba8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let b = Pixels {
                data: img.as_raw(),
                width: w,
                height: h,
                stride: w * 4,
                bgra: false,
            };
            let rail = super::super::rail::locate(&b).unwrap();
            reader.hero_keys.retain(|(k, _)| k != base);
            reader.form_bases.insert(base.into());
            reader
                .form_ids
                .extend(["left".to_owned(), "right".to_owned()]);
            for label in [hint.to_owned(), hint.replace('/', "")] {
                reader
                    .hero_keys
                    .push((format!("{base}{label}"), "left".into()));
            }
            reader
                .hero_keys
                .push((format!("{base}{other}"), "right".into()));
            let mut strip = Strip {
                pc: true,
                rail: Some(rail),
                ..Default::default()
            };
            reader.pc_names(&b, &mut strip)?;
            assert!(strip.guarded(slot), "{file} missing title");
            assert_eq!(
                strip.ids[slot].as_deref(),
                Some("left"),
                "{file} missing trait"
            );
            assert_eq!(
                strip
                    .names()
                    .iter()
                    .filter(|s| s.as_str() == "left")
                    .count(),
                1
            );
            assert!(!strip.names().iter().any(|s| s == "right"));
        }
        Ok(())
    }
}
