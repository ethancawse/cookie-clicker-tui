//! CSS-style text for Full mode: real font faces at arbitrary pixel sizes,
//! fractional pen positions, `font-variant: small-caps`, synthetic oblique
//! and blurred `text-shadow`s, rasterized per string.
//!
//! Metrics follow Chrome on Windows (DirectWrite): `line-height: normal` is
//! rounded ascent + rounded descent + rounded line gap.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use super::font::{OutlinePt, ParsedFont, RgbaBitmap, MERRIWEATHER_BLACK_DATA};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// `'Merriweather', Georgia, serif` — the game ships only the Black (900) face.
    Merriweather,
    /// `Tahoma, Arial, sans-serif` — body text.
    Tahoma,
    Georgia,
    Arial,
    /// `Courier, monospace`.
    Courier,
    /// `Comic Sans MS` (`.close`, `.menuClose`).
    ComicSans,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    pub family: Family,
    /// `font-size` in CSS px.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub small_caps: bool,
}

impl Font {
    pub const fn new(family: Family, size: f64) -> Self {
        Self { family, size, bold: false, italic: false, small_caps: false }
    }
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    pub const fn small_caps(mut self) -> Self {
        self.small_caps = true;
        self
    }
    pub const fn sized(mut self, size: f64) -> Self {
        self.size = size;
        self
    }
}

/// One CSS `text-shadow` entry, in CSS px. `color` is `0xAARRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub color: u32,
}

impl Shadow {
    pub const fn new(x: f64, y: f64, blur: f64, color: u32) -> Self {
        Self { x, y, blur, color }
    }
}

/// `text-shadow: 0px 1px 4px #000` — the game's standard title shadow.
pub const SHADOW_SOFT: &[Shadow] = &[Shadow::new(0.0, 1.0, 4.0, 0xff000000)];
/// `#cookies`: four 1px black outlines plus the soft drop shadow.
pub const SHADOW_OUTLINE: &[Shadow] = &[
    Shadow::new(1.0, 0.0, 0.0, 0xff000000),
    Shadow::new(-1.0, 0.0, 0.0, 0xff000000),
    Shadow::new(0.0, 1.0, 0.0, 0xff000000),
    Shadow::new(0.0, -1.0, 0.0, 0xff000000),
    Shadow::new(0.0, 1.0, 4.0, 0xff000000),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct FaceKey {
    family: Family,
    bold: bool,
    italic: bool,
}

pub(crate) struct Face {
    font: ParsedFont,
    /// Chrome synthesizes an oblique when no italic face exists.
    oblique: bool,
}

type FaceSlot = Option<Arc<Face>>;

fn faces() -> &'static Mutex<HashMap<FaceKey, FaceSlot>> {
    static FACES: OnceLock<Mutex<HashMap<FaceKey, FaceSlot>>> = OnceLock::new();
    FACES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
        dirs.push(PathBuf::from(win).join("Fonts"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
    } else {
        dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(&home).join("Library/Fonts"));
            dirs.push(PathBuf::from(&home).join(".local/share/fonts"));
            dirs.push(PathBuf::from(home).join(".fonts"));
        }
        for d in [
            "/usr/share/fonts/truetype/msttcorefonts",
            "/usr/share/fonts/truetype/dejavu",
            "/usr/share/fonts/truetype/liberation2",
            "/usr/share/fonts/truetype/liberation",
            "/usr/share/fonts/TTF",
            "/usr/share/fonts/dejavu",
            "/usr/share/fonts/liberation",
            "/usr/share/fonts/truetype",
        ] {
            dirs.push(PathBuf::from(d));
        }
    }
    dirs
}

