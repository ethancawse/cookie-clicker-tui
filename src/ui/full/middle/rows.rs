//! `#centerArea` without a menu: `#buildingsMaster` with the muted shelf,
//! one `.row` per shown building (canvas or `.rowSpecial`, 16px
//! `.separatorBottom`, `.productButtons`) and the area's scrollbar.

use cookie_engine::data::BUILDINGS;
use cookie_engine::GameState;

use super::diorama::{self, clone_title, grandma_tag};
use super::paint::{self, BoxShadow, BoxStyle, FRAME_BORDER};
use super::{hit, open_minigame, window_background, SCROLL_KEY, SCROLL_MAX_KEY, SCROLL_PAGE_KEY, WHEEL_STEP};
use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::{DecodedImage, SpriteAtlas};
use crate::ui::css::{self, line_metrics, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SCROLLBAR_W};
use crate::ui::full::{minigames, View};
use crate::ui::middle_panel::{seeded_hash, seeded_next, BUILDING_ART};
use crate::ui::state::UiState;

/// `.rowCanvas` height.
const CANVAS_H: f64 = 128.0;
/// `.row` bottom padding holding its `.separatorBottom`.
const SEPARATOR_H: f64 = 16.0;
/// `#buildingsMaster` `min-height` and `margin-bottom`.
const MASTER_MIN_H: f64 = 24.0;
const MASTER_MARGIN: f64 = 8.0;
/// `#buildingsMute` padding (top, right, left) and the 32px layout box of a
/// `.tinyProductIcon` (64px, `margin:-16px`, `scale(0.5)`).
const MUTE_PAD_TOP: f64 = 4.0;
const MUTE_PAD_RIGHT: f64 = 16.0;
const MUTE_PAD_LEFT: f64 = 64.0;
const TINY_ICON: f64 = 32.0;

/// `#buildingsMaster` font: bold small-caps 12px Tahoma, `0 1px 0 #000`.
const MASTER_FONT: Font = Font::new(Family::Tahoma, 12.0).bold().small_caps();
/// `.shadowFilter` (`drop-shadow(0 3px 2px #000)`) folded into the text shadow.
const MUTED_LABEL_SHADOWS: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0xff000000), Shadow::new(0.0, 3.0, 2.0, 0xff000000)];

/// `.productButton`: bold 11px Tahoma, `padding:4px 8px`, 1px black outline.
const BUTTON_FONT: Font = Font::new(Family::Tahoma, 11.0).bold();
const BUTTON_H: f64 = 19.0;
const OUTLINE_1PX: &[Shadow] = &[
    Shadow::new(1.0, 1.0, 0.0, 0xff000000),
    Shadow::new(-1.0, 1.0, 0.0, 0xff000000),
    Shadow::new(1.0, -1.0, 0.0, 0xff000000),
    Shadow::new(-1.0, -1.0, 0.0, 0xff000000),
];
const BUTTON_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(-1.0, -1.0, 0.0, 0.0, 0x40ffffff),
    BoxShadow::inset(0.0, 0.0, 1.0, 1.0, 0x80000000),
];
/// `.productLevel { width:65px }` plus padding.
const LEVEL_W: f64 = 81.0;

/// `a.smallFancyButton.framed` (the You row's Customize button).
const FANCY_FONT: Font = Font::new(Family::Merriweather, 12.0).bold().small_caps();
const FANCY_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 0.0, 6.0, 1.0, 0x80000000),
];
const FANCY_TEXT_SHADOW: &[Shadow] = &[Shadow::new(0.0, 1.0, 1.0, 0xff000000)];

/// Grandma name tags and clone titles drawn on the canvas.
const GRANDMA_TAG_FONT: Font = Font::new(Family::Merriweather, 14.0);
const CLONE_TAG_FONT: Font = Font::new(Family::Merriweather, 9.0);

pub(crate) struct Row {
    pub bid: usize,
    /// Top in `#centerArea` content px.
    pub top: f64,
    /// Including the 16px separator.
    pub h: f64,
    /// `.rowSpecial` height when the minigame is open.
    pub special: Option<f64>,
}

/// Geometry of `#centerArea`'s content for one frame.
pub(crate) struct Layout {
    /// `#buildingsMaster` height (0 when hidden).
    pub master_h: f64,
    /// `#buildingsMute` height (its padding plus icon lines).
    pub mute_h: f64,
    pub muted: Vec<usize>,
    pub per_line: usize,
    pub line_h: f64,
    pub rows: Vec<Row>,
    pub content_h: f64,
}

