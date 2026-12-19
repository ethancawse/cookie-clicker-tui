//! Minigame panels (`.rowSpecial`): Garden, Stock Market, Pantheon and
//! Grimoire, drawn in CSS px after `minigameGarden.js`, `minigameMarket.js`,
//! `minigamePantheon.js`, `minigameGrimoire.js` and their inline `<style>`.
//!
//! Hit ids, actions, tooltips and z values are those of the cell renderers in
//! `ui::minigames`, so gameplay, tests and keyboard focus behave the same.

mod garden;
mod grimoire;
mod market;
mod pantheon;

use cookie_engine::state::now_ms;
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitRegion, ScreenBuffer};
use crate::tui::sprites::{resample_region, DecodedImage, SpriteAtlas};
use crate::tui::text::rasterize;
use crate::ui::css::{self, line_metrics, Css, PxRect, TextStyle};
use crate::ui::full::View;
use crate::ui::state::UiState;

/// `.rowSpecial` height in CSS px for building `bid` at width `w`.
pub fn panel_height(g: &GameState, state: &UiState, bid: usize, w: f64) -> f64 {
    let h = match bid {
        2 => garden::HEIGHT,
        5 => market::height(g, w),
        6 => pantheon::height(g, state, w),
        7 => grimoire::height(g, w),
        _ => 0.0,
    };
    // `.row .rowSpecial{min-height:24px}`
    h.max(24.0)
}

/// Draw building `bid`'s minigame into its `.rowSpecial` box `r`.
pub fn render(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    v: &View,
    bid: usize,
    r: PxRect,
) {
    let start = screen.hits.regions.len();
    let mut cx = Ctx {
        css: v.css,
        vis: r.intersect(&v.lay.center),
        focus: std::mem::take(&mut state.minigame_focus),
        focus_rect: None,
        hovered: false,
        now: now_ms(),
    };
    match bid {
        2 => garden::render(screen, state, g, sprites, &mut cx, r),
        5 => market::render(screen, state, g, sprites, &mut cx, r),
        6 => pantheon::render(screen, state, g, sprites, &mut cx, r),
        7 => grimoire::render(screen, state, g, sprites, &mut cx, r),
        _ => {}
    }
    if !cx.hovered {
        state.mg_hover.0.clear();
    }
    state.minigame_hits = start..screen.hits.regions.len();
    state.minigame_focus = std::mem::take(&mut cx.focus);
    if state.minigame_focus.is_empty() {
        return;
    }
    let found = screen.hits.regions[state.minigame_hits.clone()]
        .iter()
        .any(|hit| hit.id == state.minigame_focus && hit.on_click.is_some());
    match cx.focus_rect.filter(|_| found) {
        Some(fr) => focus_ring(screen, &cx.css, &fr),
        None => state.minigame_focus.clear(),
    }
}

/// Per-frame drawing context: unit conversion, the visible part of the panel
/// (hits outside it are dropped) and the keyboard-focused control.
pub(super) struct Ctx {
    pub css: Css,
    pub vis: PxRect,
    focus: String,
    focus_rect: Option<PxRect>,
    /// Whether a control reported hover this frame (see [`Ctx::hover_ms`]).
    hovered: bool,
    now: f64,
}

impl Ctx {
    /// Milliseconds since the mouse entered control `id` drawn at `r`, or
    /// `None` when it is not hovered. Drives one-shot `:hover` animations.
    pub fn hover_ms(&mut self, state: &mut UiState, id: &str, r: &PxRect) -> Option<f64> {
        if !self.css.hover(state, r) {
            return None;
        }
        self.hovered = true;
        if state.mg_hover.0 != id {
            state.mg_hover = (id.to_string(), self.now);
        }
        Some(self.now - state.mg_hover.1)
    }

    pub fn now(&self) -> f64 {
        self.now
    }

    /// A hit region over the visible part of `r`.
    pub fn region(&self, id: impl Into<String>, r: &PxRect, z: i32) -> HitRegion {
        self.css.hit(id, &r.intersect(&self.vis), z)
    }

