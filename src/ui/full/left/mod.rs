//! `#sectionLeft`: the background canvas (big cookie, cursors, milk,
//! wrinklers, special tabs) under the bakery name, the cookie counter, the
//! buffs, the Cursor level button, the special popup and the version number.

mod canvas;
mod gfx;
mod popup;

use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, wrap, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SHADOW_OUTLINE, SHADOW_SOFT};
use crate::ui::full::View;
use crate::ui::helpers::{bakery_title, fmt, fmt_seconds, get_loc};
use crate::ui::left_panel::{bakery_tooltip, buff_details, pad_million_cookies};
use crate::ui::state::UiState;

use canvas::Frame;

pub(crate) fn release_layers() {
    canvas::release_under_layer();
    gfx::release_batch_layers();
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let now = g.current_time_ms();
    state.prune_particles(now);
    let f = Frame::new(v);
    canvas::render(screen, state, g, sprites, v, &f, now);
    let css = &v.css;
    css::clip(screen, css, &v.lay.left);
    level_button(screen, state, g, sprites, css, &f);
    cookies(screen, g, css, &f);
    bakery_name(screen, state, g, css, &f);
    popup::render(screen, state, g, sprites, css, &f);
    buffs(screen, state, g, sprites, css, &f);
    let version = TextStyle::new(Font::new(Family::Merriweather, 22.0), 0xffffffff).shadows(SHADOW_SOFT).opacity(0.5);
    let vr = PxRect::new(f.r.x + 8.0, f.r.bottom() - 30.0, f.r.w, 22.0);
    css::text_in(screen, css, &vr, Align::Left, &format!("v. {}", g.version), &version);
    css::unclip(screen);
}

/// A `.crate.enabled` of `r` (its 48px icon box, possibly scaled): rgba(0,0,0,0.25)
/// behind the icon, `upgradeFrame.png` around it, the crate box drop shadow,
/// and the hover lift.
fn crate_box(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, icon: [u16; 2], hover: bool, k: f64) {
    let r = if hover { r.offset(0.0, -k) } else { *r };
    let frame = PxRect::new(r.x - 6.0 * k, r.y - 6.0 * k, 60.0 * k, 60.0 * k);
    let src = Some(if hover { [120.0, 0.0, 60.0, 60.0] } else { [0.0, 0.0, 60.0, 60.0] });
    let isrc = Some([icon[0] as f64 * 48.0, icon[1] as f64 * 48.0, 48.0, 48.0]);
    // `.crateBox`'s `drop-shadow(0px 3px 2px #000)` of the frame, the
    // translucent box and the icon.
    if screen.css_filters {
        let shadow = BlitOpts { silhouette: Some(0), alpha_scale: 0.8, ..Default::default() };
        let down = 3.0 * k;
        css::fill(screen, css, &r.offset(0.0, down), 0x33000000);
        gfx::image(screen, sprites, css, "icons.png", isrc, &r.offset(0.0, down), &shadow);
        gfx::image(screen, sprites, css, "upgradeFrame.png", src, &frame.offset(0.0, down), &shadow);
    }
    css::fill(screen, css, &r, 0x40000000);
    gfx::image(screen, sprites, css, "icons.png", isrc, &r, &BlitOpts::default());
    gfx::image(screen, sprites, css, "upgradeFrame.png", src, &frame, &BlitOpts::default());
}