impl Layout {
    pub fn new(g: &GameState, state: &UiState, row_w: f64) -> Self {
        let shown = |id: usize| g.buildings[id].amount > 0;
        let muted: Vec<usize> = (1..BUILDINGS.len()).filter(|&id| shown(id) && g.buildings[id].muted).collect();
        // Icons sit on the baseline of a 12px line box: 32px above it plus
        // the strut's part below it (`line-height:1`).
        let m = line_metrics(&MASTER_FONT);
        let below = m.descent + (MASTER_FONT.size - m.ascent - m.descent) / 2.0;
        let line_h = TINY_ICON + below.floor().max(0.0);
        let per_line = (((row_w - MUTE_PAD_LEFT - MUTE_PAD_RIGHT) / TINY_ICON).floor() as usize).max(1);
        let mute_h = MUTE_PAD_TOP + muted.len().div_ceil(per_line) as f64 * line_h;
        let (master_h, mut y) = if g.prefs.extra_buttons {
            let h = mute_h.max(MASTER_MIN_H);
            (h, h + MASTER_MARGIN)
        } else {
            (0.0, 0.0)
        };
        let open = open_minigame(state, g);
        let mut rows = Vec::new();
        for bid in (1..BUILDINGS.len()).filter(|&id| shown(id) && !g.buildings[id].muted) {
            let special = (open == Some(bid)).then(|| minigames::panel_height(g, state, bid, row_w));
            let h = special.unwrap_or(CANVAS_H) + SEPARATOR_H;
            rows.push(Row { bid, top: y, h, special });
            y += h;
        }
        Layout { master_h, mute_h, muted, per_line, line_h, rows, content_h: y }
    }
}

pub(crate) fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let css = v.css;
    let area = v.lay.center;
    let row_w = (area.w - SCROLLBAR_W).max(0.0);
    let lay = Layout::new(g, state, row_w);
    let max = (lay.content_h - area.h).max(0.0).ceil();
    // A newly opened minigame scrolls its `.rowSpecial` to the top of the
    // area, again after a resize so its controls stay on screen.
    let opened = lay.rows.iter().find(|r| r.special.is_some());
    let key = opened.map(|r| (r.bid, area.w as u32, area.h as u32));
    if state.full_opened_mg != key {
        state.full_opened_mg = key;
        if let Some(row) = opened {
            state.scroll_set(SCROLL_KEY, row.top.min(max) as usize);
        }
    }
    let scroll = (state.scroll_get(SCROLL_KEY) as f64).min(max);
    state.scroll_set(SCROLL_KEY, scroll as usize);
    state.scroll_set(SCROLL_MAX_KEY, max as usize);
    state.scroll_set(SCROLL_PAGE_KEY, area.h as usize);
    let y0 = area.y - scroll;

    css::clip(screen, &css, &area);
    let content_bottom = (y0 + lay.content_h).max(area.y);
    if content_bottom < area.bottom() {
        let rest = PxRect::new(area.x, content_bottom, row_w, area.bottom() - content_bottom);
        window_background(screen, sprites, g, v, &rest);
    }
    if lay.master_h > 0.0 {
        master(screen, state, g, sprites, &css, &lay, &PxRect::new(area.x, y0, row_w, lay.master_h), &area, max);
    }
    for row in &lay.rows {
        let r = PxRect::new(area.x, y0 + row.top, row_w, row.h);
        if r.bottom() <= area.y || r.y >= area.bottom() {
            continue;
        }
        building_row(screen, state, g, sprites, v, row, &r, &area);
    }
    css::scrollbar(screen, &css, &PxRect::new(area.right() - SCROLLBAR_W, area.y, SCROLLBAR_W, area.h), lay.content_h, scroll);
    css::unclip(screen);

    let mut wheel = hit(&css, "centerBuildingsScroll", &area, 11);
    wheel.on_wheel = Some(WheelAction::Scroll { key: SCROLL_KEY.into(), step: WHEEL_STEP, max: max as usize });
    screen.add_hit(wheel);
}

