//! CSS-pixel drawing for Full mode.
//!
//! Full mode renders the game like a browser whose viewport is the terminal's
//! pixel area. Positions and sizes are in CSS px, as in the game's `style.css`
//! and DOM; [`Css`] converts them to device pixels (`zoom` device px per CSS px)
//! and to terminal cells for hit regions.
//!
//! Hit regions and hover use the same rounding: a cell belongs to a box when
//! the cell's center lies inside it, so adjacent boxes tile without overlap.

use std::fmt::Write as _;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitRegion, ScreenBuffer};
use crate::tui::sprites::{resample_region, SpriteAtlas};
pub use crate::tui::text::{line_metrics, measure, wrap, Family, Font, Shadow, SHADOW_OUTLINE, SHADOW_SOFT};
use crate::tui::text::rasterize;
use crate::ui::state::{PanelRect, UiState};

/// A rectangle in CSS px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PxRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl PxRect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Shrink by CSS padding (top, right, bottom, left).
    pub fn inset(&self, t: f64, r: f64, b: f64, l: f64) -> Self {
        Self::new(self.x + l, self.y + t, (self.w - l - r).max(0.0), (self.h - t - b).max(0.0))
    }
    pub fn offset(&self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn intersect(&self, o: &PxRect) -> Self {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        Self::new(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

/// Unit conversion for the current frame. Exists only in Full mode with a
/// pixel layer.
#[derive(Clone, Copy, Debug)]
pub struct Css {
    /// Device px per CSS px (a terminal "devicePixelRatio").
    pub zoom: f64,
    /// Cell size in device px.
    pub cw: f64,
    pub ch: f64,
    /// Viewport in CSS px.
    pub vw: f64,
    pub vh: f64,
}

impl Css {
    pub fn of(screen: &ScreenBuffer) -> Option<Css> {
        if screen.minimal {
            return None;
        }
        let p = screen.pixels.as_ref()?;
        let (cw, ch) = (p.cw as f64, p.ch as f64);
        let zoom = zoom_for_cell(ch);
        Some(Css {
            zoom,
            cw,
            ch,
            vw: screen.width as f64 * cw / zoom,
            vh: screen.height as f64 * ch / zoom,
        })
    }

    /// The viewport in CSS px for `cols`×`rows` cells of `cw`×`ch` device px.
    pub fn viewport(cols: usize, rows: usize, cw: usize, ch: usize) -> (f64, f64) {
        let zoom = zoom_for_cell(ch as f64);
        (cols as f64 * cw as f64 / zoom, rows as f64 * ch as f64 / zoom)
    }

    /// CSS px → cell coordinates (fractional), for existing cell-space APIs.
    pub fn cx(&self, x: f64) -> f64 {
        x * self.zoom / self.cw
    }
    pub fn cy(&self, y: f64) -> f64 {
        y * self.zoom / self.ch
    }
    /// CSS px → device px.
    pub fn dev(&self, v: f64) -> f64 {
        v * self.zoom
    }
    /// Device-pixel box with edges snapped like Chrome's painting.
    pub fn dev_rect(&self, r: &PxRect) -> (i32, i32, i32, i32) {
        let x0 = (r.x * self.zoom).round() as i32;
        let y0 = (r.y * self.zoom).round() as i32;
        let x1 = (r.right() * self.zoom).round() as i32;
        let y1 = (r.bottom() * self.zoom).round() as i32;
        (x0, y0, x1, y1)
    }
    /// Cells whose centers lie inside `r`.
    pub fn cells(&self, r: &PxRect) -> PanelRect {
        let cell_w = self.cw / self.zoom;
        let cell_h = self.ch / self.zoom;
        let x0 = (r.x / cell_w).round() as i32;
        let y0 = (r.y / cell_h).round() as i32;
        let x1 = (r.right() / cell_w).round() as i32;
        let y1 = (r.bottom() / cell_h).round() as i32;
        PanelRect { x: x0, y: y0, w: (x1 - x0).max(0), h: (y1 - y0).max(0) }
    }
    /// The CSS box covered by a cell rectangle.
    pub fn px(&self, r: &PanelRect) -> PxRect {
        let cell_w = self.cw / self.zoom;
        let cell_h = self.ch / self.zoom;
        PxRect::new(r.x as f64 * cell_w, r.y as f64 * cell_h, r.w as f64 * cell_w, r.h as f64 * cell_h)
    }
    /// Center of the mouse cell in CSS px.
    pub fn mouse(&self, state: &UiState) -> Option<(f64, f64)> {
        let m = state.mouse;
        if m.x < 0 || m.y < 0 {
            return None;
        }
        Some(((m.x as f64 + 0.5) * self.cw / self.zoom, (m.y as f64 + 0.5) * self.ch / self.zoom))
    }
    /// `:hover`, consistent with [`Css::hit`].
    pub fn hover(&self, state: &UiState, r: &PxRect) -> bool {
        self.mouse(state).is_some_and(|(x, y)| r.contains(x, y))
    }
    /// A hit region covering `r`, rounded to cells.
    pub fn hit(&self, id: impl Into<String>, r: &PxRect, z: i32) -> HitRegion {
        let c = self.cells(r);
        let mut hit = HitRegion::new(id, c.x, c.y, c.w, c.h, z);
        hit.px = Some([r.x, r.y, r.w, r.h]);
        hit
    }
    /// A round hit region inscribed in `r`.
    pub fn hit_ellipse(&self, id: impl Into<String>, r: &PxRect, z: i32) -> HitRegion {
        let cell_w = self.cw / self.zoom;
        let cell_h = self.ch / self.zoom;
        let mut hit = HitRegion::ellipse(
            id,
            (r.x + r.w / 2.0) / cell_w,
            (r.y + r.h / 2.0) / cell_h,
            r.w / 2.0 / cell_w,
            r.h / 2.0 / cell_h,
            z,
        );
        hit.px = Some([r.x, r.y, r.w, r.h]);
        hit
    }
}

/// Device px per CSS px for a cell `ch` device px tall. A 20px-tall cell is a
/// 100% scale terminal; larger cells mean a high-DPI display, like Electron's
/// devicePixelRatio. Below 100% the UI keeps 1:1 pixels, as a browser would.
fn zoom_for_cell(ch: f64) -> f64 {
    ((ch / 20.0 * 4.0).round() / 4.0).max(1.0)
}

/// The Steam build's minimum window (`minWidth`/`minHeight` in `start.js`).
pub const MIN_VIEWPORT: (f64, f64) = (300.0, 200.0);

/// The game's three columns, from `style.css` (`#sectionLeft`, `.separatorLeft`,
/// `#sectionMiddle`, `.separatorRight`, `#sectionRight`), in CSS px.
#[derive(Clone, Copy, Debug)]
pub struct FullLayout {
    pub vw: f64,
    pub vh: f64,
    /// `#sectionLeft`: 30% wide, min 100px.
    pub left: PxRect,
    /// `.separatorLeft`: 16px at `left:30%`.
    pub left_beam: PxRect,
    /// `#sectionMiddle` content box: `left:30%` plus 16px padding, up to
    /// `right:318px` plus `margin-right:15px`, at least `min-width:100px`.
    pub mid: PxRect,
    /// `#centerArea`: `top:112px` inside the middle section, scrollable with a
    /// 17px scrollbar.
    pub center: PxRect,
    /// `.separatorRight`: 16px at `right:317px`.
    pub right_beam: PxRect,
    /// `#sectionRight`: 300px store plus its 17px scrollbar at `right:0`; in a
    /// narrow window it covers the sections to its left, as in the game.
    pub right: PxRect,
}

pub const SCROLLBAR_W: f64 = 17.0;
pub const STORE_W: f64 = 300.0;

impl FullLayout {
    pub fn new(css: &Css) -> Self {
        let (vw, vh) = (css.vw, css.vh);
        let split = vw * 0.3;
        let mid_x = split + 16.0;
        let mid_w = (vw - 333.0 - mid_x).max(100.0);
        FullLayout {
            vw,
            vh,
            left: PxRect::new(0.0, 0.0, split.max(100.0), vh),
            left_beam: PxRect::new(split, 0.0, 16.0, vh),
            mid: PxRect::new(mid_x, 0.0, mid_w, vh),
            center: PxRect::new(mid_x, 112.0, mid_w, (vh - 112.0).max(0.0)),
            right_beam: PxRect::new(vw - 333.0, 0.0, 16.0, vh),
            right: PxRect::new(vw - 317.0, 0.0, 317.0, vh),
        }
    }
}

/* --------------------------------------------------------------------------
   Clipping
   -------------------------------------------------------------------------- */

/// Clip pixel drawing to `r` until [`unclip`]. Nested clips intersect.
pub fn clip(screen: &mut ScreenBuffer, css: &Css, r: &PxRect) {
    let (x0, y0, x1, y1) = css.dev_rect(r);
    screen.push_clip_px(x0, y0, x1, y1);
}

pub fn unclip(screen: &mut ScreenBuffer) {
    screen.pop_clip_px();
}

/* --------------------------------------------------------------------------
   Boxes and images
   -------------------------------------------------------------------------- */

/// Device-pixel painter: `f(x, y, w, h)` returns straight-alpha RGBA for each
/// device pixel of `r`. `key` must identify what `f` draws; size and zoom are
/// added automatically.
pub fn paint<F>(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, key: &str, opts: &BlitOpts, f: F)
where
    F: Fn(usize, usize, usize, usize) -> [u8; 4],
{
    let (x0, y0, x1, y1) = css.dev_rect(r);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 {
        return;
    }
    let full_key = format!("css-paint:{key}:{w}x{h}");
    let Some(bmp) = screen.cached_surface(&full_key, || {
        let mut data = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                data[i..i + 4].copy_from_slice(&f(x, y, w, h));
            }
        }
        Some(RgbaBitmap { width: w, height: h, data })
    }) else {
        return;
    };
    screen.blit_device(&full_key, &bmp, x0, y0, opts);
}

/// Solid `background-color` (`0xAARRGGBB`).
pub fn fill(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, argb: u32) {
    let px = [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8];
    paint(screen, css, r, &format!("fill{argb:08x}"), &BlitOpts::default(), |_, _, _, _| px);
}

/// Draw `src` (`[sx, sy, sw, sh]` in image px, or the whole image) of `file`
/// scaled into `dst`, like `background-size` or an `<img>` of that size.
pub fn image(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: Option<[f64; 4]>,
    dst: &PxRect,
    opts: &BlitOpts,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let [sx, sy, sw, sh] = src.unwrap_or([0.0, 0.0, img.width as f64, img.height as f64]);
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 || sw <= 0.0 || sh <= 0.0 {
        return;
    }
    let key = format!("css-img:{file}:{sx},{sy},{sw},{sh}:{w}x{h}");
    let Some(bmp) = screen.cached_surface(&key, || Some(resample_region(&img, sx, sy, sw, sh, w, h))) else {
        return;
    };
    screen.blit_device(&key, &bmp, x0, y0, opts);
}

/// One 48px cell of `icons.png` (or another 48px sprite sheet) into `dst`.
pub fn icon(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, sheet: &str, icon: [u16; 2], dst: &PxRect, opts: &BlitOpts) {
    let (sx, sy) = (icon[0] as f64 * 48.0, icon[1] as f64 * 48.0);
    image(screen, sprites, css, sheet, Some([sx, sy, 48.0, 48.0]), dst, opts);
}

/// `background: url(file) repeat` over `dst`. `pos` is `background-position`
/// relative to `dst`'s top-left, in CSS px. `repeat_x`/`repeat_y` false draw a
/// single tile on that axis (`repeat-y` / `repeat-x`).
#[allow(clippy::too_many_arguments)]
pub fn tiled(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    dst: &PxRect,
    pos: (f64, f64),
    repeat: (bool, bool),
    opts: &BlitOpts,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 || img.width == 0 || img.height == 0 {
        return;
    }
    // Tile period in device px.
    let tw = img.width as f64 * css.zoom;
    let th = img.height as f64 * css.zoom;
    let ox = (pos.0 * css.zoom).rem_euclid(if repeat.0 { tw } else { f64::MAX });
    let oy = (pos.1 * css.zoom).rem_euclid(if repeat.1 { th } else { f64::MAX });
    let key = format!("css-tile:{file}:{ox:.1},{oy:.1}:{}{}:{w}x{h}:{}", repeat.0 as u8, repeat.1 as u8, css.zoom);
    let Some(bmp) = screen.cached_surface(&key, || {
        let mut data = vec![0u8; w * h * 4];
        let z = css.zoom;
        for y in 0..h {
            let fy = y as f64 + 0.5 - oy;
            let ty = if repeat.1 { fy.rem_euclid(th) } else { fy };
            if ty < 0.0 || ty >= th {
                continue;
            }
            let sy = ((ty / z) as usize).min(img.height - 1);
            for x in 0..w {
                let fx = x as f64 + 0.5 - ox;
                let tx = if repeat.0 { fx.rem_euclid(tw) } else { fx };
                if tx < 0.0 || tx >= tw {
                    continue;
                }
                let sx = ((tx / z) as usize).min(img.width - 1);
                let si = (sy * img.width + sx) * 4;
                let di = (y * w + x) * 4;
                data[di..di + 4].copy_from_slice(&img.data[si..si + 4]);
            }
        }
        Some(RgbaBitmap { width: w, height: h, data })
    }) else {
        return;
    };
    screen.blit_device(&key, &bmp, x0, y0, opts);
}

/* --------------------------------------------------------------------------
   Text
   -------------------------------------------------------------------------- */

#[derive(Clone, Copy, Debug)]
pub struct TextStyle<'a> {
    pub font: Font,
    /// `color`, `0xAARRGGBB`.
    pub color: u32,
    pub shadows: &'a [Shadow],
    /// `letter-spacing` in CSS px.
    pub letter_spacing: f64,
    /// Element `opacity`.
    pub opacity: f64,
}

