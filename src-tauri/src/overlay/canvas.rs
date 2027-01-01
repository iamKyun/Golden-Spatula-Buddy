//! Premultiplied BGRA for UpdateLayeredWindow. GDI only sees nonempty, owned glyph buffers.
use super::*;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use tiny_skia::{
    Color, FillRule, GradientStop, IntSize, LinearGradient, Paint, Path, PathBuilder, Pixmap,
    PixmapMut, Point, SpreadMode, Stroke, Transform,
};

pub(super) fn bitmap(mut image: image::RgbaImage, w: u32, h: u32) -> Option<Pixmap> {
    // Filter premultiplied pixels so a transparent edge never picks up a dark fringe.
    for p in image.pixels_mut() {
        p.0.swap(0, 2);
        let alpha = u16::from(p[3]);
        for channel in &mut p.0[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    let data = image::imageops::resize(&image, w, h, image::imageops::FilterType::Triangle);
    Pixmap::from_vec(data.into_raw(), IntSize::from_wh(w, h)?)
}

pub(super) type Ink = u32; // 0xRRGGBB
fn color(ink: Ink, alpha: u8) -> Color {
    // Skia treats channel 0 as red. Our DIB uses it for blue, so swap at paint construction.
    Color::from_rgba8(ink as u8, (ink >> 8) as u8, (ink >> 16) as u8, alpha)
}

pub(super) struct Canvas {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> anyhow::Result<Self> {
        anyhow::ensure!((1..=16384).contains(&w) && (1..=8192).contains(&h));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() || bits.is_null() {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                anyhow::bail!("无法创建浮层绘制表面");
            }
            let old = SelectObject(dc, bmp.into());
            if old.is_invalid() {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                anyhow::bail!("无法选择浮层位图");
            }
            let mut surface = Self {
                dc,
                bmp,
                old,
                bits: bits.cast(),
                w,
                h,
            };
            surface.bytes().fill(0);
            Ok(surface)
        }
    }
    fn bytes(&mut self) -> &mut [u8] {
        // Top-down 32-bit DIB rows are DWORD-aligned. Only this thread owns the selected bitmap.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }
    fn pixmap(&mut self) -> PixmapMut<'_> {
        let (w, h) = (self.w, self.h);
        PixmapMut::from_bytes(self.bytes(), w as u32, h as u32).expect("32-bit DIB")
    }
    pub fn poly(&mut self, points: &[(f32, f32)], ink: Ink, alpha: u8) {
        self.shade(points, ink, ink, alpha);
    }

    pub fn shade(&mut self, points: &[(f32, f32)], top: Ink, bottom: Ink, alpha: u8) {
        self.draw(Self::polygon(points).as_ref(), top, bottom, alpha, None);
    }
    pub fn rim(&mut self, points: &[(f32, f32)], width: f32, top: Ink, bottom: Ink, alpha: u8) {
        self.draw(
            Self::polygon(points).as_ref(),
            top,
            bottom,
            alpha,
            Some(width),
        );
    }
    fn polygon(points: &[(f32, f32)]) -> Option<Path> {
        let &(x, y) = points.first()?;
        let mut p = PathBuilder::new();
        p.move_to(x, y);
        for &(x, y) in &points[1..] {
            p.line_to(x, y)
        }
        p.close();
        p.finish()
    }
    // A width of two radii gives a circle.
    pub fn pill(&mut self, [x, y, w, r]: [f32; 4], fill: [Ink; 2], edge: [Ink; 2], stroke: f32) {
        let mut p = PathBuilder::new();
        let a = x + r;
        let b = x + w - r;
        let k = 0.5522848 * r;
        p.move_to(a, y - r);
        p.line_to(b, y - r);
        p.cubic_to(b + k, y - r, b + r, y - k, b + r, y);
        p.cubic_to(b + r, y + k, b + k, y + r, b, y + r);
        p.line_to(a, y + r);
        p.cubic_to(a - k, y + r, a - r, y + k, a - r, y);
        p.cubic_to(a - r, y - k, a - k, y - r, a, y - r);
        p.close();
        let shape = p.finish();
        self.draw(shape.as_ref(), fill[0], fill[1], 244, None);
        self.draw(shape.as_ref(), edge[0], edge[1], 255, Some(stroke));
    }
    fn draw(&mut self, path: Option<&Path>, top: Ink, bottom: Ink, alpha: u8, width: Option<f32>) {
        let Some(path) = path else { return };
        let b = path.bounds();
        let mut paint = Paint::default();
        if top == bottom {
            paint.set_color(color(top, alpha));
        } else if let Some(shader) = LinearGradient::new(
            Point::from_xy(b.left(), b.top()),
            Point::from_xy(b.left(), b.bottom()),
            vec![
                GradientStop::new(0., color(top, alpha)),
                GradientStop::new(1., color(bottom, alpha)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            paint.shader = shader;
        } else {
            return;
        }
        if let Some(width) = width {
            self.pixmap().stroke_path(
                path,
                &paint,
                &Stroke {
                    width,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        } else {
            self.pixmap()
                .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    // HUD bitmaps are already premultiplied and in DIB channel order.
    pub fn blit(&mut self, image: &tiny_skia::Pixmap, x: f32, y: f32) {
        self.pixmap().draw_pixmap(
            x.round() as i32,
            y.round() as i32,
            image.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    pub fn write(&mut self, run: &Run, x: f32, center_y: f32, ink: Ink) {
        let x = x.round() as i32;
        let y = center_y.round() as i32 - run.h / 2;
        let (w, h) = (self.w, self.h);
        let dst = self.bytes();
        let rgb = [ink as u8, (ink >> 8) as u8, (ink >> 16) as u8, 255];
        for j in (-y).max(0)..run.h.min(h - y) {
            for i in (-x).max(0)..run.w.min(w - x) {
                let a = run.alpha[(j * run.w + i) as usize] as u32;
                if a == 0 {
                    continue;
                }
                let pos = (((j + y) * w + i + x) * 4) as usize;
                for (v, t) in dst[pos..pos + 4].iter_mut().zip(rgb) {
                    *v = ((u32::from(t) * a + u32::from(*v) * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    #[cfg(any(feature = "smoke", test))]
    pub fn image(&mut self) -> image::RgbaImage {
        let mut out = image::RgbaImage::new(self.w as u32, self.h as u32);
        for (p, src) in out.pixels_mut().zip(self.bytes().as_chunks::<4>().0) {
            let a = src[3] as u32;
            if a == 0 {
                continue;
            }
            let channel = |i: usize| ((src[i] as u32 * 255 + a / 2) / a).min(255) as u8;
            p.0 = [channel(2), channel(1), channel(0), a as u8];
        }
        out
    }
}

// Both the WebView and the native windows use the same two OFL files.
// GDI makes its own private copy. Windows releases it when the process exits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Face {
    Body,
    Action,
}
pub(super) const FONTS: [&str; 2] = [
    "fonts/ResourceHanRoundedCN-Medium.ttf",
    "fonts/SourceHanSansCN-Heavy.otf",
];
static REGISTERED: std::sync::OnceLock<[bool; 2]> = std::sync::OnceLock::new();
pub(super) fn register_fonts(read: impl Fn(&str) -> Option<Vec<u8>>) -> [bool; 2] {
    *REGISTERED.get_or_init(|| {
        FONTS.map(|name| {
            let Some(data) = read(name) else {
                return false;
            };
            if !data.starts_with(b"OTTO") && !data.starts_with(&[0, 1, 0, 0]) {
                return false;
            }
            let mut count = 0u32;
            let handle = unsafe {
                AddFontMemResourceEx(
                    data.as_ptr().cast(),
                    data.len() as u32,
                    None,
                    &raw mut count,
                )
            };
            !handle.is_invalid() && count > 0
        })
    })
}
pub(super) fn available() -> [bool; 2] {
    #[cfg(test)]
    {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
        register_fonts(|name| std::fs::read(dir.join(name)).ok())
    }
    #[cfg(not(test))]
    {
        REGISTERED.get().copied().unwrap_or_default()
    }
}

fn covers(dc: HDC, units: &[u16]) -> bool {
    if units.is_empty() {
        return false;
    }
    let mut ids = vec![0u16; units.len()];
    let found = unsafe {
        GetGlyphIndicesW(
            dc,
            windows::core::PCWSTR(units.as_ptr()),
            units.len() as i32,
            ids.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        )
    };
    found as usize == units.len() && !ids.contains(&u16::MAX)
}

// Keep one typeface for the whole line when a name contains an unusual glyph.
// The previous object remains selected when a candidate is rejected.
fn select_font(dc: HDC, units: &[u16], px: i32, face: Face) -> Option<(HFONT, HGDIOBJ)> {
    let [body, action] = available();
    for (enabled, family, fallback) in [
        (
            face == Face::Action && action,
            w!("Source Han Sans CN Heavy"),
            false,
        ),
        (body, w!("Resource Han Rounded CN Medium"), false),
        (true, w!("Microsoft YaHei UI"), true),
    ] {
        if !enabled {
            continue;
        }
        unsafe {
            let font = CreateFontW(
                -px,
                0,
                0,
                0,
                if fallback && face == Face::Action {
                    700
                } else {
                    400
                },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                family,
            );
            if font.is_invalid() {
                continue;
            }
            let old = SelectObject(dc, font.into());
            if !old.is_invalid() {
                if fallback || covers(dc, units) {
                    return Some((font, old));
                }
                SelectObject(dc, old);
            }
            let _ = DeleteObject(font.into());
        }
    }
    None
}

#[derive(Default)]
pub(super) struct Run {
    w: i32,
    h: i32,
    alpha: Vec<u8>,
}
impl Run {
    pub fn width(&self) -> f32 {
        self.w as f32
    }
    fn bake(s: &str, px: i32, face: Face, limit: i32) -> Option<Self> {
        if s.is_empty() || limit < 1 {
            return None;
        }
        // Rasterize once per cache miss. Coverage stays grayscale on a
        // transparent DIB regardless of the desktop's subpixel font settings.
        const SCALE: usize = 3;
        let limit = limit * SCALE as i32;
        let px = px * SCALE as i32;
        let mut dst = Canvas::new(limit, px * 2).ok()?;
        let mut units: Vec<u16> = s.encode_utf16().collect();
        let dc = dst.dc;
        unsafe {
            let (font, old) = select_font(dc, &units, px, face)?;
            let mut size = SIZE::default();
            let mut painted = false;
            SetTextColor(dc, COLORREF(0xffffff));
            SetTextCharacterExtra(dc, if face == Face::Action { 2 } else { 1 });
            SetBkMode(dc, TRANSPARENT);
            while !units.is_empty() && GetTextExtentPoint32W(dc, &units, &mut size).as_bool() {
                if size.cx <= limit {
                    painted = TextOutW(dc, 0, 0, &units).as_bool() && GdiFlush().as_bool();
                    break;
                }
                if units.last() == Some(&0x2026) {
                    units.pop();
                }
                if units.pop().is_some_and(|c| (0xdc00..=0xdfff).contains(&c)) {
                    units.pop();
                }
                if units.is_empty() {
                    break;
                }
                units.push(0x2026);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            if !painted || size.cx <= 0 || size.cy <= 0 {
                return None;
            }
            let w = (size.cx.min(limit) as usize).div_ceil(SCALE);
            let rows = size.cy.min(dst.h) as usize;
            let stride = limit as usize * 4;
            let src = dst.bytes();
            let mut alpha = Vec::with_capacity(w * rows.div_ceil(SCALE));
            let area = (SCALE * SCALE) as u16;
            for band in src[..stride * rows].chunks(stride * SCALE) {
                for x in 0..w {
                    let mut sum = 0u16;
                    for row in band.chunks_exact(stride) {
                        let start = x * SCALE * 4;
                        for p in row[start..start + SCALE * 4].as_chunks::<4>().0 {
                            sum += u16::from(p[1]);
                        }
                    }
                    alpha.push(((sum + area / 2) / area) as u8);
                }
            }
            // Align the actual glyphs, not the font's Latin ascender box.
            let first = alpha.iter().position(|a| *a > 0)? / w;
            let end = alpha.iter().rposition(|a| *a > 0)? / w + 1;
            alpha.copy_within(first * w..end * w, 0);
            alpha.truncate((end - first) * w);
            Some(Self {
                w: w as i32,
                h: (end - first) as i32,
                alpha,
            })
        }
    }
}
type Cached = (String, i32, Face, i32, Rc<Run>);
thread_local! {static TEXT:RefCell<VecDeque<Cached>>=const{RefCell::new(VecDeque::new())};}
pub(super) fn label(s: &str, px: f32, face: Face, limit: f32) -> Rc<Run> {
    cached_label(s, (px.round() as i32).clamp(10, 44), face, limit)
}

// The coach can be half as wide at 720p or 1.5 times as wide at 4K.
// Board and shop labels keep their independent legibility limits.
pub(super) fn coach_label(s: &str, px: f32, face: Face, limit: f32) -> Rc<Run> {
    cached_label(s, (px.round() as i32).clamp(4, 64), face, limit)
}

fn cached_label(s: &str, px: i32, face: Face, limit: f32) -> Rc<Run> {
    let s = s.trim();
    if s.is_empty() || limit < 1. {
        return Rc::default();
    }
    let limit = (limit as i32).min(1536);
    TEXT.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(hit) = cache
            .iter()
            .find(|(t, p, b, l, _)| t == s && *p == px && *b == face && *l == limit)
        {
            return hit.4.clone();
        }
        let Some(run) = Run::bake(s, px, face, limit).map(Rc::new) else {
            return Rc::default();
        };
        if cache.len() >= 80 {
            cache.pop_front();
        }
        cache.push_back((s.to_string(), px, face, limit, run.clone()));
        run
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selected(text: &str, face: Face) -> String {
        let c = Canvas::new(64, 64).unwrap();
        let units: Vec<_> = text.encode_utf16().collect();
        let (font, old) = select_font(c.dc, &units, 72, face).unwrap();
        let mut buf = [0u16; 64];
        unsafe {
            GetTextFaceW(c.dc, Some(&mut buf));
            SelectObject(c.dc, old);
            let _ = DeleteObject(font.into());
        }
        String::from_utf16_lossy(&buf[..buf.iter().position(|n| *n == 0).unwrap()])
    }
    #[test]
    fn private_faces_cover_the_board_and_fall_back_as_one_line() {
        assert_eq!(available(), [true, true]);
        let headline = selected("下吉格斯，上梅尔 · 3 金", Face::Action);
        let small = selected("史密奇 · 估计 8/9 羁绊", Face::Body);
        assert!(headline.contains("Heavy"), "{headline}");
        assert!(
            small.contains("Resource Han Rounded") || small.contains("资源圆体"),
            "{small}"
        );
        // An unassigned code point must force the entire line to the system face.
        let fallback = selected("羁绊\u{0378}", Face::Action);
        assert_ne!(fallback, headline);
        assert_ne!(fallback, small);
        let run = label("上奎桑提，补心之钢", 25., Face::Action, 300.);
        assert!(run.h > 18 && run.h <= 30 && run.w <= 300);
        assert!(run.alpha.iter().any(|a| (10..245).contains(a)));
        assert!(Rc::ptr_eq(
            &run,
            &label("上奎桑提，补心之钢", 25., Face::Action, 300.)
        ));
        assert_eq!(label("  ", 25., Face::Action, 300.).width(), 0.);
        assert!(label("上奎桑提，补心之钢", 25., Face::Action, 103.).w <= 103);
    }
}
