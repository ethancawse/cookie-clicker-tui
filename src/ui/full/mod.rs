//! Full mode: the game drawn in CSS pixels after `index.html` and `style.css`.
//!
//! Every area renders from a [`View`]: the frame's unit conversion plus the
//! three-column `FullLayout`. Classic and Minimal modes keep the cell renderers
//! in the sibling modules.

pub mod ascension;
pub mod left;
pub mod menus;
pub mod middle;
pub mod minigames;
pub mod overlays;
pub mod store;

use cookie_engine::data::ALL_BGS;
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{DecodedImage, SpriteAtlas};
use crate::ui::css::{self, Css, FullLayout, PxRect};
use crate::ui::state::{Layout, UiState};

/// Unit conversion and column layout for one Full-mode frame.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub css: Css,
    pub lay: FullLayout,
}

impl View {
    /// `Some` exactly when the screen renders Full mode.
    pub fn of(screen: &ScreenBuffer) -> Option<View> {
        let css = Css::of(screen)?;
        Some(View { css, lay: FullLayout::new(&css) })
    }

    /// The columns in cells, for code that positions by cell.
    pub fn cell_layout(&self) -> Layout {
        let c = &self.css;
        let l = &self.lay;
        let left = c.cells(&l.left);
        let mid = c.cells(&l.mid);
        let right = c.cells(&l.right);
        Layout {
            left,
            left_beam_x: c.cells(&l.left_beam).x,
            mid,
            right_beam_x: c.cells(&l.right_beam).x,
            right,
        }
    }
}

/// `Game.bg`, `Game.bgFade` and `Game.bgR` (`main.js` `Game.DrawBackground`):
/// the default background crossfading into the grandmapocalypse ones as
/// `elderWrathD` creeps toward the wrath level, or the chosen background.
pub(crate) fn background_pics(g: &GameState) -> (&'static str, &'static str, f64) {
    if g.bg_type != 0 && g.ascension_mode != 1 {
        if let Some(bg) = ALL_BGS.get(g.bg_type) {
            return (bg.pic, bg.pic, 0.0);
        }
    }
    let default = if g.season == "fools" { "bgMoney" } else { "bgBlue" };
    let d = g.elder_wrath_d;
    if d < 1.0 || g.prefs.not_scary {
        (default, default, 0.0)
    } else if d < 2.0 {
        (default, "grandmas1", d - 1.0)
    } else if d < 3.0 {
        ("grandmas1", "grandmas2", d - 2.0)
    } else {
        ("grandmas2", "grandmas3", d - 3.0)
    }
}

fn sample_nearest(img: &DecodedImage, x: f64, y: f64) -> [f64; 4] {
    let sx = (x.max(0.0) as usize).min(img.width - 1);
    let sy = (y.max(0.0) as usize).min(img.height - 1);
    let i = (sy * img.width + sx) * 4;
    [img.data[i] as f64, img.data[i + 1] as f64, img.data[i + 2] as f64, img.data[i + 3] as f64]
}

/// Bilinear sample at image coordinates (pixel centers at +0.5), clamped.
fn sample_linear(img: &DecodedImage, x: f64, y: f64) -> [f64; 4] {
    let fx = (x - 0.5).clamp(0.0, (img.width - 1) as f64);
    let fy = (y - 0.5).clamp(0.0, (img.height - 1) as f64);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(img.width - 1), (y0 + 1).min(img.height - 1));
    let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
    let px = |x: usize, y: usize, c: usize| img.data[(y * img.width + x) * 4 + c] as f64;
    let mut out = [0.0; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let top = px(x0, y0, c) * (1.0 - tx) + px(x1, y0, c) * tx;
        let bot = px(x0, y1, c) * (1.0 - tx) + px(x1, y1, c) * tx;
        *o = top * (1.0 - ty) + bot * ty;
    }
    out
}