/// `#buildingsMaster`: darkNoise with an inset shadow, its separator 8px
/// below, the faded "Muted:" label and the centered muted-building icons.
#[allow(clippy::too_many_arguments)]
fn master(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    lay: &Layout,
    m: &PxRect,
    area: &PxRect,
    max: f64,
) {
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    css::tiled(screen, sprites, css, "darkNoise.jpg", m, (0.0, 0.0), (true, true), &opts);
    const INSET: &[BoxShadow] = &[BoxShadow::inset(0.0, 0.0, 4.0, 0.0, 0xff000000)];
    paint::draw_box(screen, css, m, "master", &BoxStyle::new(0.0, 0, INSET));
    css::horizontal_beam(screen, sprites, css, &PxRect::new(m.x, m.bottom() - MASTER_MARGIN, m.w, SEPARATOR_H));
    let label = g.loc.t("Muted:");
    let shadows = if screen.css_filters { MUTED_LABEL_SHADOWS } else { &MUTED_LABEL_SHADOWS[..1] };
    let style = TextStyle::new(MASTER_FONT, 0xffffffff).shadows(shadows).opacity(0.5);
    // `left:8px; bottom:12px` of `#buildingsMute`, clipped by `#centerArea`.
    let label_box = PxRect::new(m.x + 8.0, m.y + lay.mute_h - 12.0 - 12.0, m.w, 12.0);
    css::text_in(screen, css, &label_box, Align::Left, &label, &style);

    let visible = m.intersect(area);
    if !lay.muted.is_empty() && !visible.is_empty() {
        let mut scroll = hit(css, "mutedScroll", &visible, 17);
        scroll.on_wheel = Some(WheelAction::Scroll { key: SCROLL_KEY.into(), step: WHEEL_STEP, max: max as usize });
        screen.add_hit(scroll);
    }
    let content_w = m.w - MUTE_PAD_LEFT - MUTE_PAD_RIGHT;
    for (i, &bid) in lay.muted.iter().enumerate() {
        let (line, col) = (i / lay.per_line, i % lay.per_line);
        let in_line = (lay.muted.len() - line * lay.per_line).min(lay.per_line);
        let x0 = m.x + MUTE_PAD_LEFT + (content_w - in_line as f64 * TINY_ICON) / 2.0;
        let r = PxRect::new(x0 + col as f64 * TINY_ICON, m.y + MUTE_PAD_TOP + line as f64 * lay.line_h, TINY_ICON, TINY_ICON);
        let vis = r.intersect(area);
        if vis.is_empty() {
            continue;
        }
        let hover = css.hover(state, &vis);
        let alpha = if hover { 1.0 } else { 0.8 };
        let src = [0.0, BUILDINGS[bid].icon as f64 * 64.0, 64.0, 64.0];
        paint::drop_shadow(screen, sprites, css, "buildings.png", src, &r, 3.0, 2.0, alpha);
        css::image(screen, sprites, css, "buildings.png", Some(src), &r, &BlitOpts { alpha_scale: alpha, ..Default::default() });
        let mut h = hit(css, format!("muteBld-{bid}"), &vis, 18);
        h.on_click = Some(HitAction::MuteBuilding(bid, false));
        h.tooltip = Some(TooltipSource::MutedBuilding(bid));
        screen.add_hit(h);
    }
}

#[allow(clippy::too_many_arguments)]
fn building_row(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    v: &View,
    row: &Row,
    r: &PxRect,
    area: &PxRect,
) {
    let css = v.css;
    let bid = row.bid;
    if let Some(sh) = row.special {
        let special = PxRect::new(r.x, r.y, r.w, sh);
        let vis = special.intersect(area);
        if !vis.is_empty() {
            // `.rowSpecial { background:#000 url(img/mapBG.jpg) fixed }`.
            let opts = BlitOpts { keep_text: false, ..Default::default() };
            css::fill(screen, &css, &vis, 0xff000000);
            css::tiled(screen, sprites, &css, "mapBG.jpg", &vis, (-vis.x, -vis.y), (true, true), &opts);
            css::clip(screen, &css, &vis);
            minigames::render(screen, state, g, sprites, v, bid, special);
            css::unclip(screen);
        }
    } else {
        canvas(screen, state, g, sprites, &css, bid, &PxRect::new(r.x, r.y, r.w, CANVAS_H), area);
    }
    css::horizontal_beam(screen, sprites, &css, &PxRect::new(r.x, r.bottom() - SEPARATOR_H, r.w, SEPARATOR_H));
    product_buttons(screen, state, g, sprites, &css, bid, r, area);
    if bid == 19 && row.special.is_none() {
        customize_button(screen, state, &css, r, area);
    }
    let vis = r.intersect(area);
    if !vis.is_empty() {
        let mut h = hit(&css, format!("centerBldRow-{bid}"), &vis, 12);
        h.tooltip = Some(TooltipSource::Building(bid));
        screen.add_hit(h);
    }
}

