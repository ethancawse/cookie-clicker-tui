//! `#ascendUpgrades` as `Game.BuildAscendTree` builds it: pulsing
//! `.parentLink`s under heavenly `.crate`s, each at its upgrade's
//! `posX/posY` inside `#ascendZoomable` (centered, `scale(zoom)`) and
//! `#ascendContent` (`translate(floor(AscendOffX), floor(AscendOffY))`).

use std::hash::{DefaultHasher, Hash, Hasher};

use cookie_engine::data::{Pool, UPGRADES};
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::ascension::{assigned_upgrade, HeavenlyTree};
use crate::ui::css::{self, Css, PxRect};
use crate::ui::state::UiState;

/// How an upgrade appears on the map.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Hidden,
    /// `Game.crate(me, 'ascend', ...)`: `canBePurchased` (or Neuromancy).
    Crate,
    /// `.crate.upgrade.heavenly.ghosted`: a parent can be purchased.
    Ghost,
}

/// Screen position of world point `(0, 0)` and the scale.
#[derive(Clone, Copy)]
pub(super) struct Projection {
    pub ox: f64,
    pub oy: f64,
    pub zoom: f64,
}

impl Projection {
    pub(super) fn new(css: &Css, state: &UiState) -> Self {
        let cam = state.ascend_cam;
        Self {
            ox: css.vw / 2.0 + cam.zoom * (-cam.x).floor(),
            oy: css.vh / 2.0 + cam.zoom * (-cam.y).floor(),
            zoom: cam.zoom,
        }
    }
    /// A world-space box on screen.
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> PxRect {
        PxRect::new(self.ox + x * self.zoom, self.oy + y * self.zoom, w * self.zoom, h * self.zoom)
    }
}

fn kinds(g: &GameState, tree: &HeavenlyTree) -> [Kind; UPGRADES.len()] {
    let mut kinds = [Kind::Hidden; UPGRADES.len()];
    for (uid, u) in UPGRADES.iter().enumerate() {
        if u.pool != Pool::Prestige {
            continue;
        }
        kinds[uid] = if tree.open[uid] {
            Kind::Crate
        } else if g.prestige_upgrade_show_if(uid)
            && u.parents.iter().any(|&p| (p as usize) < UPGRADES.len() && tree.open[p as usize])
        {
            Kind::Ghost
        } else {
            Kind::Hidden
        };
    }
    kinds
}

/// One `.parentLink`: its rotation origin (left middle), unit direction,
/// `width` and `opacity`, in world px.
#[derive(Clone, Copy)]
struct Link {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    len: f64,
    opacity: f32,
}

fn for_each_link(kinds: &[Kind; UPGRADES.len()], mut f: impl FnMut(usize, usize, Link)) {
    for (uid, u) in UPGRADES.iter().enumerate() {
        let kind = kinds[uid];
        if kind == Kind::Hidden {
            continue;
        }
        for (i, &pid) in u.parents.iter().enumerate() {
            let Some(p) = UPGRADES.get(pid as usize) else { continue };
            let (ox, oy) = (p.pos_x + 28.0, p.pos_y + 28.0);
            let (tx, ty) = (u.pos_x + 28.0, u.pos_y + 28.0);
            let dist = (tx - ox).hypot(ty - oy);
            if dist < 1.0 {
                continue;
            }
            let opacity = if kind == Kind::Ghost { 0.1 } else { 0.5 };
            // `transform-origin: 0% 50%` of the 8px tall strip at (origX, origY).
            let link = Link { x: ox, y: oy + 4.0, dx: (tx - ox) / dist, dy: (ty - oy) / dist, len: dist.floor(), opacity };
            f(uid, i, link);
        }
    }
}

/// `linkPulse.gif`: `linkPulse.png` flattened on the GIF's matte with 1-bit
/// alpha. Frame `i` is frame 0 shifted right by `i` px.
fn link_texture(sprites: &mut SpriteAtlas) -> Option<[[f32; 4]; 32 * 8]> {
    let img = sprites.load_image("linkPulse.png")?;
    if img.width != 32 || img.height != 8 {
        return None;
    }
    let mut tex = [[0f32; 4]; 32 * 8];
    for (i, t) in tex.iter_mut().enumerate() {
        let d = &img.data[i * 4..i * 4 + 4];
        if d[3] == 0 {
            continue;
        }
        let a = d[3] as f32 / 255.0;
        let matte = [79.0, 61.0, 49.0];
        *t = [
            d[0] as f32 * a + matte[0] * (1.0 - a),
            d[1] as f32 * a + matte[1] * (1.0 - a),
            d[2] as f32 * a + matte[2] * (1.0 - a),
            1.0,
        ];
    }
    Some(tex)
}