/// File names to try, best first: (name, has_bold, has_italic).
fn candidates(key: FaceKey) -> Vec<(&'static str, bool, bool)> {
    let (b, i) = (key.bold, key.italic);
    let pick = |r: &'static str, bd: &'static str, it: &'static str, bi: &'static str| match (b, i) {
        (false, false) => (r, false, false),
        (true, false) => (bd, true, false),
        (false, true) => (it, false, true),
        (true, true) => (bi, true, true),
    };
    match key.family {
        Family::Merriweather => vec![],
        Family::Tahoma => vec![
            if b { ("tahomabd.ttf", true, false) } else { ("tahoma.ttf", false, false) },
            if b { ("Tahoma Bold.ttf", true, false) } else { ("Tahoma.ttf", false, false) },
            pick("Verdana.ttf", "Verdana Bold.ttf", "Verdana Italic.ttf", "Verdana Bold Italic.ttf"),
            pick("arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"),
            pick("LiberationSans-Regular.ttf", "LiberationSans-Bold.ttf", "LiberationSans-Italic.ttf", "LiberationSans-BoldItalic.ttf"),
            pick("DejaVuSans.ttf", "DejaVuSans-Bold.ttf", "DejaVuSans-Oblique.ttf", "DejaVuSans-BoldOblique.ttf"),
        ],
        Family::Georgia => vec![
            pick("georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"),
            pick("Georgia.ttf", "Georgia Bold.ttf", "Georgia Italic.ttf", "Georgia Bold Italic.ttf"),
            pick("LiberationSerif-Regular.ttf", "LiberationSerif-Bold.ttf", "LiberationSerif-Italic.ttf", "LiberationSerif-BoldItalic.ttf"),
            pick("DejaVuSerif.ttf", "DejaVuSerif-Bold.ttf", "DejaVuSerif-Italic.ttf", "DejaVuSerif-BoldItalic.ttf"),
        ],
        Family::Arial => vec![
            pick("arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"),
            pick("Arial.ttf", "Arial Bold.ttf", "Arial Italic.ttf", "Arial Bold Italic.ttf"),
            pick("LiberationSans-Regular.ttf", "LiberationSans-Bold.ttf", "LiberationSans-Italic.ttf", "LiberationSans-BoldItalic.ttf"),
            pick("DejaVuSans.ttf", "DejaVuSans-Bold.ttf", "DejaVuSans-Oblique.ttf", "DejaVuSans-BoldOblique.ttf"),
        ],
        Family::Courier => vec![
            pick("cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"),
            pick("Courier New.ttf", "Courier New Bold.ttf", "Courier New Italic.ttf", "Courier New Bold Italic.ttf"),
            pick("LiberationMono-Regular.ttf", "LiberationMono-Bold.ttf", "LiberationMono-Italic.ttf", "LiberationMono-BoldItalic.ttf"),
            pick("DejaVuSansMono.ttf", "DejaVuSansMono-Bold.ttf", "DejaVuSansMono-Oblique.ttf", "DejaVuSansMono-BoldOblique.ttf"),
        ],
        Family::ComicSans => vec![
            pick("comic.ttf", "comicbd.ttf", "comici.ttf", "comicz.ttf"),
            if b { ("Comic Sans MS Bold.ttf", true, false) } else { ("Comic Sans MS.ttf", false, false) },
            pick("arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"),
            pick("Arial.ttf", "Arial Bold.ttf", "Arial Italic.ttf", "Arial Bold Italic.ttf"),
            pick("LiberationSans-Regular.ttf", "LiberationSans-Bold.ttf", "LiberationSans-Italic.ttf", "LiberationSans-BoldItalic.ttf"),
            pick("DejaVuSans.ttf", "DejaVuSans-Bold.ttf", "DejaVuSans-Oblique.ttf", "DejaVuSans-BoldOblique.ttf"),
        ],
    }
}

fn load_face(key: FaceKey) -> Option<Arc<Face>> {
    if key.family == Family::Merriweather {
        // Every weight maps to the Black face, as in the game's @font-face rules.
        let font = ParsedFont::parse(MERRIWEATHER_BLACK_DATA.to_vec())?;
        return Some(Arc::new(Face { font, oblique: key.italic }));
    }
    let dirs = font_dirs();
    for (name, _, has_italic) in candidates(key) {
        for dir in &dirs {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                if let Some(font) = ParsedFont::parse(bytes) {
                    return Some(Arc::new(Face { font, oblique: key.italic && !has_italic }));
                }
            }
        }
    }
    // Missing bold/italic file: fall back to the plain face of the same family.
    if key.bold || key.italic {
        let plain = face(FaceKey { family: key.family, bold: false, italic: false })?;
        let font = ParsedFont::parse(plain.font.data_clone())?;
        return Some(Arc::new(Face { font, oblique: key.italic }));
    }
    None
}

fn face(key: FaceKey) -> Option<Arc<Face>> {
    if let Some(slot) = faces().lock().unwrap().get(&key) {
        return slot.clone();
    }
    let loaded = load_face(key);
    faces().lock().unwrap().insert(key, loaded.clone());
    loaded
}

fn face_for(font: &Font) -> Option<Arc<Face>> {
    face(FaceKey { family: font.family, bold: font.bold, italic: font.italic })
}