impl<'a> TextStyle<'a> {
    pub const fn new(font: Font, color: u32) -> Self {
        Self { font, color, shadows: &[], letter_spacing: 0.0, opacity: 1.0 }
    }
    pub const fn shadows(mut self, shadows: &'a [Shadow]) -> Self {
        self.shadows = shadows;
        self
    }
    pub const fn opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity;
        self
    }
    pub const fn spacing(mut self, letter_spacing: f64) -> Self {
        self.letter_spacing = letter_spacing;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Width of `text` in CSS px.
pub fn text_width(style: &TextStyle, text: &str) -> f64 {
    measure(&style.font, text, style.letter_spacing)
}

/// Draw one line with its pen at `x` and baseline at `baseline` (CSS px).
/// Returns the advance width.
pub fn text(screen: &mut ScreenBuffer, css: &Css, x: f64, baseline: f64, s: &str, style: &TextStyle) -> f64 {
    if s.is_empty() || style.opacity <= 0.0 {
        return text_width(style, s);
    }
    let dx = x * css.zoom;
    // Keep fine horizontal strokes on a consistent pixel row. Fractional
    // horizontal advances still preserve kerning and the measured line width.
    let dy = baseline * css.zoom;
    let dy = if style.font.size * css.zoom <= 15.0 { dy.round() } else { dy };
    // Quarter-pixel pen phases keep the cache small without visible jitter.
    let fx = (dx - dx.floor()) * 4.0;
    let fy = (dy - dy.floor()) * 4.0;
    let (fx, fy) = (fx.round() / 4.0, fy.round() / 4.0);
    let f = &style.font;
    let mut key = format!(
        "css-text:{s}\u{1}{:?}{}{}{}{}:{:08x}:{}:{}:{fx}:{fy}",
        f.family, f.size, f.bold as u8, f.italic as u8, f.small_caps as u8, style.color, style.letter_spacing, css.zoom
    );
    for sh in style.shadows {
        let _ = write!(key, ":{},{},{},{:08x}", sh.x, sh.y, sh.blur, sh.color);
    }
    let Some(tb) = screen.cached_text(&key, || rasterize(f, s, style.color, style.shadows, style.letter_spacing, css.zoom, fx, fy))
    else {
        return text_width(style, s);
    };
    if tb.bmp.width > 0 && tb.bmp.height > 0 {
        let opts = BlitOpts { alpha_scale: style.opacity, ..Default::default() };
        screen.blit_device(&key, &tb.bmp, dx.floor() as i32 + tb.left, dy.floor() as i32 + tb.top, &opts);
    }
    tb.advance
}

/// Draw one line inside `r`: horizontally aligned, vertically centered as a
/// CSS line box of height `r.h` (`line-height: r.h`).
pub fn text_in(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, align: Align, s: &str, style: &TextStyle) -> f64 {
    let w = text_width(style, s);
    let x = match align {
        Align::Left => r.x,
        Align::Center => r.x + (r.w - w) / 2.0,
        Align::Right => r.right() - w,
    };
    let baseline = r.y + line_metrics(&style.font).baseline_in(r.h);
    text(screen, css, x, baseline, s, style);
    w
}

/// Wrapped paragraph starting at the top-left of a line box. `line_height`
/// `None` is `normal`. Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn paragraph(
    screen: &mut ScreenBuffer,
    css: &Css,
    x: f64,
    y: f64,
    w: f64,
    line_height: Option<f64>,
    align: Align,
    s: &str,
    style: &TextStyle,
) -> f64 {
    let lh = line_height.unwrap_or_else(|| line_metrics(&style.font).normal());
    let lines = wrap(&style.font, s, w);
    for (i, line) in lines.iter().enumerate() {
        text_in(screen, css, &PxRect::new(x, y + i as f64 * lh, w, lh), align, line, style);
    }
    lines.len() as f64 * lh
}