/// `#cookies`: the cookie count (line breaks after the number once the text is
/// longer than 14 characters) and `#cookiesPerSecond`.
fn cookies(screen: &mut ScreenBuffer, g: &GameState, css: &Css, f: &Frame) {
    let n = g.cookies_d.round();
    let value = pad_million_cookies(fmt(g, n, 0), g.cookies_d, g.prefs.format);
    let mut count = if g.loc.is_en {
        format!("{value} {}", if n == 1.0 { "cookie" } else { "cookies" })
    } else {
        strip_html(&g.loc.plural("%1 cookie", n, &value))
    };
    if count.chars().count() > 14 {
        count = count.replacen(' ', "\n", 1);
    }
    let font = if g.prefs.monospace { Font::new(Family::Courier, 28.0).bold() } else { Font::new(Family::Merriweather, 28.0) };
    let small = Font::new(Family::Merriweather, 14.0);
    let cps = format!("{} {}", get_loc(g, "per second:"), fmt(g, g.cookies_ps * (1.0 - g.cps_sucked), 1));
    let (w, x) = (f.r.w, f.r.x);
    let lines = wrap(&font, &count, w);
    let cps_lines = wrap(&small, &cps, w);
    let top = f.r.y + (f.r.h * 0.1).floor();
    let h = 4.0 + lines.len() as f64 * 28.0 + cps_lines.len() as f64 * 14.0;
    css::fill(screen, css, &PxRect::new(x, top, w, h), 0x66000000);
    let style = TextStyle::new(font, 0xffffffff).shadows(SHADOW_OUTLINE);
    let mut y = top + 2.0;
    for l in &lines {
        css::text_in(screen, css, &PxRect::new(x, y, w, 28.0), Align::Center, l, &style);
        y += 28.0;
    }
    let ink = if g.cps_sucked > 0.0 { 0xffff0000 } else { 0xffffffff };
    let style = TextStyle::new(small, ink).shadows(SHADOW_OUTLINE);
    for l in &cps_lines {
        css::text_in(screen, css, &PxRect::new(x, y, w, 14.0), Align::Center, l, &style);
        y += 14.0;
    }
}

/// `#bakeryName`: 8px above `top:10%`, 75% wide, white at 0.8 (glowing on hover).
fn bakery_name(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, css: &Css, f: &Frame) {
    let font = Font::new(Family::Merriweather, 20.0);
    let title = bakery_title(g);
    let (x, w) = (f.r.x + f.r.w * 0.125, f.r.w * 0.75);
    let lines = wrap(&font, &title, w);
    let h = lines.len() as f64 * 20.0 + 8.0;
    let r = PxRect::new(x, f.r.y + (f.r.h * 0.1).floor() - 8.0 - h, w, h);
    gfx::rounded_fill(screen, css, &r, [12.0; 4], 0x66000000);
    let hover = css.hover(state, &r);
    let glow = [Shadow::new(0.0, 0.0, 8.0, 0xffffffff)];
    let style = if hover { TextStyle::new(font, 0xffffffff).shadows(&glow) } else { TextStyle::new(font, 0xccffffff).shadows(SHADOW_SOFT) };
    for (i, l) in lines.iter().enumerate() {
        css::text_in(screen, css, &PxRect::new(x, r.y + 4.0 + i as f64 * 20.0, w, 20.0), Align::Center, l, &style);
    }
    let mut hit = css.hit("bakeryName", &r, 18);
    hit.on_click = Some(HitAction::OpenRenameBakery);
    hit.tooltip = Some(TooltipSource::Static(bakery_tooltip(g)));
    screen.add_hit(hit);
}