/// Faces tried for characters the requested face lacks.
fn fallback_faces(font: &Font) -> impl Iterator<Item = Arc<Face>> {
    let (own, bold, italic) = (font.family, font.bold, font.italic);
    [Family::Tahoma, Family::Arial, Family::Georgia]
        .into_iter()
        .filter(move |f| *f != own)
        .filter_map(move |family| face(FaceKey { family, bold, italic }))
}

/// Vertical metrics in CSS px, rounded like Blink.
#[derive(Clone, Copy, Debug)]
pub struct LineMetrics {
    pub ascent: f64,
    pub descent: f64,
    pub line_gap: f64,
}

impl LineMetrics {
    /// `line-height: normal`.
    pub fn normal(&self) -> f64 {
        self.ascent + self.descent + self.line_gap
    }
    /// Baseline offset from the top of a line box of `line_height`.
    pub fn baseline_in(&self, line_height: f64) -> f64 {
        ((line_height - (self.ascent + self.descent)) / 2.0).floor() + self.ascent
    }
}

pub fn line_metrics(font: &Font) -> LineMetrics {
    let Some(face) = face_for(font) else {
        return LineMetrics { ascent: (font.size * 0.9).round(), descent: (font.size * 0.25).round(), line_gap: 0.0 };
    };
    let f = &face.font;
    let s = font.size / f.em as f64;
    LineMetrics {
        ascent: (f.ascent as f64 * s).round(),
        descent: (f.descent as f64 * s).round(),
        line_gap: (f.line_gap as f64 * s).round(),
    }
}

/// Chrome's synthetic small caps scale, for faces without `smcp`.
const SMALL_CAPS: f64 = 0.7;

struct Shaped {
    face: Arc<Face>,
    gid: usize,
    /// Pen position in CSS px from the start of the run.
    x: f64,
    /// Glyph em size in CSS px.
    size: f64,
}

fn shape(font: &Font, text: &str, letter_spacing: f64) -> (Vec<Shaped>, f64) {
    let Some(primary) = face_for(font) else {
        return (Vec::new(), 0.0);
    };
    // Like Blink: OpenType small capitals when the face has them, otherwise
    // lowercase is synthesized as scaled-down capitals.
    let real_small_caps = font.small_caps && primary.font.has_small_caps();
    let mut out: Vec<Shaped> = Vec::with_capacity(text.len());
    let mut pen = 0.0;
    for c in text.chars() {
        let lower = font.small_caps && c.is_lowercase();
        let (c, size) = if lower && !real_small_caps {
            (c.to_uppercase().next().unwrap_or(c), font.size * SMALL_CAPS)
        } else {
            (c, font.size)
        };
        let c = match c {
            '\u{a0}' => ' ',
            '\t' => ' ',
            other => other,
        };
        let mut chosen = (Arc::clone(&primary), primary.font.glyph_id(c as u32));
        if chosen.1 == 0 && c != ' ' {
            if let Some(fb) = fallback_faces(font).find(|f| f.font.glyph_id(c as u32) != 0) {
                let gid = fb.font.glyph_id(c as u32);
                chosen = (fb, gid);
            }
        }
        let (face, mut gid) = chosen;
        if lower && real_small_caps && Arc::ptr_eq(&face, &primary) {
            gid = face.font.small_cap(gid);
        }
        let adv = if gid == 0 && c == ' ' {
            face.font.em as f64 / 4.0
        } else {
            face.font.glyph_advance(gid) as f64
        };
        if let Some(prev) = out.last() {
            if Arc::ptr_eq(&prev.face, &face) && prev.size == size {
                pen += face.font.kerning(prev.gid, gid) as f64 * size / face.font.em as f64;
            }
        }
        out.push(Shaped { face: Arc::clone(&face), gid, x: pen, size });
        pen += adv * size / face.font.em as f64 + letter_spacing;
    }
    (out, pen)
}

/// Advance width of `text` in CSS px.
pub fn measure(font: &Font, text: &str, letter_spacing: f64) -> f64 {
    shape(font, text, letter_spacing).1
}

/// Greedy word wrap at spaces; words longer than `max_w` stay whole.
pub fn wrap(font: &Font, text: &str, max_w: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split(' ').filter(|w| !w.is_empty()) {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if !cur.is_empty() && measure(font, &cand, 0.0) > max_w {
                lines.push(std::mem::replace(&mut cur, word.to_string()));
            } else {
                cur = cand;
            }
        }
        lines.push(cur);
    }
    lines
}

/// Rasterized text with its device-pixel origin relative to the requested
/// pen start `(floor(x), floor(baseline))`.
pub(crate) struct TextBitmap {
    pub bmp: RgbaBitmap,
    pub left: i32,
    pub top: i32,
    /// Advance in CSS px.
    pub advance: f64,
}