/// One styled piece of inline content.
#[derive(Clone, Debug)]
pub struct Run<'a> {
    pub text: String,
    pub style: TextStyle<'a>,
}

impl<'a> Run<'a> {
    pub fn new(text: impl Into<String>, style: TextStyle<'a>) -> Self {
        Self { text: text.into(), style }
    }
}

/// Inline layout of styled runs with word wrapping, like a `<div>` of `<b>` and
/// `<span>`s. Each line is `line_height` tall (or the tallest run's `normal`).
/// Baselines align across runs. Returns the height used; draws only when
/// `screen` is `Some`, so the same call measures.
#[allow(clippy::too_many_arguments)]
pub fn flow(
    mut screen: Option<&mut ScreenBuffer>,
    css: &Css,
    x: f64,
    y: f64,
    w: f64,
    line_height: Option<f64>,
    align: Align,
    runs: &[Run],
) -> f64 {
    // Split runs into words, keeping trailing spaces with their word.
    struct Piece<'r> {
        text: String,
        style: TextStyle<'r>,
        width: f64,
        space_after: f64,
        newline: bool,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for run in runs {
        let space = text_width(&run.style, " ");
        for (li, line) in run.text.split('\n').enumerate() {
            if li > 0 {
                pieces.push(Piece { text: String::new(), style: run.style, width: 0.0, space_after: 0.0, newline: true });
            }
            let mut words = line.split(' ').peekable();
            let starts_with_space = line.starts_with(' ');
            if starts_with_space {
                if let Some(prev) = pieces.last_mut() {
                    if !prev.newline && prev.space_after == 0.0 {
                        prev.space_after = space;
                    }
                }
            }
            while let Some(word) = words.next() {
                if word.is_empty() {
                    continue;
                }
                let trailing = words.peek().is_some();
                pieces.push(Piece {
                    text: word.to_string(),
                    style: run.style,
                    width: text_width(&run.style, word),
                    space_after: if trailing { space } else { 0.0 },
                    newline: false,
                });
            }
        }
    }
    // Break into lines.
    let mut lines: Vec<(usize, usize, f64)> = Vec::new();
    let mut start = 0;
    let mut cur_w = 0.0;
    let mut pending_space = 0.0;
    for i in 0..pieces.len() {
        if pieces[i].newline {
            lines.push((start, i, cur_w));
            start = i + 1;
            cur_w = 0.0;
            pending_space = 0.0;
            continue;
        }
        let add = pending_space + pieces[i].width;
        if i > start && cur_w + add > w {
            lines.push((start, i, cur_w));
            start = i;
            cur_w = pieces[i].width;
        } else {
            cur_w += add;
        }
        pending_space = pieces[i].space_after;
    }
    lines.push((start, pieces.len(), cur_w));

    let mut cy = y;
    for &(a, b, lw) in &lines {
        let slice = &pieces[a..b];
        let (mut asc, mut desc, mut normal): (f64, f64, f64) = (0.0, 0.0, 0.0);
        for p in slice.iter().filter(|p| !p.newline) {
            let m = line_metrics(&p.style.font);
            asc = asc.max(m.ascent);
            desc = desc.max(m.descent);
            normal = normal.max(m.normal());
        }
        if slice.iter().all(|p| p.newline) || slice.is_empty() {
            let m = runs.first().map(|r| line_metrics(&r.style.font));
            normal = m.map(|m| m.normal()).unwrap_or(0.0);
            asc = m.map(|m| m.ascent).unwrap_or(0.0);
            desc = m.map(|m| m.descent).unwrap_or(0.0);
        }
        let lh = line_height.unwrap_or(normal);
        let baseline = cy + ((lh - (asc + desc)) / 2.0).floor() + asc;
        if let Some(screen) = screen.as_deref_mut() {
            let mut px = match align {
                Align::Left => x,
                Align::Center => x + (w - lw) / 2.0,
                Align::Right => x + w - lw,
            };
            for (k, p) in slice.iter().enumerate() {
                if p.newline {
                    continue;
                }
                text(screen, css, px, baseline, &p.text, &p.style);
                px += p.width;
                if k + 1 < slice.len() {
                    px += p.space_after;
                }
            }
        }
        cy += lh;
    }
    cy - y
}