/// `#backgroundCanvas` over the viewport box `r`: the window background
/// tiled at 512px from the window origin (smoothing the 256px grandma
/// images), cross-faded, under `shadedBordersSoft.png` stretched over the
/// window. `dim` is the brightness left by a translucent black section above
/// it (`#sectionRight`'s `rgba(0,0,0,0.5)` is 0.5); `alpha` emulates the group
/// `opacity` of a box the caller lays it over.
pub(crate) fn window_background(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    g: &GameState,
    r: &PxRect,
    dim: f64,
    alpha: f64,
) {
    if r.is_empty() {
        return;
    }
    let (pic, fade_pic, fade) = background_pics(g);
    // Quantized so a running fade reuses a bounded set of surfaces.
    let fade = (fade.clamp(0.0, 1.0) * 32.0).round() / 32.0;
    let bg = sprites.load_image(&format!("{pic}.jpg"));
    let fade_img = if fade > 0.0 { sprites.load_image(&format!("{fade_pic}.jpg")) } else { None };
    let opts = BlitOpts { alpha_scale: alpha, keep_text: false, ..Default::default() };
    let (Some(bg), Some(shade)) = (bg, sprites.load_image("shadedBordersSoft.png")) else {
        css::fill(screen, css, r, 0xff000000);
        return;
    };
    let (x0, y0, _, _) = css.dev_rect(r);
    let (z, vw, vh) = (css.zoom, css.vw, css.vh);
    let key = format!("window-bg:{pic}:{fade_pic}:{fade}:{dim}:{x0},{y0}:{vw:.1}x{vh:.1}:{z}");
    css::paint(screen, css, r, &key, &opts, |x, y, _, _| {
        let vx = (x0 as f64 + x as f64 + 0.5) / z;
        let vy = (y0 as f64 + y as f64 + 0.5) / z;
        // `fillPattern` draws each 512px tile with `drawImage`, smoothing
        // smaller images and clamping at tile edges.
        let tile = |img: &DecodedImage| {
            let (sx, sy) = (vx.rem_euclid(512.0) * img.width as f64 / 512.0, vy.rem_euclid(512.0) * img.height as f64 / 512.0);
            if img.width == 512 && img.height == 512 { sample_nearest(img, sx, sy) } else { sample_linear(img, sx, sy) }
        };
        let mut b = tile(&bg);
        if let Some(f) = &fade_img {
            let o = tile(f);
            for c in 0..3 {
                b[c] = b[c] * (1.0 - fade) + o[c] * fade;
            }
        }
        let s = sample_linear(&shade, vx * shade.width as f64 / vw, vy * shade.height as f64 / vh);
        let a = s[3] / 255.0;
        let mix = |c: usize| ((b[c] * (1.0 - a) + s[c] * a) * dim).round() as u8;
        [mix(0), mix(1), mix(2), 255]
    });
}

/// The game screen below the overlays: the three sections and both beams,
/// or the ascension screen.
pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if g.on_ascend || g.ascend_timer > 0 {
        ascension::render(screen, state, g, sprites, v);
        return;
    }
    // In a narrow window `#sectionRight` paints over the sections to its
    // left; nothing under it can be hovered or clicked.
    let covered = v.css.cells(&v.lay.right).x;
    screen.push_clip(0, 0, covered, screen.height as i32);
    left::render(screen, state, g, sprites, v);
    middle::render(screen, state, g, sprites, v);
    screen.pop_clip();
    store::render(screen, state, g, sprites, v);
    // `.separatorLeft`/`.separatorRight` have `z-index:100`.
    css::vertical_beam(screen, sprites, &v.css, &v.lay.left_beam);
    css::vertical_beam(screen, sprites, &v.css, &v.lay.right_beam);
    // `.reincarnating`: both separators and the middle and right sections stay
    // at `opacity: 0` on `#game`'s black until the intro ends.
    if g.reincarnate_timer > 0 {
        let l = &v.lay;
        css::fill(screen, &v.css, &css::PxRect::new(l.left_beam.x, 0.0, l.vw - l.left_beam.x, l.vh), 0xff000000);
    }
}
