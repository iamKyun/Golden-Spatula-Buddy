//! Static gold ornament and cached local icons. Only the HUD thread owns this cache.
use super::*;
use std::{collections::VecDeque, io::Read, path::PathBuf, rc::Rc};
use tiny_skia::{IntSize, Pixmap};

const GOLD: Ink = 0xffdf9a;
const WHITE: Ink = 0xfffbed;
const AQUA: Ink = 0xaaf7dc;

fn bitmap(mut image: image::RgbaImage, w: u32, h: u32) -> Option<Pixmap> {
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

struct Skin {
    wing: Pixmap,
    robot: Pixmap,
    coin: Pixmap,
    spatula: Pixmap,
}

impl Skin {
    fn at(u: f32) -> Option<Self> {
        let decode = |png: &[u8]| {
            let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            let px = |n: u32| (n as f32 * u * 0.5).round() as u32;
            let (w, h) = img.dimensions();
            bitmap(img, px(w), px(h))
        };
        Some(Self {
            wing: decode(include_bytes!("../../assets/overlay/wing.png"))?,
            robot: decode(include_bytes!("../../assets/overlay/robot.png"))?,
            coin: decode(include_bytes!("../../assets/overlay/coin.png"))?,
            spatula: decode(include_bytes!("../../assets/overlay/spatula.png"))?,
        })
    }
}

struct Icon {
    key: String,
    size: u32,
    pixels: Option<Rc<Pixmap>>,
    read_at: Instant,
}
#[derive(Default)]
pub(super) struct Art {
    dir: PathBuf,
    icons: VecDeque<Icon>,
    skin: Option<Skin>,
}
impl Art {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            ..Default::default()
        }
    }
    fn skin(&mut self, u: f32) -> Option<&Skin> {
        if self
            .skin
            .as_ref()
            .is_none_or(|s| s.wing.width() != (480. * u).round() as u32)
        {
            self.skin = Skin::at(u);
        }
        self.skin.as_ref()
    }
    fn icon(&mut self, season: u16, kind: char, id: &str, u: f32) -> Option<Rc<Pixmap>> {
        if self.dir.as_os_str().is_empty()
            || !(1..=999).contains(&season)
            || !crate::data::valid_id(id)
        {
            return None;
        }
        let key = format!("{season}-{kind}{id}.png");
        let size = (if kind == 'h' { 77. } else { 22. } * u).round() as u32;
        if let Some(hit) = self.icons.iter().find(|i| {
            i.key == key
                && i.size == size
                && (i.pixels.is_some() || i.read_at.elapsed() < Duration::from_secs(30))
        }) {
            return hit.pixels.clone();
        }
        let pixels = self.read_icon(&key, size, kind == 'h').map(Rc::new);
        if self.icons.len() >= 32 {
            self.icons.pop_front();
        }
        self.icons.push_back(Icon {
            key,
            size,
            pixels: pixels.clone(),
            read_at: Instant::now(),
        });
        pixels
    }
    fn read_icon(&self, key: &str, size: u32, portrait: bool) -> Option<Pixmap> {
        let mut bytes = Vec::new();
        std::fs::File::open(self.dir.join(key))
            .ok()?
            .take(512 * 1024)
            .read_to_end(&mut bytes)
            .ok()?;
        let reader =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
        let (w, h) = reader.into_dimensions().ok()?;
        if !(8..=512).contains(&w) || !(8..=512).contains(&h) {
            return None;
        }
        let mut image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        for (x, y, p) in image.enumerate_pixels_mut() {
            if portrait {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let dy = (y as f32 + 0.5) / h as f32 - 0.5;
                let coverage = ((36. / 77. - dx.hypot(dy)) * size as f32 + 0.5).clamp(0., 1.);
                p[3] = (p[3] as f32 * coverage).round() as u8;
            } else {
                p.0[..3].copy_from_slice(&[130, 249, 229]);
            }
        }
        bitmap(image, size, size)
    }
}

pub(super) struct Caption<'a> {
    line: &'a str,
    scale: f32,
    pub width: i32,
    pub height: i32,
}