    /// Register `hit` drawn over `r`, remembering `r` when it has keyboard focus.
    pub fn add(&mut self, screen: &mut ScreenBuffer, hit: HitRegion, r: &PxRect) {
        if hit.on_click.is_some() && hit.id == self.focus {
            self.focus_rect = Some(*r);
        }
        screen.add_hit(hit);
    }

    pub fn visible(&self, r: &PxRect) -> bool {
        !r.intersect(&self.vis).is_empty()
    }
}

/// The keyboard-focus ring of `render_minigame`, in px around the control.
fn focus_ring(screen: &mut ScreenBuffer, css: &Css, r: &PxRect) {
    let b = (2.0 * css.zoom).round().max(1.0) as usize;
    css::paint(screen, css, r, "mgFocusRing", &BlitOpts::default(), move |x, y, w, h| {
        if x < b || y < b || x + b >= w || y + b >= h {
            [255, 206, 92, 255]
        } else {
            [0; 4]
        }
    });
}

/* --------------------------------------------------------------------------
   Shared drawing
   -------------------------------------------------------------------------- */

/// `#gardenBG` / `#bankBG` / `#templeBG` / `#grimoireBG`:
/// `url(shadedBorders.png) 100% 100%, url(BG*.jpg)` over the whole box.
pub(super) fn backdrop(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, file: &str) {
    let opts = BlitOpts::default();
    css::tiled(screen, sprites, css, file, r, (0.0, 0.0), (true, true), &opts);
    css::image(screen, sprites, css, "shadedBorders.png", None, r, &opts);
}

/// `0xAARRGGBB` from an alpha in 0..1 and `0xRRGGBB`.
pub(super) fn argb(a: f64, rgb: u32) -> u32 {
    (((a * 255.0).round() as u32) << 24) | (rgb & 0xffffff)
}

/// Abramowitz-Stegun 7.1.26.
fn erf(x: f64) -> f64 {
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let y = 1.0
        - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592)
            * t
            * (-x * x).exp();
    s * y
}

/// Coverage of `[a, b]` at `p` blurred by a gaussian of `sigma` (CSS px); a
/// sharp edge is antialiased over one device pixel.
fn span(p: f64, a: f64, b: f64, sigma: f64, z: f64) -> f64 {
    if sigma <= 0.0 {
        return ((p - a) * z + 0.5).clamp(0.0, 1.0).min(((b - p) * z + 0.5).clamp(0.0, 1.0));
    }
    let k = std::f64::consts::SQRT_2 * sigma;
    (0.5 * (erf((p - a) / k) - erf((p - b) / k))).clamp(0.0, 1.0)
}

/// One CSS `box-shadow` entry. `color` is `0xAARRGGBB`.
#[derive(Clone, Copy, Debug)]
pub(super) struct BoxShadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: u32,
    pub inset: bool,
}

impl BoxShadow {
    pub const fn new(x: f64, y: f64, blur: f64, spread: f64, color: u32) -> Self {
        Self { x, y, blur, spread, color, inset: false }
    }
    pub const fn inset(x: f64, y: f64, blur: f64, spread: f64, color: u32) -> Self {
        Self { x, y, blur, spread, color, inset: true }
    }
}

/// `box-shadow` list of the element with border box `r` (inset shadows use
/// `r` as the padding box). The first shadow is on top, as in CSS.
pub(super) fn box_shadows(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, shadows: &[BoxShadow], alpha: f64) {
    for sh in shadows.iter().rev() {
        box_shadow(screen, css, r, sh, alpha);
    }
}

