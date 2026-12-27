//! Premultiplied BGRA for UpdateLayeredWindow. GDI only sees nonempty, owned glyph buffers.
use super::*;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, PixmapMut, Point,
    SpreadMode, Stroke, Transform,
};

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
    // A width of two radii gives a circle for the spatula bezel.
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
    fn bake(s: &str, px: i32, weight: i32, limit: i32) -> Option<Self> {
        if s.is_empty() || limit < 1 {
            return None;
        }
        let mut dst = Canvas::new(limit, px * 2).ok()?;
        let mut units: Vec<u16> = s.encode_utf16().collect();
        let dc = dst.dc;
        unsafe {
            let font = CreateFontW(
                -px,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Microsoft YaHei UI"),
            );
            if font.is_invalid() {
                return None;
            }
            let old = SelectObject(dc, font.into());
            let mut size = SIZE::default();
            let mut painted = false;
            if !old.is_invalid() {
                SetTextColor(dc, COLORREF(0xffffff));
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
            }
            let _ = DeleteObject(font.into());
            if !painted || size.cx <= 0 || size.cy <= 0 {
                return None;
            }
            let (w, h) = (size.cx.min(limit), size.cy.min(dst.h));
            let src = dst.bytes();
            let mut alpha = Vec::with_capacity((w * h) as usize);
            for row in src.chunks_exact(limit as usize * 4).take(h as usize) {
                alpha.extend(row.as_chunks::<4>().0.iter().take(w as usize).map(|p| p[1]));
            }
            Some(Self { w, h, alpha })
        }
    }
}
type Cached = (String, i32, i32, i32, Rc<Run>);
thread_local! {static TEXT:RefCell<VecDeque<Cached>>=const{RefCell::new(VecDeque::new())};}
pub(super) fn label(s: &str, px: f32, bold: bool, limit: f32) -> Rc<Run> {
    let s = s.trim();
    if s.is_empty() || limit < 1. {
        return Rc::default();
    }
    let px = (px.round() as i32).clamp(10, 44);
    let weight = if bold { 700 } else { 400 };
    let limit = (limit as i32).min(1536);
    TEXT.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(hit) = cache
            .iter()
            .find(|(t, p, b, l, _)| t == s && *p == px && *b == weight && *l == limit)
        {
            return hit.4.clone();
        }
        let Some(run) = Run::bake(s, px, weight, limit).map(Rc::new) else {
            return Rc::default();
        };
        if cache.len() >= 80 {
            cache.pop_front();
        }
        cache.push_back((s.to_string(), px, weight, limit, run.clone()));
        run
    })
}