impl<'a> Caption<'a> {
    pub fn new(v: &'a View, w: i32, f: i32) -> Option<Self> {
        let stacked = !v.plan.heading.trim().is_empty();
        let line = [&v.plan.ai, &v.plan.step, &v.plan.watch]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .or_else(|| stacked.then_some("核对本轮局势…"))?;
        let u = f as f32 / 22.;
        let (scale, width, height) = if stacked {
            let u = u.min(w as f32 * 0.217 / 480.).max(0.54);
            (u, (480. * u).round() as i32, (114. * u).round() as i32)
        } else {
            let run = label(line, 22. * u, Face::Action, 450. * u);
            let stage = Self::stage(v, u);
            (
                u,
                (run.width() + stage.width() + if stage.width() > 0. { 58. * u } else { 36. * u })
                    .ceil() as i32,
                2 * f,
            )
        };
        Some(Self {
            line,
            scale,
            width,
            height,
        })
    }
    fn stage(v: &View, u: f32) -> Rc<canvas::Run> {
        if v.strip.pc {
            Rc::default()
        } else {
            label(&v.plan.round, 19. * u, Face::Body, 71. * u)
        }
    }
    pub fn paint(&self, c: &mut Canvas, v: &View, art: &mut Art) {
        let p = &v.plan;
        let u = self.scale;
        if p.heading.trim().is_empty() {
            let mid = self.height as f32 / 2.;
            c.pill(
                [2., mid, self.width as f32 - 4., mid - 2.],
                [0x173447, 0x091420],
                [GOLD, 0x925e27],
                u,
            );
            let stage = Self::stage(v, u);
            c.write(&stage, 18. * u, mid, accent(&v.theme));
            let x = if stage.width() > 0. {
                stage.width() + 40. * u
            } else {
                18. * u
            };
            c.write(
                &label(self.line, 22. * u, Face::Action, 450. * u),
                x,
                mid,
                WHITE,
            );
            return;
        }

        let hero = art.icon(p.season, 'h', &p.focus.portrait, u);
        let trait_icon = art.icon(p.season, 't', &p.focus.trait_icon, u);
        let Some(skin) = art.skin(u) else { return };
        c.blit(&skin.wing, 0., 0.);
        let portrait = hero.as_deref().unwrap_or(&skin.spatula);
        c.blit(
            portrait,
            61. * u - portrait.width() as f32 / 2.,
            57. * u - portrait.height() as f32 / 2.,
        );
        c.blit(&skin.robot, 74. * u, u);

        let offer = p.focus.offer.as_ref();
        let source = if p.from_task { "任务" } else { "估计" };
        let dial = offer.is_some() || p.traits.is_some();
        let right = if dial { 344. } else { 405. };
        let heading = match (offer, p.traits) {
            (Some(_), Some(n)) => {
                let task = p.heading.split('·').next().unwrap_or_default().trim();
                format!("{task} · {source} {n}/9")
            }
            _ => p.heading.clone(),
        };
        let title = fit(&heading, 17., (right - 147.) * u, u);
        let ink = match v.theme.as_str() {
            "jade" | "violet" | "ocean" => accent(&v.theme),
            _ => 0xf6d89c,
        };
        c.write(&title, 147. * u, 38. * u, ink);
        let end = if dial { 335. } else { 388. };
        let x = 157. * u + title.width();
        if x + 9. * u < end * u {
            c.poly(
                &[
                    (x, 37.5 * u),
                    (end * u, 37.5 * u),
                    (end * u, 38.5 * u),
                    (x, 38.5 * u),
                ],
                GOLD,
                126,
            );
            diamond(c, end * u, 38. * u, 3. * u, 0xffecb3);
        }
        let budget = (right - 121.) * u;
        let y = 69. * u;
        if let Some(deal) = offer {
            shop_dial(c, deal.slots, u);
            let note = fit(&deal.note, if deal.buy { 21. } else { 17. }, 120. * u, u);
            let gap = if deal.buy { 47. * u } else { 10. * u };
            let name = fit(self.line, 29., budget - note.width() - gap, u);
            bold(c, &name, 121. * u, y, WHITE, u);
            let x = 121. * u + name.width();
            if deal.buy {
                c.blit(&skin.coin, x + 16. * u, 56. * u);
            }
            c.write(
                &note,
                x + gap,
                y,
                if deal.buy { 0xffe693 } else { 0xffc2a6 },
            );
            return;
        }
        if let Some(n) = p.traits {
            progress(c, n, source, u);
        }
        // Colour an exchange only when its two IDs were checked by the planner.
        if let Some((out, into)) = self
            .line
            .split_once('，')
            .filter(|(a, b)| p.transfer && a.starts_with('下') && b.starts_with('上'))
        {
            let space = budget - 42. * u;
            let left = fit(out, 23., space * 0.52, u);
            let right = fit(into, 29., space - left.width(), u);
            c.write(&left, 121. * u, y, 0xffc2a6);
            let x = 121. * u + left.width();
            let pt = |a: f32, b: f32| (x + a * u, y + b * u);
            c.poly(
                &[
                    pt(11., -1.),
                    pt(25., -1.),
                    pt(21., -6.),
                    pt(31., 0.),
                    pt(21., 6.),
                    pt(25., 1.),
                    pt(11., 1.),
                ],
                GOLD,
                255,
            );
            bold(c, &right, x + 42. * u, y, AQUA, u);
        } else if let (Some(icon), Some((verb, name))) = (trait_icon, self.line.split_once("，补"))
        {
            let suffix = fit(name, 20., budget * 0.40, u);
            let run = fit(verb, 29., budget - suffix.width() - 43. * u, u);
            bold(c, &run, 121. * u, y, WHITE, u);
            let x = 121. * u + run.width();
            c.blit(&icon, x + 15. * u, 58. * u);
            c.write(&suffix, x + 43. * u, y, 0x9effee);
        } else {
            let action = fit(self.line, 29., budget, u);
            let tint = if p.ai.is_empty() { WHITE } else { 0xe2fffc };
            bold(c, &action, 121. * u, y, tint, u);
        }
    }
}