fn box_shadow(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, sh: &BoxShadow, alpha: f64) {
    let z = css.zoom;
    let sigma = sh.blur / 2.0;
    let a = (sh.color >> 24) as f64 * alpha;
    if a <= 0.0 {
        return;
    }
    let rgb = [(sh.color >> 16) as u8, (sh.color >> 8) as u8, sh.color as u8];
    let (bw, bh) = (r.w, r.h);
    let key = format!(
        "mgShadow:{},{},{},{},{:08x},{}:{alpha:.3}:{bw:.2}x{bh:.2}",
        sh.x, sh.y, sh.blur, sh.spread, sh.color, sh.inset as u8
    );
    if sh.inset {
        // Shadow outside the inner rect, painted inside the padding box.
        let (ix0, iy0) = (sh.x + sh.spread, sh.y + sh.spread);
        let (ix1, iy1) = (bw + sh.x - sh.spread, bh + sh.y - sh.spread);
        css::paint(screen, css, r, &key, &BlitOpts::default(), move |px, py, _, _| {
            let (cx, cy) = ((px as f64 + 0.5) / z, (py as f64 + 0.5) / z);
            let cov = span(cx, ix0, ix1, sigma, z) * span(cy, iy0, iy1, sigma, z);
            [rgb[0], rgb[1], rgb[2], (a * (1.0 - cov)).round() as u8]
        });
    } else {
        let ext = 3.0 * sigma + sh.spread.max(0.0) + 1.0;
        let left = (sh.x - ext).min(0.0);
        let top = (sh.y - ext).min(0.0);
        let area = PxRect::new(
            r.x + left,
            r.y + top,
            bw - left + (sh.x + ext).max(0.0),
            bh - top + (sh.y + ext).max(0.0),
        );
        let (ox, oy) = (-left, -top);
        let (sx0, sy0) = (ox + sh.x - sh.spread, oy + sh.y - sh.spread);
        let (sx1, sy1) = (ox + bw + sh.x + sh.spread, oy + bh + sh.y + sh.spread);
        css::paint(screen, css, &area, &key, &BlitOpts::default(), move |px, py, _, _| {
            let (cx, cy) = ((px as f64 + 0.5) / z, (py as f64 + 0.5) / z);
            let inside = span(cx, ox, ox + bw, 0.0, z) * span(cy, oy, oy + bh, 0.0, z);
            let cov = span(cx, sx0, sx1, sigma, z) * span(cy, sy0, sy1, sigma, z);
            [rgb[0], rgb[1], rgb[2], (a * cov * (1.0 - inside)).round() as u8]
        });
    }
}

/// Antialiased rounded rectangle fill (`background` + `border-radius`).
pub(super) fn round_rect(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, radius: f64, color: u32) {
    let z = css.zoom;
    let a = (color >> 24) as f64;
    let rgb = [(color >> 16) as u8, (color >> 8) as u8, color as u8];
    let key = format!("mgRound:{radius}:{color:08x}");
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0);
    let (w, h) = (r.w, r.h);
    css::paint(screen, css, r, &key, &BlitOpts::default(), move |px, py, _, _| {
        let (x, y) = ((px as f64 + 0.5) / z, (py as f64 + 0.5) / z);
        let dx = (rad - x).max(x - (w - rad)).max(0.0);
        let dy = (rad - y).max(y - (h - rad)).max(0.0);
        let cov = if dx > 0.0 && dy > 0.0 { ((rad - dx.hypot(dy)) * z + 0.5).clamp(0.0, 1.0) } else { 1.0 };
        [rgb[0], rgb[1], rgb[2], (a * cov).round() as u8]
    });
}

/// CSS `filter: drop-shadow(0px 3px 2px #000)` (`.shadowFilter`) around a
/// device-pixel bitmap. The source sits at `(k, 0)` of the result, `k` being
/// `ceil(3 * zoom)`.
pub(super) fn drop_shadow(src: &RgbaBitmap, z: f64) -> RgbaBitmap {
    let dy = (3.0 * z).round() as usize;
    let sigma = z;
    let k = (3.0 * z).ceil() as usize;
    let (w, h) = (src.width + 2 * k, src.height + dy + k);
    let mut a = vec![0f32; w * h];
    for y in 0..src.height {
        for x in 0..src.width {
            a[(y + dy) * w + x + k] = src.data[(y * src.width + x) * 4 + 3] as f32 / 255.0;
        }
    }
    let kernel: Vec<f32> = (0..=2 * k)
        .map(|i| {
            let d = i as f64 - k as f64;
            (-(d * d) / (2.0 * sigma * sigma)).exp() as f32
        })
        .collect();
    let sum: f32 = kernel.iter().sum();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in kernel.iter().enumerate() {
                let sx = x + i;
                if sx >= k && sx - k < w {
                    acc += row[sx - k] * kv;
                }
            }
            tmp[y * w + x] = acc / sum;
        }
    }
    let mut data = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in kernel.iter().enumerate() {
                let sy = y + i;
                if sy >= k && sy - k < h {
                    acc += tmp[(sy - k) * w + x] * kv;
                }
            }
            let sa = (acc / sum).clamp(0.0, 1.0);
            let (mut r, mut g, mut b, mut fa) = (0.0f32, 0.0f32, 0.0f32, sa);
            if y < src.height && x >= k && x < k + src.width {
                let i = (y * src.width + x - k) * 4;
                let ta = src.data[i + 3] as f32 / 255.0;
                if ta > 0.0 {
                    fa = ta + sa * (1.0 - ta);
                    r = src.data[i] as f32 * ta / fa;
                    g = src.data[i + 1] as f32 * ta / fa;
                    b = src.data[i + 2] as f32 * ta / fa;
                }
            }
            let o = (y * w + x) * 4;
            data[o] = r.round() as u8;
            data[o + 1] = g.round() as u8;
            data[o + 2] = b.round() as u8;
            data[o + 3] = (fa * 255.0).round() as u8;
        }
    }
    RgbaBitmap { width: w, height: h, data }
}