/* --------------------------------------------------------------------------
   Shared chrome
   -------------------------------------------------------------------------- */

/// `.separatorLeft` / `.separatorRight`: `panelVertical.png` repeat-y with the
/// top and bottom gradient caps.
pub fn vertical_beam(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    tiled(screen, sprites, css, "panelVertical.png", r, (0.0, 0.0), (false, true), &opts);
    tiled(screen, sprites, css, "panelGradientTop.png", r, (0.0, 0.0), (false, false), &opts);
    if let Some(img) = sprites.load_image("panelGradientBottom.png") {
        let h = img.height as f64;
        tiled(screen, sprites, css, "panelGradientBottom.png", r, (0.0, r.h - h), (false, false), &opts);
    }
}

/// `.separatorBottom`: `panelHorizontal.png` repeat-x with left/right caps.
pub fn horizontal_beam(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    tiled(screen, sprites, css, "panelHorizontal.png", r, (0.0, 0.0), (true, false), &opts);
    tiled(screen, sprites, css, "panelGradientLeft.png", r, (0.0, 0.0), (false, false), &opts);
    if let Some(img) = sprites.load_image("panelGradientRight.png") {
        let w = img.width as f64;
        tiled(screen, sprites, css, "panelGradientRight.png", r, (r.w - w, 0.0), (false, false), &opts);
    }
}