/* --------------------------------------------------------------------------
   The building canvas (`Game.Object.draw`, main.js:8236)
   -------------------------------------------------------------------------- */

/// Draw `img` (or its `[sx, sx + sw)` frame slice) at an integer canvas
/// position with source-over onto an opaque RGBA canvas.
#[allow(clippy::too_many_arguments)]
fn draw_into(buf: &mut [u8], cw: usize, ch: usize, img: &DecodedImage, sx: usize, sw: usize, dx: i32, dy: i32) {
    for y in 0..img.height {
        let ty = dy + y as i32;
        if ty < 0 || ty as usize >= ch {
            continue;
        }
        for x in 0..sw.min(img.width.saturating_sub(sx)) {
            let tx = dx + x as i32;
            if tx < 0 || tx as usize >= cw {
                continue;
            }
            let si = (y * img.width + sx + x) * 4;
            let a = img.data[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let di = (ty as usize * cw + tx as usize) * 4;
            for k in 0..3 {
                buf[di + k] = ((img.data[si + k] as u32 * a + buf[di + k] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
    }
}

/// `ctx.drawImage(img, x, y, w, h)` with nearest sampling (background tiles).
#[allow(clippy::too_many_arguments)]
fn draw_scaled(buf: &mut [u8], cw: usize, ch: usize, img: &DecodedImage, dx: i32, dy: i32, w: usize, h: usize) {
    if img.width == 0 || img.height == 0 {
        return;
    }
    for y in 0..h {
        let ty = dy + y as i32;
        if ty < 0 || ty as usize >= ch {
            continue;
        }
        let sy = (y * img.height / h).min(img.height - 1);
        for x in 0..w {
            let tx = dx + x as i32;
            if tx < 0 || tx as usize >= cw {
                continue;
            }
            let sx = (x * img.width / w).min(img.width - 1);
            let si = (sy * img.width + sx) * 4;
            let a = img.data[si + 3] as u32;
            let di = (ty as usize * cw + tx as usize) * 4;
            for k in 0..3 {
                buf[di + k] = ((img.data[si + k] as u32 * a + buf[di + k] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
    }
}

/// Blend black over the canvas px where `inside` holds (`fillRect` or a
/// thick `lineTo` stroke at `globalAlpha`).
fn darken(buf: &mut [u8], cw: usize, ch: usize, alpha: f64, inside: impl Fn(f64, f64) -> bool) {
    for y in 0..ch {
        for x in 0..cw {
            if inside(x as f64 + 0.5, y as f64 + 0.5) {
                let di = (y * cw + x) * 4;
                for k in 0..3 {
                    buf[di + k] = (buf[di + k] as f64 * (1.0 - alpha)).round() as u8;
                }
            }
        }
    }
}

/// A placed grandma name tag, in canvas px.
struct Tag {
    text: String,
    x: f64,
    y: f64,
    w: f64,
}

#[allow(clippy::too_many_arguments)]
fn canvas(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    bid: usize,
    c: &PxRect,
    area: &PxRect,
) {
    let cw = c.w.round().max(1.0) as usize;
    let ch = CANVAS_H as usize;
    diorama::ensure_pics(state, g, bid, cw as f64);
    let spec = &BUILDING_ART[bid];
    let pics = &state.diorama_pics[bid];

    // `mouseOn` selection with the original's margins.
    let mouse = css
        .mouse(state)
        .filter(|&(x, y)| c.contains(x, y) && area.contains(x, y))
        .map(|(x, y)| (x - c.x, y - c.y));
    let selected = mouse.and_then(|(mx, my)| {
        let (mw, mh) = match bid {
            1 => (-18.0, -10.0),
            19 => (-16.0, 64.0),
            _ => return None,
        };
        pics.iter()
            .rposition(|p| mx >= p.x - mw && mx < p.x + 64.0 + mw && my >= p.y - mh && my < p.y + 64.0 + mh)
    });
    // The selected grandma shakes on each redraw (every third frame).
    let step = g.t / 3;
    let jitter = selected.filter(|_| bid == 1).map(|i| {
        let mut h = seeded_hash(&format!("jitter {step} {}", pics[i].id));
        ((seeded_next(&mut h) * 4.0 - 2.0).floor() as i32, (seeded_next(&mut h) * 4.0 - 2.0).floor() as i32)
    });
    let tag = selected.filter(|_| bid == 1).map(|i| {
        let p = &pics[i];
        let t = grandma_tag(g, g.buildings[1].level, p.id);
        let w = css::measure(&GRANDMA_TAG_FONT, &t.text, 0.0) + 12.0;
        let x = (p.x + 32.0 - w / 2.0 + t.x_offset).min(cw as f64 - w).max(0.0);
        Tag { text: t.text, x, y: t.y, w }
    });

    let genes = (bid == 19).then_some(&g.you_customizer.genes);
    let (seed, count, mask) = &state.diorama_key[bid];
    // The tag itself is drawn live; its backing and connector are part of
    // the bitmap and can move when the localized name or age changes.
    let tag_box = tag.as_ref().map(|t| (t.x.to_bits(), t.y.to_bits(), t.w.to_bits()));
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    paint::cached(screen, css, c, format_args!("mrow:{bid}:{cw}:{seed:?}:{count}:{mask}:{genes:?}:{selected:?}:{jitter:?}:{tag_box:?}"), &opts, |w, h| {
        if bid == 19 {
            sprites.get_clone(g, 1.0, 1.0);
        }
        let mut buf = vec![0u8; cw * ch * 4];
        for px in buf.chunks_exact_mut(4) {
            px[3] = 255;
        }
        if let Some(bg) = sprites.load_image(spec.bg) {
            for ty in (0..ch).step_by(128) {
                for tx in (0..cw).step_by(128) {
                    draw_scaled(&mut buf, cw, ch, &bg, tx as i32, ty as i32, 128, 128);
                }
            }
        }
        for (i, p) in pics.iter().enumerate() {
            let file = if bid == 19 { "clone" } else { p.pic.as_str() };
            let Some(img) = sprites.load_image(file) else { continue };
            let (mut dx, mut dy) = (p.x as i32, p.y as i32);
            if Some(i) == selected {
                if let Some(t) = &tag {
                    let (x0, y0) = (p.x + 32.0, p.y + 32.0);
                    let (x1, y1) = ((t.x + t.w / 2.0).floor(), (t.y + 20.0).floor());
                    let (vx, vy) = (x1 - x0, y1 - y0);
                    let len2 = (vx * vx + vy * vy).max(1e-9);
                    // `lineWidth = 8` with butt caps.
                    darken(&mut buf, cw, ch, 0.75, |x, y| {
                        let along = ((x - x0) * vx + (y - y0) * vy) / len2;
                        let (ex, ey) = (x0 + vx * along - x, y0 + vy * along - y);
                        (0.0..=1.0).contains(&along) && ex * ex + ey * ey <= 16.0
                    });
                    let (rx, ry, rw) = (t.x.floor(), t.y.floor(), t.w.floor());
                    darken(&mut buf, cw, ch, 0.75, |x, y| x >= rx && x < rx + rw && y >= ry && y < ry + 24.0);
                }
                if let Some((jx, jy)) = jitter {
                    dx += jx;
                    dy += jy;
                }
            }
            if p.frame >= 0 {
                let fw = img.width / spec.frames.max(1);
                draw_into(&mut buf, cw, ch, &img, p.frame as usize * fw, fw, dx, dy);
            } else {
                draw_into(&mut buf, cw, ch, &img, 0, img.width, dx, dy);
            }
            if Some(i) == selected && bid == 19 {
                if let Some(light) = sprites.load_image("youLight.png") {
                    draw_into(&mut buf, cw, ch, &light, 0, light.width, p.x as i32 + 11, 0);
                }
            }
        }
        if (cw, ch) == (w, h) {
            return RgbaBitmap { width: w, height: h, data: buf };
        }
        // Upscale the canvas to device pixels like the browser does.
        let mut data = vec![0u8; w * h * 4];
        for y in 0..h {
            let sy = (y * ch / h).min(ch - 1);
            for x in 0..w {
                let sx = (x * cw / w).min(cw - 1);
                let si = (sy * cw + sx) * 4;
                let di = (y * w + x) * 4;
                data[di..di + 4].copy_from_slice(&buf[si..si + 4]);
            }
        }
        RgbaBitmap { width: w, height: h, data }
    });

    if let Some(t) = &tag {
        // `rgba(255,255,255,0.7)`; names in white come from a supporter list the game fetches online.
        let style = TextStyle::new(GRANDMA_TAG_FONT, 0xb3ffffff);
        let tw = css::text_width(&style, &t.text);
        css::text(screen, css, c.x + (t.x + t.w / 2.0).floor() - tw / 2.0, c.y + (t.y + 16.0).floor(), &t.text, &style);
    }
    if let (Some(i), 19) = (selected, bid) {
        let p = &state.diorama_pics[bid][i];
        let text = clone_title(g, p.id);
        let w = css::measure(&CLONE_TAG_FONT, &text, 0.0) + 12.0;
        let x = (p.x + 32.0 - w / 2.0).min(cw as f64 - w).max(0.0);
        let mid = (x + w / 2.0).floor();
        for (dy, color) in [(1.0, 0xff000000), (0.0, 0xffffffff)] {
            let style = TextStyle::new(CLONE_TAG_FONT, color);
            let tw = css::text_width(&style, &text);
            css::text(screen, css, c.x + mid - tw / 2.0, c.y + 10.0 + dy, &text, &style);
        }
    }
    if !spec.grandma || g.season != "christmas" {
        return;
    }
    let visible = c.intersect(area);
    for p in pics.iter().filter(|p| p.pic == "elfGrandma.png") {
        let vis = PxRect::new(c.x + p.x, c.y + p.y, 64.0, 64.0).intersect(&visible);
        if !vis.is_empty() {
            let mut h = hit(css, format!("elf-{}", p.id), &vis, 13);
            h.on_click = Some(HitAction::WinElfGrandma);
            screen.add_hit(h);
        }
    }
}

/* --------------------------------------------------------------------------
   Row buttons (`.productButtons`, floated right from the row's corner)
   -------------------------------------------------------------------------- */

enum Button {
    Level,
    Minigame(bool),
    Mute,
    Dragon(String),
}

#[allow(clippy::too_many_arguments)]
fn product_buttons(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    bid: usize,
    r: &PxRect,
    area: &PxRect,
) {
    let def = &BUILDINGS[bid];
    let lumps_on = g.can_lumps() && g.ascension_mode != 1;
    let mg_ready = !def.minigame_name.is_empty() && g.is_minigame_ready(bid) && g.ascension_mode != 1;
    let y = r.bottom() - BUTTON_H;
    if y >= area.bottom() || r.bottom() <= area.y {
        return;
    }
    let dragon = if mg_ready && g.has_aura("Supreme Intellect") {
        let si = g.aura_mult("Supreme Intellect");
        let desc = match bid {
            2 => format!("Garden plants age and mutate <b>{}%</b> faster.", (5.0 * si).round() as i32),
            5 => "The stock market is more chaotic.".to_string(),
            6 => "The jade slot behaves as a ruby slot and the ruby slot behaves as a diamond slot.".to_string(),
            7 => {
                let p = (10.0 * si).round() as i32;
                format!("Grimoire spells are <b>{p}%</b> cheaper but fail <b>{p}%</b> more.")
            }
            _ => String::new(),
        };
        (!desc.is_empty()).then_some(Button::Dragon(desc))
    } else {
        None
    };
    let buttons = [
        lumps_on.then_some(Button::Level),
        (lumps_on && mg_ready).then(|| Button::Minigame(state.open_minigame.as_deref() == Some(def.name))),
        g.prefs.extra_buttons.then_some(Button::Mute),
        dragon,
    ];
    let mut right = r.right() + 1.0;
    let normal = TextStyle::new(BUTTON_FONT, 0xffcccccc).shadows(OUTLINE_1PX);
    for b in buttons.into_iter().flatten() {
        let label = match &b {
            Button::Level => format!("lvl {}", crate::ui::helpers::fmt(g, g.buildings[bid].level as f64, 0)),
            Button::Minigame(open) => g.loc.fmt(if *open { "Close %1" } else { "View %1" }, &[def.minigame_name]),
            Button::Mute => g.loc.t("Mute"),
            Button::Dragon(_) => String::new(),
        };
        let w = match b {
            Button::Level => LEVEL_W,
            Button::Dragon(_) => 32.0,
            _ => css::text_width(&normal, &label) + 16.0,
        };
        let rect = PxRect::new(right - w, y, w, BUTTON_H);
        right = rect.x - 2.0;
        let vis = rect.intersect(area);
        if vis.is_empty() {
            continue;
        }
        let hover = css.hover(state, &vis);
        let level = matches!(b, Button::Level);
        let style = BoxStyle {
            radii: [4.0, if level { 0.0 } else { 4.0 }, 0.0, 0.0],
            bg: if hover { 0x80000000 } else { 0x40000000 },
            border: 0.0,
            border_colors: [0; 4],
            shadows: BUTTON_SHADOWS,
        };
        let key = [["pbtn00", "pbtn01"], ["pbtn10", "pbtn11"]][level as usize][hover as usize];
        paint::draw_box(screen, css, &rect, key, &style);
        if !label.is_empty() {
            let text_style = TextStyle::new(BUTTON_FONT, if hover { 0xffffffff } else { 0xffcccccc }).shadows(OUTLINE_1PX);
            let baseline = rect.y + 4.0 + line_metrics(&BUTTON_FONT).baseline_in(11.0);
            css::text(screen, css, rect.x + 8.0, baseline, &label, &text_style);
        }
        let (id, action, tooltip) = match b {
            Button::Level => {
                let up = PxRect::new(rect.right() - 8.0 - 33.0, rect.bottom() - 19.0, 33.0, 19.0);
                let opts = BlitOpts { alpha_scale: if hover { 1.0 } else { 0.75 }, ..Default::default() };
                css::image(screen, sprites, css, "levelUp.png", None, &up, &opts);
                (format!("lvlBld-{bid}"), Some(HitAction::LevelUpBuilding(bid)), Some(TooltipSource::BuildingLevel(bid)))
            }
            Button::Minigame(_) => (format!("openMg-{bid}"), Some(HitAction::ToggleMinigame(def.name.to_string())), None),
            Button::Mute => (
                format!("muteBld-{bid}"),
                Some(HitAction::MuteBuilding(bid, true)),
                Some(TooltipSource::Static(format!(
                    "<div style=\"width:150px;text-align:center;font-size:11px;\" id=\"tooltipMuteBuilding\"><b>{}</b><br>({})</div>",
                    label,
                    g.loc.t("Minimize this building")
                ))),
            ),
            Button::Dragon(desc) => {
                // A 48px icon at `scale(0.5)` in a 16px inline box.
                let icon = PxRect::new(rect.x + 4.0, rect.y + rect.h / 2.0 - 12.0, 24.0, 24.0);
                css::icon(screen, sprites, css, "icons.png", [30, 12], &icon, &BlitOpts::default());
                (
                    format!("dragonBoost-{bid}"),
                    None,
                    Some(TooltipSource::Static(format!(
                        "<div class=\"name\">Supreme Intellect</div><div class=\"line\"></div>{desc}"
                    ))),
                )
            }
        };
        let mut h = hit(css, id, &vis, 18);
        h.on_click = action;
        h.tooltip = tooltip;
        screen.add_hit(h);
    }
}

/// The You row's `Customize` button (`left:8px; bottom:22px`).
fn customize_button(screen: &mut ScreenBuffer, state: &UiState, css: &Css, r: &PxRect, area: &PxRect) {
    let label = "Customize";
    let base = TextStyle::new(FANCY_FONT, 0xffcccccc).shadows(FANCY_TEXT_SHADOW);
    let tw = css::text_width(&base, label);
    let rect = PxRect::new(r.x + 8.0, r.bottom() - 24.0 - 22.0, tw + 18.0, 22.0);
    let vis = rect.intersect(area);
    if vis.is_empty() {
        return;
    }
    let hover = css.hover(state, &vis);
    let style = BoxStyle {
        radii: [2.0; 4],
        bg: 0xff000000,
        border: 1.0,
        border_colors: if hover { [0xffffffff; 4] } else { FRAME_BORDER },
        shadows: FANCY_SHADOWS,
    };
    paint::draw_box(screen, css, &rect, if hover { "fancy1" } else { "fancy0" }, &style);
    let text_style = if hover { TextStyle::new(FANCY_FONT, 0xffffffff) } else { base };
    css::text_in(screen, css, &PxRect::new(rect.x + 9.0, rect.y + 5.0, tw, 12.0), Align::Left, label, &text_style);
    let mut h = hit(css, "customizeYou", &vis, 18);
    h.on_click = Some(HitAction::OpenCustomizeYou);
    screen.add_hit(h);
}
