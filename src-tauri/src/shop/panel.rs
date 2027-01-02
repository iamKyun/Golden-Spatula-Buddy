//! A card's nameplate can veto a conflicting title. It cannot supply an ID.
use super::{name_region, readouts::rgb, Pixels, Rail};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::reader) struct Palette {
    prices: BTreeMap<String, u8>,
    colors: Option<&'static BTreeMap<u8, [u8; 3]>>,
}

impl Palette {
    pub(in crate::reader) fn from_db(db: &Value) -> Self {
        let colors = crate::season_rules::get(db).map(|r| &r.pc_shop_colors);
        let prices = crate::data::list(&db["heroes"])
            .iter()
            .filter_map(|row| {
                let price = u8::try_from(row["price"].as_u64()?).ok()?;
                Some((row["id"].as_str()?.to_owned(), price))
            })
            .collect();
        Self { prices, colors }
    }

    pub(in crate::reader) fn confirms(&self, id: &str, observed: Option<u8>) -> Option<bool> {
        let price = self.prices.get(id)?;
        self.colors?.get(price)?;
        Some(*price == observed?)
    }

    fn price(&self, sample: [u8; 3]) -> Option<u8> {
        // Require an unambiguous colour well inside one measured band.
        let mut matches = self
            .colors?
            .iter()
            .filter(|(_, key)| key.iter().zip(sample).all(|(&v, c)| v.abs_diff(c) <= 23));
        let (&first, _) = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(in crate::reader) fn read(
        &self,
        b: &Pixels,
        rail: Rail,
        slot: usize,
        band: bool,
    ) -> Option<u8> {
        let colors = self.colors?;
        if colors.is_empty() || !(1280..=1920).contains(&b.width) {
            return None;
        }
        let (x, y, w, h) = name_region(true, Some(rail), slot, band).bounds(b);
        // Nine samples between a short title and the price. Long text, a
        // highlight, or the cursor can interrupt a panel. Never fill gaps.
        let mut price = None;
        let mut hits = 0;
        for v in [h / 3, h / 2, 2 * h / 3] {
            for dx in [3, 6, 9] {
                let px = x + w - b.width * dx / 1000;
                if let Some(p) = self.price(rgb(b, px, y + v)) {
                    if price.is_some_and(|other| other != p) {
                        return None;
                    }
                    price = Some(p);
                    hits += 1;
                }
            }
        }
        price.filter(|_| hits >= 8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn panel_is_season_scoped_and_never_resolves_a_missing_price() {
        let mut db =
            json!({"set":19,"heroes":[{"id":"51","price":5},{"id":"77","price":7},{"id":"93"}]});
        let palette = Palette::from_db(&db);
        assert_eq!(palette.price([154, 110, 14]), Some(5));
        assert_eq!(palette.confirms("51", Some(5)), Some(true));
        assert_eq!(palette.confirms("77", Some(5)), Some(false));
        assert_eq!(palette.confirms("93", Some(5)), None);
        assert_eq!(palette.confirms("51", None), None);
        assert_eq!(palette.price([128, 128, 128]), None);
        db["set"] = json!(20);
        let other = Palette::from_db(&db);
        assert_eq!(other.price([154, 110, 14]), None);
        assert_eq!(other.confirms("51", Some(5)), None);
    }

    #[test]
    fn a_mixed_nameplate_or_neighbour_cannot_confirm_a_price() {
        let palette = Palette::from_db(&json!({"set":19,"heroes":[]}));
        let rail = Rail {
            top: 614,
            edge: 853,
            clipped: None,
            centers: [350, 457, 564, 671, 778],
        };
        let (width, height) = (1280, 195);
        let stride = width * 4 + 32;
        let mut data = vec![0u8; stride * height];
        let sample = |data: &[u8], slot| {
            palette.read(
                &Pixels {
                    data,
                    width,
                    height,
                    stride,
                    bgra: true,
                },
                rail,
                slot,
                true,
            )
        };
        let (x, y, w, h) = name_region(true, Some(rail), 1, true).bounds(&Pixels {
            data: &data,
            width,
            height,
            stride,
            bgra: true,
        });
        assert_eq!(sample(&data, 1), None);
        for v in y..y + h {
            for u in x..x + w {
                let p = v * stride + u * 4;
                data[p..p + 3].copy_from_slice(&[12, 105, 143]);
            }
        }
        assert_eq!(sample(&data, 0), None);
        assert_eq!(sample(&data, 1), Some(5));
        assert_eq!(sample(&data, 2), None);
        let pt = (y + h / 2) * stride + (x + w - width * 3 / 1000) * 4;
        data[pt..pt + 3].copy_from_slice(&[89, 0, 99]);
        assert_eq!(sample(&data, 1), None);
    }
}