// Measure the available advance before asking the font cache to ellipsize.
fn fit(text: &str, size: f32, budget: f32, u: f32) -> Rc<canvas::Run> {
    let advance: f32 = text
        .chars()
        .map(|c| {
            if c == ' ' {
                0.25
            } else if c.is_ascii() {
                0.6
            } else {
                1.02
            }
        })
        .sum();
    let px = (budget / advance.max(1.)).floor().clamp(15. * u, size * u);
    label(text, px, Face::Body, budget)
}
fn bold(c: &mut Canvas, run: &canvas::Run, x: f32, y: f32, color: Ink, u: f32) {
    c.write(run, x, y + 1.3 * u, 0x041221);
    if u >= 0.85 && run.width() > 0. {
        c.write(run, x + u, y, color);
    }
    c.write(run, x, y, color);
}
fn diamond(c: &mut Canvas, x: f32, y: f32, r: f32, color: Ink) {
    c.poly(
        &[(x - r, y), (x, y - r), (x + r, y), (x, y + r)],
        color,
        255,
    );
}

fn dial(c: &mut Canvas, u: f32) {
    c.pill(
        [352. * u, 57. * u, 66. * u, 33. * u],
        [0x071b2d, 0x061829],
        [0x284c60, 0x1b4056],
        u,
    );
}
fn point(degrees: f32, r: f32, u: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    ((385. + cos * r) * u, (57. + sin * r) * u)
}
fn arc(c: &mut Canvas, start: f32, sweep: f32, r: f32, width: f32, color: Ink, u: f32) {
    let count = (sweep / 5.).ceil() as usize;
    let points: Vec<_> = (0..=count)
        .chain((0..=count).rev())
        .enumerate()
        .map(|(j, i)| {
            point(
                start + sweep * i as f32 / count as f32,
                r + if j > count { -width / 2. } else { width / 2. },
                u,
            )
        })
        .collect();
    c.poly(&points, color, 255);
}
fn progress(c: &mut Canvas, n: u8, source: &str, u: f32) {
    dial(c, u);
    for i in 0..9 {
        arc(
            c,
            -88. + 40. * i as f32,
            35.,
            30.4,
            3.2,
            if i < n { 0x80f7e0 } else { 0x304d5f },
            u,
        );
    }
    if n > 0 {
        let (x, y) = point(n as f32 * 40. - 93., 30.4, u);
        diamond(c, x, y, 3.5 * u, 0xe1ffff);
    }
    let major = label(&n.to_string(), 28. * u, Face::Body, 22. * u);
    bold(c, &major, 381. * u - major.width(), 51. * u, WHITE, u);
    c.write(
        &label("/9", 16. * u, Face::Body, 22. * u),
        383. * u,
        53. * u,
        0xbeedef,
    );
    let hint = label(source, 13. * u, Face::Body, 43. * u);
    c.write(&hint, 385. * u - hint.width() / 2., 71. * u, 0x90d8da);
}
fn shop_dial(c: &mut Canvas, slots: u8, u: f32) {
    dial(c, u);
    arc(c, -65., 296., 32., 1.6, GOLD, u);
    let positions: Vec<_> = (0..5)
        .filter(|&i| slots & (1 << i) != 0)
        .map(|i| (i + 1).to_string())
        .collect();
    let text = if positions.len() <= 2 {
        format!("{}格", positions.join("、"))
    } else {
        format!("{}张", positions.len())
    };
    let cells = label(&text, 15. * u, Face::Body, 56. * u);
    c.write(&cells, 385. * u - cells.width() / 2., 52. * u, GOLD);
    for i in 0..5 {
        let x = (367.5 + 7.5 * i as f32) * u;
        c.poly(
            &[
                (x, 66. * u),
                (x + 5. * u, 66. * u),
                (x + 5. * u, 75. * u),
                (x, 75. * u),
            ],
            if slots & (1 << i) != 0 {
                0xfbce6c
            } else {
                0x40546b
            },
            255,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasonal_icons_are_bounded_cached_and_clipped() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "buddy-wing-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("19-h3558.png");
        image::RgbaImage::from_pixel(128, 128, image::Rgba([251, 120, 30, 255])).save(&file)?;
        let mut art = Art::new(dir.clone());
        let first = art.icon(19, 'h', "3558", 1.).unwrap();
        assert_eq!(first.width(), 77);
        assert_eq!(&first.data()[..4], &[0; 4]);
        let center = (38 * 77 + 38) * 4;
        assert_eq!(&first.data()[center..center + 4], &[30, 120, 251, 255]);
        std::fs::remove_file(file)?;
        assert!(Rc::ptr_eq(&first, &art.icon(19, 'h', "3558", 1.).unwrap()));
        assert!(art.icon(16, 'h', "3558", 1.).is_none());
        assert!(art.icon(19, 'h', "../3558", 1.).is_none());
        assert!(art.icon(19, 'h', "3558", 1.5).is_none());
        assert!(art.icon(19, 't', "3558", 1.).is_none());
        std::fs::remove_dir(dir)?;
        Ok(())
    }
}
