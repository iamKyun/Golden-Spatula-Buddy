//! Share one game content rectangle across OCR, fast shop reads and drawing.
use crate::capture::Pixels;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Viewport {
    pub client: (usize, usize),
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}
impl From<(usize, usize)> for Viewport {
    fn from(client: (usize, usize)) -> Self {
        Self {
            client,
            width: client.0,
            height: client.1,
            x: 0,
            y: 0,
        }
    }
}
/// Widescreen-trained features tolerate the rounding of window dimensions.
pub(crate) fn wide(w: usize, h: usize) -> bool {
    w > 0 && h > 0 && (w * 9).abs_diff(h * 16) <= h * 16 / 100
}
impl Viewport {
    fn margins((w, h): (usize, usize)) -> Option<(bool, usize, usize)> {
        if w < 640 || h < 360 || w < h || wide(w, h) {
            return None;
        }
        let sides = w * 9 > h * 16;
        let (length, content) = if sides {
            (w, (h * 16 + 4) / 9)
        } else {
            (h, (w * 9 + 8) / 16)
        };
        let margin = (length - content) / 2;
        (margin >= 4).then_some((sides, margin, content))
    }
    // A non-widescreen client can switch between native and letterboxed
    // content without resizing. Copy just the two sampled edge bands in
    // addition to the shop, from the same GPU frame. The middle is not read.
    pub fn probe_edges(self) -> Option<[(usize, usize, usize, usize); 2]> {
        let (w, h) = self.client;
        let (sides, margin, content) = Self::margins(self.client)?;
        let span = margin + (content / 30).max(3) + 1;
        Some(if sides {
            [(0, 0, span, h), (w - span, 0, span, h)]
        } else {
            [(0, 0, w, span), (0, h - span, w, span)]
        })
    }
    pub fn detect(src: &Pixels<'_>) -> Self {
        let (w, h) = (src.width, src.height);
        let full = Self::from((w, h));
        let Some((sides, margin, content)) = Self::margins(full.client) else {
            return full;
        };
        let (length, across) = if sides { (w, h) } else { (h, w) };
        // Only crop paired dark margins. Native, uncropped 16:10 images
        // must never be treated as letterboxed PC recordings.
        let lit = |distance: usize, end: bool| {
            let at = if end { length - 1 - distance } else { distance };
            (1..=25)
                .filter(|n| {
                    let t = across * n / 26;
                    let (x, y) = if sides { (at, t) } else { (t, at) };
                    let k = y * src.stride + x * 4;
                    src.data[k..k + 3].iter().any(|c| *c > 13)
                })
                .count()
        };
        let edge = |end| {
            if [1, margin / 3, margin * 2 / 3, margin - 3]
                .iter()
                .any(|d| lit(*d, end) > 1)
                || lit(margin + 3, end) < 9
                || lit(margin + content / 30, end) < 10
            {
                return None;
            }
            (margin - 2..=margin + 2).find(|d| lit(*d, end) >= 7)
        };
        let (Some(a), Some(b)) = (edge(false), edge(true)) else {
            return full;
        };
        if a.abs_diff(b) > 2 || (length - a - b).abs_diff(content) > 2 {
            return full;
        }
        if sides {
            Self {
                x: a,
                width: w - a - b,
                ..full
            }
        } else {
            Self {
                y: a,
                height: h - a - b,
                ..full
            }
        }
    }
    pub fn pixels<'a>(self, src: &Pixels<'a>) -> Pixels<'a> {
        debug_assert_eq!(self.client, (src.width, src.height));
        let offset = self.y * src.stride + self.x * 4;
        Pixels {
            data: &src.data[offset..],
            width: self.width,
            height: self.height,
            ..*src
        }
    }
    pub fn shop(self) -> (usize, usize, usize, usize) {
        let start = self.height * 730 / 1000;
        (self.x, self.y + start, self.width, self.height - start)
    }
    pub fn shop_pixels<'a>(self, src: &Pixels<'a>) -> Pixels<'a> {
        let (x, y, width, height) = self.shop();
        Pixels {
            data: &src.data[y * src.stride + x * 4..],
            width,
            height,
            ..*src
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounded_widescreen_and_native_layouts_are_distinct() {
        for (w, h) in [
            (1280, 720),
            (1366, 768),
            (1600, 900),
            (1694, 953),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
        ] {
            assert!(wide(w, h));
            assert!(Viewport::from((w, h)).probe_edges().is_none());
        }
        for (w, h) in [(2301, 1435), (1920, 1200), (3440, 1440), (0, 0)] {
            assert!(!wide(w, h));
        }
    }

    #[test]
    fn matte_detection_respects_stride_and_both_inner_edges() {
        for (client, x, y, width, height) in [
            ((1920, 1200), 0, 60, 1920, 1080),
            ((3440, 1440), 440, 0, 2560, 1440),
            ((2561, 1080), 320, 0, 1920, 1080),
            ((1366, 900), 0, 66, 1366, 768),
            ((1280, 800), 0, 40, 1280, 720),
        ] {
            let (w, h) = client;
            let stride = w * 4 + 28;
            let mut data = vec![0u8; stride * h];
            let screen = |d: &[u8]| {
                Viewport::detect(&Pixels {
                    data: d,
                    width: w,
                    height: h,
                    stride,
                    bgra: true,
                })
            };
            let full = Viewport::from(client);
            assert_eq!(screen(&data), full);
            for row in y..y + height {
                data[row * stride + x * 4..row * stride + (x + width) * 4].fill(210);
            }
            let expected = Viewport {
                client,
                x,
                y,
                width,
                height,
            };
            let area = screen(&data);
            assert_eq!(area, expected);
            // A fast probe has no fresh central pixels. Check both changes
            // with a different fill outside the two freshly staged edges.
            let mut staging = vec![81u8; data.len()];
            let mut update = |d: &[u8]| {
                for (left, top, dw, dh) in area.probe_edges().unwrap() {
                    for row in top..top + dh {
                        let range = row * stride + left * 4..row * stride + (left + dw) * 4;
                        staging[range.clone()].copy_from_slice(&d[range]);
                    }
                }
                screen(&staging)
            };
            assert_eq!(update(&data), expected);
            let src = Pixels {
                data: &data,
                width: w,
                height: h,
                stride,
                bgra: true,
            };
            let image = area.pixels(&src);
            assert_eq!(image.gray(0, 0), 210);
            assert_eq!(image.gray(width - 1, height - 1), 210);
            assert_eq!(image.stride, stride);
            assert!(image.bgra);
            let (left, top, sw, sh) = area.shop();
            assert_eq!((left, sw, top + sh), (x, width, y + height));
            assert_eq!(top - y, height * 730 / 1000);
            let band = area.shop_pixels(&src);
            assert_eq!((band.width, band.height), (sw, sh));
            assert_eq!(band.gray(sw - 1, sh - 1), 210);
            // A single black UI panel should never change the play area.
            if x > 0 {
                for row in 0..h {
                    data[row * stride..row * stride + x * 4].fill(30);
                }
            } else {
                data[..stride * y].fill(30);
            }
            assert_eq!(screen(&data), full);
            assert_eq!(update(&data), full);
            data.fill(90);
            assert_eq!(screen(&data), full);
            assert_eq!(update(&data), full);
        }
    }
}