/// Blit a cached device bitmap built by `build` for `dst`, applying
/// [`drop_shadow`] when CSS filters are enabled.
pub(super) fn blit_shadowed(
    screen: &mut ScreenBuffer,
    css: &Css,
    key: &str,
    dst: &PxRect,
    opts: &BlitOpts,
    build: impl FnOnce(usize, usize) -> Option<RgbaBitmap>,
) {
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let z = css.zoom;
    let shadow = screen.css_filters;
    let k = if shadow { (3.0 * z).ceil() as i32 } else { 0 };
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let full = format!("mgDrop:{shadow}:{key}:{w}x{h}:{z}");
    let Some(bmp) = screen.cached_surface(&full, || {
        let base = build(w, h)?;
        Some(if shadow { drop_shadow(&base, z) } else { base })
    }) else {
        return;
    };
    screen.blit_device(&full, &bmp, x0 - k, y0, opts);
}

/// `src` of `file` scaled into `dst`, optionally with `.shadowFilter`.
#[allow(clippy::too_many_arguments)]
pub(super) fn sprite(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: [f64; 4],
    dst: &PxRect,
    shadow: bool,
    opts: &BlitOpts,
) {
    if !shadow || !screen.css_filters {
        css::image(screen, sprites, css, file, Some(src), dst, opts);
        return;
    }
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let key = format!("{file}:{},{},{},{}", src[0], src[1], src[2], src[3]);
    blit_shadowed(screen, css, &key, dst, opts, |w, h| {
        Some(resample_region(&img, src[0], src[1], src[2], src[3], w, h))
    });
}

/// A 48px `icons.png` cell (`.icon` / `.usesIcon`), optionally with `.shadowFilter`.
pub(super) fn icon(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, ic: [u16; 2], dst: &PxRect, shadow: bool, opts: &BlitOpts) {
    let src = [ic[0] as f64 * 48.0, ic[1] as f64 * 48.0, 48.0, 48.0];
    sprite(screen, sprites, css, "icons.png", src, dst, shadow, opts);
}

/// Resample a CSS-px bitmap to device px (a canvas at `devicePixelRatio`).
pub(super) fn to_device(src: RgbaBitmap, w: usize, h: usize) -> RgbaBitmap {
    if src.width == w && src.height == h {
        return src;
    }
    let img = DecodedImage { width: src.width, height: src.height, data: src.data };
    resample_region(&img, 0.0, 0.0, img.width as f64, img.height as f64, w, h)
}