#[derive(Clone, Copy)]
struct Edge {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn flatten(contours: &[Vec<OutlinePt>], tf: impl Fn(f64, f64) -> (f64, f64), edges: &mut Vec<Edge>) {
    for contour in contours {
        if contour.is_empty() {
            continue;
        }
        let mut pts: Vec<(f64, f64, bool)> = contour.iter().map(|p| {
            let (x, y) = tf(p.x, p.y);
            (x, y, p.on)
        }).collect();
        pts.push(pts[0]);
        let mut i = 1;
        while i < pts.len() {
            let a = pts[i - 1];
            let b = pts[i];
            if b.2 {
                edges.push(Edge { x0: a.0, y0: a.1, x1: b.0, y1: b.1 });
                i += 1;
            } else if i + 1 < pts.len() {
                let c = pts[i + 1];
                let span = ((a.0 - b.0).hypot(a.1 - b.1) + (b.0 - c.0).hypot(b.1 - c.1)).max(1.0);
                let steps = (span.sqrt() * 1.5).ceil().clamp(2.0, 24.0) as usize;
                let mut last = (a.0, a.1);
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let u = 1.0 - t;
                    let p = (u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0, u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1);
                    edges.push(Edge { x0: last.0, y0: last.1, x1: p.0, y1: p.1 });
                    last = p;
                }
                i += 2;
            } else {
                break;
            }
        }
    }
}

/// Non-zero winding coverage with exact horizontal spans and `SUB` vertical samples.
fn fill_coverage(edges: &[Edge], w: usize, h: usize) -> Vec<f32> {
    const SUB: usize = 8;
    let mut cov = vec![0f32; w * h];
    let mut cross: Vec<(f64, i32)> = Vec::with_capacity(32);
    let weight = 1.0 / SUB as f32;
    for row in 0..h * SUB {
        let y = (row as f64 + 0.5) / SUB as f64;
        cross.clear();
        for e in edges {
            if (e.y0 > y) != (e.y1 > y) {
                let x = e.x0 + (e.x1 - e.x0) * (y - e.y0) / (e.y1 - e.y0);
                cross.push((x, if e.y1 > e.y0 { 1 } else { -1 }));
            }
        }
        if cross.len() < 2 {
            continue;
        }
        cross.sort_by(|a, b| a.0.total_cmp(&b.0));
        let line = &mut cov[(row / SUB) * w..(row / SUB + 1) * w];
        let mut wind = 0;
        let mut start = 0.0;
        for &(x, d) in &cross {
            let was = wind;
            wind += d;
            if was == 0 && wind != 0 {
                start = x;
            } else if was != 0 && wind == 0 {
                let (l, r) = (start.max(0.0), x.min(w as f64));
                if r <= l {
                    continue;
                }
                let (li, ri) = (l.floor() as usize, (r.ceil() as usize).min(w));
                for (px, cell) in line.iter_mut().enumerate().take(ri).skip(li) {
                    let c = (r.min(px as f64 + 1.0) - l.max(px as f64)).max(0.0) as f32;
                    *cell += c * weight;
                }
            }
        }
    }
    cov
}

pub(crate) fn gaussian_blur(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    if sigma < 0.3 {
        return src.to_vec();
    }
    let r = (sigma * 3.0).ceil() as isize;
    let kernel: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
    let sum: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.iter().map(|k| k / sum).collect();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                let sx = x as isize + k as isize - r;
                if sx >= 0 && (sx as usize) < w {
                    acc += src[y * w + sx as usize] * kv;
                }
            }
            tmp[y * w + x] = acc;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                let sy = y as isize + k as isize - r;
                if sy >= 0 && (sy as usize) < h {
                    acc += tmp[sy as usize * w + x] * kv;
                }
            }
            out[y * w + x] = acc;
        }
    }
    out
}

/// Grayscale text contrast close to Chrome/DirectWrite on a dark background.
fn contrast(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    c.powf(0.80)
}