/// A classic Chrome 87 scrollbar as styled by the game
/// (`::-webkit-scrollbar` 17px, `#111` track, `#bbb` thumb with a 2px `#111`
/// border and a 1px `#eee` inset).
pub fn scrollbar(screen: &mut ScreenBuffer, css: &Css, track: &PxRect, content_h: f64, scroll: f64) {
    fill(screen, css, track, 0xff111111);
    if content_h <= track.h || track.h <= 0.0 {
        return;
    }
    let thumb_h = (track.h * track.h / content_h).max(17.0).min(track.h);
    let max_scroll = (content_h - track.h).max(1.0);
    let thumb_y = track.y + (track.h - thumb_h) * (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb = PxRect::new(track.x, thumb_y, track.w, thumb_h);
    let z = css.zoom;
    paint(screen, css, &thumb, "scrollthumb", &BlitOpts::default(), move |x, y, w, h| {
        let b = (2.0 * z).round() as usize;
        let i = (1.0 * z).round().max(1.0) as usize;
        if x < b || y < b || x + b >= w || y + b >= h {
            [0x11, 0x11, 0x11, 255]
        } else if x < b + i || y < b + i || x + b + i >= w || y + b + i >= h {
            [0xee, 0xee, 0xee, 255]
        } else {
            [0xbb, 0xbb, 0xbb, 255]
        }
    });
}