/// `cubic-bezier(x1,y1,x2,y2)` timing at `t`.
pub(super) fn ease_at(t: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    let bez = |a: f64, b: f64, s: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

pub(super) const EASE: [f64; 4] = [0.25, 0.1, 0.25, 1.0];
pub(super) const EASE_OUT: [f64; 4] = [0.0, 0.0, 0.58, 1.0];

/// A transform keyframe: (offset, scale x, scale y, translate y in px after scaling).
type Key = (f64, f64, f64, f64);

/// `@keyframes bounce` (style.css), `transform-origin: 50% 100%`.
pub(super) const BOUNCE: &[Key] = &[
    (0.0, 1.0, 1.0, 0.0),
    (0.1, 0.9, 1.2, 0.0),
    (0.2, 1.5, 0.5, 0.0),
    (0.25, 0.75, 1.5, -15.0),
    (0.3, 0.8, 1.2, -24.0),
    (0.6, 1.0, 1.0, -25.0),
    (0.7, 2.0, 0.5, 0.0),
    (0.8, 0.8, 1.2, 0.0),
    (0.9, 1.0, 1.0, 0.0),
    (1.0, 1.0, 1.0, 0.0),
];
/// `@keyframes wobble`.
pub(super) const WOBBLE: &[Key] = &[
    (0.0, 0.5, 0.5, 0.0),
    (0.2, 1.3, 0.7, 0.0),
    (0.3, 0.7, 1.3, 0.0),
    (0.5, 1.2, 0.8, 0.0),
    (0.7, 0.9, 1.1, 0.0),
    (0.9, 1.1, 0.9, 0.0),
    (1.0, 1.0, 1.0, 0.0),
];
/// `@keyframes pucker`.
pub(super) const PUCKER: &[Key] = &[
    (0.0, 1.0, 1.0, 0.0),
    (0.1, 1.15, 0.85, 0.0),
    (0.2, 1.2, 0.8, 0.0),
    (0.5, 0.75, 1.25, 0.0),
    (0.7, 1.05, 0.95, 0.0),
    (0.9, 0.95, 1.05, 0.0),
    (1.0, 1.0, 1.0, 0.0),
];

/// A CSS transform animation `ms` after it started: `(sx, sy, ty)`, the
/// identity once a non-repeating animation has ended.
pub(super) fn animate(keys: &[Key], ms: f64, dur: f64, repeat: bool, timing: [f64; 4]) -> (f64, f64, f64) {
    if !repeat && ms >= dur {
        return (1.0, 1.0, 0.0);
    }
    let t = (ms.max(0.0) % dur) / dur;
    let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0).min(keys.len() - 2);
    let (a, b) = (keys[i], keys[i + 1]);
    let p = ease_at((t - a.0) / (b.0 - a.0), timing);
    (a.1 + (b.1 - a.1) * p, a.2 + (b.2 - a.2) * p, a.3 + (b.3 - a.3) * p)
}

/// `r` scaled by `(sx, sy)` about `(ox, oy)` (relative to `r`), then moved by `ty`.
pub(super) fn transformed(r: &PxRect, (sx, sy, ty): (f64, f64, f64), ox: f64, oy: f64) -> PxRect {
    PxRect::new(r.x + ox - ox * sx, r.y + oy - oy * sy + ty, r.w * sx, r.h * sy)
}