/// All visible links in one layer, rebuilt when the GIF frame, the view or
/// the tree changes.
fn links(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, g: &GameState, pj: &Projection, kinds: &[Kind; UPGRADES.len()]) {
    let z = css.zoom;
    let k = pj.zoom * z;
    let (ox, oy) = (pj.ox * z, pj.oy * z);
    let (vw, vh) = (css.vw * z, css.vh * z);
    // GIF frames are 10ms, which Chrome plays at 100ms.
    let phase = (g.t / 3 % 16) as f64;
    let mut hasher = DefaultHasher::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for_each_link(kinds, |uid, i, l| {
        let (px, py) = (-l.dy * 5.0, l.dx * 5.0);
        let (ax, ay) = (ox + l.x * k, oy + l.y * k);
        let (bx, by) = (ox + (l.x + l.dx * l.len) * k, oy + (l.y + l.dy * l.len) * k);
        let lx0 = ax.min(bx) - (px.abs() + 1.0) * k;
        let lx1 = ax.max(bx) + (px.abs() + 1.0) * k;
        let ly0 = ay.min(by) - (py.abs() + 1.0) * k;
        let ly1 = ay.max(by) + (py.abs() + 1.0) * k;
        if lx1 < 0.0 || ly1 < 0.0 || lx0 > vw || ly0 > vh {
            return;
        }
        (uid, i, l.opacity.to_bits()).hash(&mut hasher);
        x0 = x0.min(lx0);
        y0 = y0.min(ly0);
        x1 = x1.max(lx1);
        y1 = y1.max(ly1);
    });
    if x0 >= x1 {
        return;
    }
    let (bx0, by0) = (x0.max(0.0).floor() as i32, y0.max(0.0).floor() as i32);
    let (bx1, by1) = (x1.min(vw).ceil() as i32, y1.min(vh).ceil() as i32);
    let (bw, bh) = ((bx1 - bx0).max(0) as usize, (by1 - by0).max(0) as usize);
    if bw == 0 || bh == 0 {
        return;
    }
    let Some(tex) = link_texture(sprites) else {
        return;
    };
    let key = format!("asc-links:{:x}:{ox:.0},{oy:.0}:{k}:{phase}:{bx0},{by0},{bw}x{bh}", hasher.finish());
    let Some(bmp) = screen.cached_surface(&key, || {
        // Straight-alpha bytes, `source-over` per link.
        let mut data = vec![0u8; bw * bh * 4];
        let sample = |u: f64, v: f64| -> [f32; 4] {
            let (x, y) = (u - 0.5, v - 0.5);
            let (fx, fy) = (x.floor(), y.floor());
            let (tx, ty) = ((x - fx) as f32, (y - fy) as f32);
            let at = |ix: i64, iy: i64| -> [f32; 4] {
                if !(0..8).contains(&iy) {
                    return [0.0; 4];
                }
                tex[iy as usize * 32 + ix.rem_euclid(32) as usize]
            };
            let (ix, iy) = (fx as i64, fy as i64);
            let (p00, p10, p01, p11) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
            let mut o = [0f32; 4];
            for c in 0..4 {
                // Premultiply: texels are opaque or empty.
                let pm = |p: [f32; 4]| p[c] * if c < 3 { p[3] } else { 1.0 };
                let top = pm(p00) + (pm(p10) - pm(p00)) * tx;
                let bot = pm(p01) + (pm(p11) - pm(p01)) * tx;
                o[c] = top + (bot - top) * ty;
            }
            o
        };
        for_each_link(kinds, |_, _, l| {
            let (px, py) = (-l.dy, l.dx);
            let (ax, ay) = (ox + l.x * k, oy + l.y * k);
            let (ex, ey) = (ox + (l.x + l.dx * l.len) * k, oy + (l.y + l.dy * l.len) * k);
            let r = 5.0 * k;
            let lx0 = ((ax.min(ex) - px.abs() * r - 1.0).floor() as i32).max(bx0);
            let lx1 = ((ax.max(ex) + px.abs() * r + 1.0).ceil() as i32).min(bx1);
            let ly0 = ((ay.min(ey) - py.abs() * r - 1.0).floor() as i32).max(by0);
            let ly1 = ((ay.max(ey) + py.abs() * r + 1.0).ceil() as i32).min(by1);
            for y in ly0..ly1 {
                let wy = (y as f64 + 0.5 - ay) / k;
                for x in lx0..lx1 {
                    let wx = (x as f64 + 0.5 - ax) / k;
                    let u = wx * l.dx + wy * l.dy;
                    let v = wx * px + wy * py + 4.0;
                    if !(-1.0..9.0).contains(&v) || u < -1.0 || u > l.len + 1.0 {
                        continue;
                    }
                    let cov = ((u + 0.5).clamp(0.0, 1.0) * (l.len - u + 0.5).clamp(0.0, 1.0)) as f32 * l.opacity;
                    let s = sample(u - phase, v);
                    if s[3] <= 0.0 {
                        continue;
                    }
                    let i = ((y - by0) as usize * bw + (x - bx0) as usize) * 4;
                    let d = &mut data[i..i + 4];
                    let a = s[3] * cov;
                    let da = d[3] as f32 / 255.0 * (1.0 - a);
                    let out = a + da;
                    for c in 0..3 {
                        // `s` is premultiplied by its texel alpha.
                        d[c] = ((s[c] * cov + d[c] as f32 * da) / out).round().clamp(0.0, 255.0) as u8;
                    }
                    d[3] = (out * 255.0).round().min(255.0) as u8;
                }
            }
        });
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    screen.blit_device(&key, &bmp, bx0, by0, &BlitOpts::default());
}

/// The map: links, the decorative `scale(1.3)` slot behind Legacy, crates
/// and their hit regions. `blocked` boxes (the overlay) hide crate hover.
#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    tree: &HeavenlyTree,
    blocked: &[PxRect],
) {
    let pj = Projection::new(css, state);
    let kinds = kinds(g, tree);
    links(screen, sprites, css, g, &pj, &kinds);

    let view = PxRect::new(0.0, 0.0, css.vw, css.vh);
    let visible = |r: &PxRect| !r.intersect(&view).is_empty();
    // `.crate.heavenly:before` covers -20..68 around the 48px box and is
    // part of the crate for hit testing.
    let frame_of = |uid: usize| {
        let u = &UPGRADES[uid];
        pj.rect(u.pos_x + 6.0 - 20.0, u.pos_y + 6.0 - 20.0, 88.0, 88.0)
    };

    // `:hover` goes to the last crate in DOM order under the pointer.
    let mut hovered = None;
    if !state.ascend_panning && !blocked.iter().any(|b| css.hover(state, b)) {
        for (uid, &kind) in kinds.iter().enumerate() {
            if kind != Kind::Hidden && css.hover(state, &frame_of(uid)) {
                hovered = Some(uid);
            }
        }
    }

    // Decorative slot: `left:-30px; top:-30px; opacity:0.8; transform:scale(1.3)`.
    // Its box is centered on (0, 0); the slot is 88px around it, scaled by 1.3.
    let deco = pj.rect(-44.0 * 1.3, -44.0 * 1.3, 88.0 * 1.3, 88.0 * 1.3);
    if visible(&deco) {
        let opts = BlitOpts { alpha_scale: 0.8, ..Default::default() };
        css::image(screen, sprites, css, "ascendSlot.png", Some([0.0, 0.0, 88.0, 88.0]), &deco, &opts);
    }

    for (uid, &kind) in kinds.iter().enumerate() {
        if kind == Kind::Hidden {
            continue;
        }
        let u = &UPGRADES[uid];
        let frame = frame_of(uid);
        if !visible(&frame) {
            continue;
        }
        let hover = hovered == Some(uid);
        let bought = g.upgrades[uid].bought;
        // `.crate:hover { top: -1px }`
        let lift = if hover { -pj.zoom } else { 0.0 };
        let opacity = match kind {
            Kind::Ghost => 0.2,
            _ if bought || hover => 1.0,
            _ => 0.8,
        };
        let opts = BlitOpts { alpha_scale: opacity, ..Default::default() };
        if kind == Kind::Crate {
            // `Game.PermanentSlotIcon`: an assigned slot shows its upgrade.
            let icon = assigned_upgrade(g, uid).map_or(u.icon, |a| UPGRADES[a].icon);
            let bx = pj.rect(u.pos_x + 6.0, u.pos_y + 6.0, 48.0, 48.0).offset(0.0, lift);
            css::icon(screen, sprites, css, "icons.png", icon, &bx, &opts);
        }
        let slot = if hover {
            88.0
        } else if bought {
            0.0
        } else {
            176.0
        };
        css::image(screen, sprites, css, "ascendSlot.png", Some([slot, 0.0, 88.0, 88.0]), &frame.offset(0.0, lift), &opts);

        if kind == Kind::Crate {
            let mut hit = css.hit(format!("heavenlyNode-{uid}"), &frame, 52);
            hit.on_click = Some(HitAction::AscendClickNode(uid));
            hit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
            screen.add_hit(hit);
        }
    }
}