/// `#buffs`: `.crate.enabled.buff`s with pie timers, `top:16px; right:0`,
/// scaled by 0.75 from the top-right corner.
fn buffs(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, f: &Frame) {
    let mut list: Vec<_> = g.buffs.values().filter(|b| b.visible).collect();
    if list.is_empty() {
        return;
    }
    list.sort_by_key(|b| b.id);
    let k = 0.75;
    for (i, b) in list.iter().enumerate() {
        // 48px crates with 12px margins (collapsing vertically).
        let r = PxRect::new(f.r.right() - 60.0 * k, f.r.y + 16.0 + (12.0 + 60.0 * i as f64) * k, 48.0 * k, 48.0 * k);
        let hover = css.hover(state, &r);
        crate_box(screen, sprites, css, &r, b.icon, hover, k);
        if b.time >= 0.0 && b.max_time > 0.0 {
            let t = ((1.0 - b.time / b.max_time) * 144.0).rem_euclid(144.0);
            let src = Some([(t % 18.0).floor() * 48.0, (t / 18.0).floor() * 48.0, 48.0, 48.0]);
            let pr = if hover { r.offset(0.0, -k) } else { r };
            gfx::image(screen, sprites, css, "pieFill.png", src, &pr, &BlitOpts { alpha_scale: 0.5, ..Default::default() });
        }
        let mut hit = css.hit(format!("buff-{}", b.name), &r, 19);
        hit.tooltip = Some(TooltipSource::Static(buff_details(b, &fmt_seconds(b.time / g.fps))));
        screen.add_hit(hit);
    }
}

/// The Cursor's `.productLevel` button, bottom-right of the column.
fn level_button(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, f: &Frame) {
    if !g.can_lumps() {
        return;
    }
    let (w, h) = (81.0, 19.0);
    let r = PxRect::new(f.r.right() + 1.0 - w, f.r.bottom() - h, w, h);
    let hover = css.hover(state, &r);
    let z = css.zoom;
    let bg = if hover { 0.5 } else { 0.25 };
    css::paint(screen, css, &PxRect::new(r.x - 1.0, r.y - 1.0, w + 1.0, h + 1.0), &format!("lc-lvl:{hover}"), &BlitOpts::default(), move |x, y, _, _| {
        let (px, py) = ((x as f64 + 0.5) / z - 1.0, (y as f64 + 0.5) / z - 1.0);
        let inside = |px: f64, py: f64| {
            if px < 0.0 || py < 0.0 || px >= w || py >= h {
                return 0.0;
            }
            if px < 4.0 && py < 4.0 {
                return (4.0 - (px - 4.0).hypot(py - 4.0) + 0.5).clamp(0.0, 1.0);
            }
            1.0
        };
        let a = inside(px, py);
        if a <= 0.0 {
            // `-1px -1px 0 rgba(255,255,255,0.25)`.
            let s = inside(px + 1.0, py + 1.0);
            return [255, 255, 255, (64.0 * s).round() as u8];
        }
        // `0 0 1px 1px rgba(0,0,0,0.5) inset` over the background.
        let d = px.min(py).min(w - px).min(h - py);
        let inset = 0.5 * (1.5 - d).clamp(0.0, 1.0);
        let al = inset + bg * (1.0 - inset);
        [0, 0, 0, (255.0 * al * a).round() as u8]
    });
    let outline = [
        Shadow::new(1.0, 1.0, 0.0, 0xff000000),
        Shadow::new(-1.0, 1.0, 0.0, 0xff000000),
        Shadow::new(1.0, -1.0, 0.0, 0xff000000),
        Shadow::new(-1.0, -1.0, 0.0, 0xff000000),
    ];
    let style = TextStyle::new(Font::new(Family::Tahoma, 11.0).bold(), if hover { 0xffffffff } else { 0xffcccccc }).shadows(&outline);
    let label = format!("lvl {}", fmt(g, g.buildings[0].level as f64, 0));
    css::text_in(screen, css, &PxRect::new(r.x + 8.0, r.y + 4.0, 65.0, 11.0), Align::Left, &label, &style);
    let up = BlitOpts { alpha_scale: if hover { 1.0 } else { 0.75 }, ..Default::default() };
    gfx::image(screen, sprites, css, "levelUp.png", None, &PxRect::new(r.right() - 8.0 - 33.0, r.bottom() - 19.0, 33.0, 19.0), &up);
    let mut hit = css.hit("lvlBld-0", &r, 19);
    hit.on_click = Some(HitAction::LevelUpBuilding(0));
    hit.tooltip = Some(TooltipSource::BuildingLevel(0));
    screen.add_hit(hit);
}