/// Rasterize `text` with its pen start at device `(x_dev, baseline_dev)`.
/// Only the fractional parts of the origin matter; the caller places the
/// bitmap at `floor(origin) + (left, top)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rasterize(
    font: &Font,
    text: &str,
    color: u32,
    shadows: &[Shadow],
    letter_spacing: f64,
    zoom: f64,
    frac_x: f64,
    frac_y: f64,
) -> Option<TextBitmap> {
    let (glyphs, advance) = shape(font, text, letter_spacing);
    let mut edges = Vec::new();
    for g in &glyphs {
        if g.gid == 0 {
            continue;
        }
        let mut budget = 24;
        let Some(contours) = g.face.font.outline(g.gid, &mut budget) else {
            continue;
        };
        let s = g.size * zoom / g.face.font.em as f64;
        let pen = frac_x + g.x * zoom;
        let skew = if g.face.oblique { 0.20 } else { 0.0 };
        flatten(&contours, |x, y| (pen + (x + y * skew) * s, frac_y - y * s), &mut edges);
    }
    if edges.is_empty() {
        return Some(TextBitmap { bmp: RgbaBitmap { width: 0, height: 0, data: Vec::new() }, left: 0, top: 0, advance });
    }
    let (mut minx, mut miny, mut maxx, mut maxy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for e in &edges {
        minx = minx.min(e.x0).min(e.x1);
        maxx = maxx.max(e.x0).max(e.x1);
        miny = miny.min(e.y0).min(e.y1);
        maxy = maxy.max(e.y0).max(e.y1);
    }
    // Room for every shadow's offset and blur.
    let mut pad_l: f64 = 1.0;
    let mut pad_r: f64 = 1.0;
    let mut pad_t: f64 = 1.0;
    let mut pad_b: f64 = 1.0;
    for sh in shadows {
        let reach = sh.blur * zoom * 1.5 + 1.0;
        pad_l = pad_l.max(reach - sh.x * zoom);
        pad_r = pad_r.max(reach + sh.x * zoom);
        pad_t = pad_t.max(reach - sh.y * zoom);
        pad_b = pad_b.max(reach + sh.y * zoom);
    }
    let left = (minx - pad_l).floor() as i32;
    let top = (miny - pad_t).floor() as i32;
    let w = ((maxx + pad_r).ceil() as i32 - left).max(1) as usize;
    let h = ((maxy + pad_b).ceil() as i32 - top).max(1) as usize;
    if w * h > 16_000_000 {
        return None;
    }
    for e in &mut edges {
        e.x0 -= left as f64;
        e.x1 -= left as f64;
        e.y0 -= top as f64;
        e.y1 -= top as f64;
    }
    let ink: Vec<f32> = fill_coverage(&edges, w, h).into_iter().map(contrast).collect();

    // Premultiplied accumulation: last shadow at the bottom, ink on top.
    let mut acc = vec![[0f32; 4]; w * h];
    let over = |acc: &mut [[f32; 4]], alpha: &[f32], argb: u32| {
        let ca = ((argb >> 24) & 0xff) as f32 / 255.0;
        let (r, g, b) = (((argb >> 16) & 0xff) as f32, ((argb >> 8) & 0xff) as f32, (argb & 0xff) as f32);
        for (dst, &a) in acc.iter_mut().zip(alpha) {
            let a = (a * ca).min(1.0);
            if a <= 0.0 {
                continue;
            }
            let k = 1.0 - a;
            dst[0] = r * a + dst[0] * k;
            dst[1] = g * a + dst[1] * k;
            dst[2] = b * a + dst[2] * k;
            dst[3] = a + dst[3] * k;
        }
    };
    for sh in shadows.iter().rev() {
        let (dx, dy) = ((sh.x * zoom).round() as isize, (sh.y * zoom).round() as isize);
        let mut moved = vec![0f32; w * h];
        for y in 0..h as isize {
            let sy = y - dy;
            if sy < 0 || sy >= h as isize {
                continue;
            }
            for x in 0..w as isize {
                let sx = x - dx;
                if sx >= 0 && sx < w as isize {
                    moved[(y * w as isize + x) as usize] = ink[(sy * w as isize + sx) as usize];
                }
            }
        }
        let blurred = gaussian_blur(&moved, w, h, sh.blur * zoom / 2.0);
        over(&mut acc, &blurred, sh.color);
    }
    over(&mut acc, &ink, color);
    let mut data = vec![0u8; w * h * 4];
    for (px, a) in data.chunks_exact_mut(4).zip(&acc) {
        if a[3] > 0.002 {
            px[0] = (a[0] / a[3]).round().clamp(0.0, 255.0) as u8;
            px[1] = (a[1] / a[3]).round().clamp(0.0, 255.0) as u8;
            px[2] = (a[2] / a[3]).round().clamp(0.0, 255.0) as u8;
            px[3] = (a[3] * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Some(TextBitmap { bmp: RgbaBitmap { width: w, height: h, data }, left, top, advance })
}