/// One line of text squashed vertically by `sy` about the center of its line
/// box `r` (`transform: scale(1, sy)`), horizontally centered in `r`.
pub(super) fn text_scaled_y(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, s: &str, st: &TextStyle, sy: f64) {
    if s.is_empty() {
        return;
    }
    let z = css.zoom;
    let w = css::text_width(st, s);
    let x = r.x + (r.w - w) / 2.0;
    let baseline = r.y + line_metrics(&st.font).baseline_in(r.h);
    let (dx, dy) = (x * z, baseline * z);
    let (fx, fy) = (((dx - dx.floor()) * 4.0).round() / 4.0, ((dy - dy.floor()) * 4.0).round() / 4.0);
    // Transform origin relative to the pen row `floor(dy)`.
    let cfrac = (r.y + r.h / 2.0) * z - dy.floor();
    let f = st.font;
    let mut key = format!("mgSquash:{s}\u{1}{:?}{}{}:{:08x}:{z}:{fx}:{fy}", f.family, f.size, f.bold as u8, st.color);
    for sh in st.shadows {
        key.push_str(&format!(":{},{},{},{:08x}", sh.x, sh.y, sh.blur, sh.color));
    }
    let Some(tb) = screen.cached_text(&key, || rasterize(&f, s, st.color, st.shadows, st.letter_spacing, z, fx, fy)) else {
        return;
    };
    let (bw, bh) = (tb.bmp.width, tb.bmp.height);
    if bw == 0 || bh == 0 {
        return;
    }
    let top = tb.top as f64;
    let new_top = (cfrac + (top - cfrac) * sy).floor();
    let nh = ((top + bh as f64 - cfrac) * sy + cfrac - new_top).ceil().max(1.0) as usize;
    let skey = format!("{key}:{sy}:{cfrac:.2}");
    let Some(bmp) = screen.cached_surface(&skey, || {
        let mut data = vec![0u8; bw * nh * 4];
        for y in 0..nh {
            let src_y = (new_top + y as f64 + 0.5 - cfrac) / sy + cfrac - top - 0.5;
            let y0 = src_y.floor();
            let t = (src_y - y0) as f32;
            for x in 0..bw {
                let mut px = [0f32; 4];
                for (yy, wgt) in [(y0 as isize, 1.0 - t), (y0 as isize + 1, t)] {
                    if yy < 0 || yy as usize >= bh || wgt <= 0.0 {
                        continue;
                    }
                    let i = (yy as usize * bw + x) * 4;
                    let a = tb.bmp.data[i + 3] as f32 / 255.0 * wgt;
                    px[0] += tb.bmp.data[i] as f32 * a;
                    px[1] += tb.bmp.data[i + 1] as f32 * a;
                    px[2] += tb.bmp.data[i + 2] as f32 * a;
                    px[3] += a;
                }
                if px[3] > 0.0 {
                    let o = (y * bw + x) * 4;
                    data[o] = (px[0] / px[3]).round() as u8;
                    data[o + 1] = (px[1] / px[3]).round() as u8;
                    data[o + 2] = (px[2] / px[3]).round() as u8;
                    data[o + 3] = (px[3] * 255.0).round().min(255.0) as u8;
                }
            }
        }
        Some(RgbaBitmap { width: bw, height: nh, data })
    }) else {
        return;
    };
    screen.blit_device(&skey, &bmp, dx.floor() as i32 + tb.left, dy.floor() as i32 + new_top as i32, &BlitOpts::default());
}

/// `.lumpRefill`: a sugar lump (`icons.png` [29,14]) at `scale(0.5)` whose
/// visual box is `r` (24x24); `:hover` scales it to 1 and `:active` to 0.4.
pub(super) fn lump_refill(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, cx: &Ctx, state: &UiState, r: &PxRect) {
    let hover = cx.css.hover(state, r);
    let scale = match (hover, state.mouse.down) {
        (true, true) => 0.4,
        (true, false) => 1.0,
        _ => 0.5,
    };
    let s = 48.0 * scale;
    let dst = PxRect::new(r.x + r.w / 2.0 - s / 2.0, r.y + r.h / 2.0 - s / 2.0, s, s);
    icon(screen, sprites, &cx.css, [29, 14], &dst, true, &BlitOpts::default());
}

/// `spellBG.png` card (`.grimoireSpell` / `.templeGod`) with its box shadow.
/// `col` is the 60px column, `row` the 74px state row (0 normal, 1 `:hover`,
/// 2 `:active`); `big` is the `:hover` shadow; `bg` false for
/// `background:none` (a spirit inside its slot).
#[allow(clippy::too_many_arguments)]
pub(super) fn card(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    r: &PxRect,
    col: usize,
    row: usize,
    big: bool,
    bg: bool,
    alpha: f64,
) {
    let sh = if big {
        BoxShadow::new(6.0, 6.0, 6.0, 2.0, 0xff000000)
    } else {
        BoxShadow::new(4.0, 4.0, 4.0, 0.0, 0xff000000)
    };
    box_shadow(screen, css, r, &sh, alpha);
    if bg {
        let src = [col as f64 * 60.0, row as f64 * 74.0, 60.0, 74.0];
        css::image(screen, sprites, css, "spellBG.png", Some(src), r, &BlitOpts { alpha_scale: alpha, ..Default::default() });
    }
}

/// Fixed-width inline-blocks per line inside `avail` (at least one).
pub(super) fn per_line(item_w: f64, avail: f64) -> usize {
    ((avail / item_w).floor() as usize).max(1)
}

/// Start x of a centered line of `line_w` in `[x, x + avail]` (left-aligned
/// when it overflows, like Chrome).
pub(super) fn center_start(x: f64, avail: f64, line_w: f64) -> f64 {
    x + ((avail - line_w) / 2.0).max(0.0)
}
