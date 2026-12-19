//! Bakery counter, cookie, animated background and special tabs.

use cookie_engine::data::{DRAGON_AURAS, DRAGON_LEVELS, SANTA_LEVELS};
use cookie_engine::state::{now_ms, Buff, Wrinkler};
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{
    display_width, lerp_color, truncate_text, BlitOpts, HitAction, HitRegion, ScreenBuffer,
    TooltipSource, WheelAction, ATTR_BOLD, ATTR_ITALIC, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{
    bakery_title, fmt, fmt_seconds, get_background_theme, get_loc, get_milk_visual, BgTheme,
    MilkVisual,
};
use crate::ui::menu_style::{
    button, caption, crate_box_real, crate_icon_size, crate_size, dialog_framed, label_left,
    over, ButtonOpts, CLASSIC,
};
use crate::ui::minimal::{amount, fit_amount, meter, pair, BAND, BRASS, CORAL, MINT, SKY};
use crate::ui::state::{PanelRect, UiState};

#[derive(Clone, Copy, Default)]
struct Ray {
    angle: f64,
    falloff: f64,
    glow: f64,
}

// Only the two wave phases animate. The cookie center can move when the
// counter wraps or special tabs appear, even without a terminal resize.
#[derive(Default)]
struct Wallpaper {
    key: Option<(i32, i32, f64, f64, f64, bool, i32, i32, i32)>,
    stripes: Vec<i32>,
    rays: Vec<Ray>,
}

impl Wallpaper {
    fn prepare(&mut self, w: i32, h: i32, cx: f64, cy: f64, aspect: f64, fancy: bool, theme: BgTheme) {
        let key = (w, h, cx, cy, aspect, fancy, theme.base, theme.stripe, theme.vignette);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.stripes.clear();
        self.stripes.extend((0..w).map(|col| {
            let base = if (col / 2) % 2 == 0 { theme.stripe } else { theme.base };
            let edge = (col as f64 / (w - 1).max(1) as f64 * 2.0 - 1.0).abs();
            let strength = edge.powf(2.2) * 0.62;
            if strength > 0.02 { lerp_color(base, theme.vignette, strength) } else { base }
        }));
        self.rays.clear();
        if !fancy {
            return;
        }
        let radius = (w as f64 * 0.68).max(10.0);
        let core = radius * 0.45;
        self.rays.reserve(w as usize * h as usize);
        for row in 0..h {
            let dy = (row as f64 - cy) / aspect;
            for col in 0..w {
                let dx = col as f64 - cx;
                let dist = dx.hypot(dy);
                self.rays.push(if dist < radius {
                    Ray {
                        angle: dy.atan2(dx),
                        falloff: (1.0 - dist / radius).powf(1.5),
                        glow: if dist < core { (1.0 - dist / core) * 0.35 } else { 0.0 },
                    }
                } else {
                    Ray::default()
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_striped_wallpaper_with_rays(
    screen: &mut ScreenBuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bg_theme: BgTheme,
    cookie_cx: f64,
    cookie_cy: f64,
    fancy: bool,
    has_frenzy: bool,
    has_clot: bool,
    wrath: u8,
    now: f64,
) {
    let rot1 = (now / 4200.0) % std::f64::consts::TAU;
    let rot2 = -(now / 6500.0) % std::f64::consts::TAU;
    let ray_color = if has_frenzy {
        0xffe680
    } else if has_clot {
        0xff4d4d
    } else if wrath >= 2 {
        0xff5252
    } else {
        bg_theme.ray
    };

    if w <= 0 || h <= 0 {
        return;
    }
    thread_local! {
        static WALL: std::cell::RefCell<Wallpaper> = Default::default();
    }
    WALL.with_borrow_mut(|wall| {
        wall.prepare(w, h, cookie_cx - x as f64, cookie_cy - y as f64, screen.cell_aspect(), fancy, bg_theme);
        let mult = if has_frenzy { 1.45 } else { 1.0 };
        let mut rays = wall.rays.iter();
        for row in y..y + h {
            for (col, &base) in (x..x + w).zip(&wall.stripes) {
                let mut bg = base;
                if let Some(ray) = rays.next().filter(|r| r.falloff > 0.0) {
                    let wave1 = (ray.angle * 8.0 + rot1).sin().max(0.0).powi(3);
                    let wave2 = (ray.angle * 12.0 + rot2).sin().max(0.0).powi(4) * 0.65;
                    let intensity = ((wave1 * 0.28 + wave2 * 0.20 + ray.glow) * ray.falloff * mult).min(0.68);
                    if intensity > 0.03 {
                        bg = lerp_color(base, ray_color, intensity);
                    }
                }
                screen.set_cell(col, row, ' ', THEME.text, Some(bg), 0);
            }
        }
    });
}

fn paint_cookie_shower(
    screen: &mut ScreenBuffer,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    milk_top_y: i32,
) {
    if !g.prefs.not_scary && g.elder_wrath >= 2 {
        return;
    }
    let count = if g.cookies_ps >= 1000.0 {
        16
    } else if g.cookies_ps >= 500.0 {
        10
    } else if g.cookies_ps >= 50.0 {
        6
    } else if g.cookies_ps > 0.0 {
        3
    } else {
        0
    };
    if count == 0 || w <= 4 {
        return;
    }
    let span_y = (milk_top_y - y - 5).max(1) as f64;
    for i in 0..count {
        let col = x + ((i * 19 + 5) % (w - 3).max(1));
        let t = g.t as f64 / (4.0 + (i % 4) as f64) + (i * 7) as f64;
        let row = (y + 4) as f64 + (t % span_y);
        let img = if g.season == "fools" {
            "smallDollars.png"
        } else {
            "smallCookies.png"
        };
        if let Some(crumb) =
            sprites.get_sprite(img, (i as usize % 8) * 64, 0, 64, 64, 2.0, 1.0)
        {
            let opts = BlitOpts {
                alpha_scale: if i % 3 == 0 { 0.8 } else { 0.52 },
                ..Default::default()
            };
            screen.blit_sprite(&crumb, col as f64, row, &opts);
        }
    }
}

fn paint_dual_layer_milk(
    screen: &mut ScreenBuffer,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    milk: MilkVisual,
    height: f64,
) {
    // Keep a single raster size while the surface rises through fractional rows.
    let tile_size = (rect.h as f64 * 0.50 + 2.0).ceil().max(24.0);
    let tw_cells = ((tile_size / screen.cell_aspect()).round() as i32).max(24);
    let Some(tile) = sprites.get_full_sprite(milk.pic, tw_cells as f64, tile_size) else {
        let rows = height.round() as i32;
        screen.fill_rect(
            rect.x,
            rect.y + rect.h - rows,
            rect.w,
            rows,
            ' ',
            milk.color,
            Some(milk.color),
            0,
        );
        return;
    };
    // REAL `main.js:15814-15821`: single crisp scrolling milk wave at 0.95 alpha!
    // Step in exact integer pixels (pixel mode) or cells (half-block) so adjacent
    // tiles abut seamlessly with zero 1px gap and zero 1px double-blended overlap.
    let time = g.t as f64 * 0.125;
    let top = (rect.y + rect.h) as f64 - height + 0.15 * (time / 3.0).sin();
    let opts = BlitOpts {
        alpha_scale: 0.95,
        ..Default::default()
    };
    if let Some(cw) = screen.pixels.as_ref().map(|p| p.cw) {
        let cw_i = cw.max(1) as i32;
        let bw = tw_cells * cw_i;
        let rem_px = ((time * cw_i as f64).floor() as i32).rem_euclid(bw);
        let end_px = (rect.x + rect.w) * cw_i;
        let mut ox = rect.x * cw_i + rem_px - bw;
        while ox < end_px {
            screen.blit_sprite(&tile, ox as f64 / cw_i as f64, top, &opts);
            ox += bw;
        }
    } else {
        let rem_cells = (time.floor() as i32).rem_euclid(tw_cells);
        let mut dx = rect.x + rem_cells - tw_cells;
        while dx < rect.x + rect.w {
            screen.blit_sprite(&tile, dx as f64, top, &opts);
            dx += tw_cells;
        }
    }
}

pub struct CursorPose {
    pub ring: usize,
    pub angle: f64,
    pub distance: f64,
    pub poke: f64,
}

pub fn cursor_pose(i: usize, tick: u64, fancy: bool) -> CursorPose {
    let ring = i / 50;
    let phase = ((i + ring * 12) % 25) as f64 * std::f64::consts::TAU / 25.0;
    let wave = if fancy {
        (tick as f64 * 0.025 + phase).sin()
    } else {
        0.0
    };
    let poke = if wave > 0.997 {
        6.0
    } else if wave > 0.994 {
        2.0
    } else {
        0.0
    };
    let breath = if fancy {
        ((ring as f64 + tick as f64 * 0.01) * std::f64::consts::FRAC_PI_2).sin() * 4.0
    } else {
        0.0
    };
    let angle = (((i % 50) as f64 + 1.5 + ring as f64 / 2.0) * 7.2
        - if fancy { tick as f64 * 0.1 } else { 0.0 })
        * std::f64::consts::PI
        / 180.0;
    CursorPose {
        ring,
        angle,
        distance: 140.0 + ring as f64 * 16.0 + breath - poke,
        poke,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hands(
    screen: &mut ScreenBuffer,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: f64,
    cy: f64,
    diameter: f64,
    area_top: i32,
    bottom: i32,
    w: i32,
) {
    let hd = screen.pixels.is_some();
    let scale = diameter / 256.0;
    let side = if hd {
        ((32.0 * scale * 2.0).round() / 2.0).max(1.5)
    } else {
        4.0
    };
    let step = if hd {
        1usize
    } else {
        ((50.0 * 3.8 / (std::f64::consts::TAU * 140.0 * scale).max(1.0)).ceil() as usize).max(2)
    };
    let ratio = screen.cell_aspect();
    // Tall panes can show the top and bottom arcs even when the sides are clipped.
    let radius = (w as f64 * 0.5).max((cy - area_top as f64).max(bottom as f64 - cy) / ratio);
    let max_rings = if hd {
        (((radius / scale - 124.0) / 16.0).ceil() as usize).clamp(1, 14)
    } else {
        2
    };
    let amount = (g.buildings[0].amount as usize).min(max_rings * 50);
    let has_dragon_buff =
        g.has_buff("Dragonflight").is_some() || g.has_buff("Dragon Harvest").is_some();

    screen.push_clip(0, area_top, w, (bottom - area_top).max(0));
    for i in 0..amount {
        if (i % 50) % step != 0 || (!hd && i % 50 > 50 - step) {
            continue;
        }
        let pose = cursor_pose(i, g.t, g.prefs.fancy);
        let radius = if hd {
            pose.distance * scale
        } else {
            diameter / 2.0
                + 2.0
                + pose.ring as f64 * 3.4
                + (pose.distance - 140.0 - pose.ring as f64 * 16.0) * 0.19
        };
        let px = cx + pose.angle.cos() * 16.0 * scale - pose.angle.sin() * radius - side / 2.0;
        let py = cy
            + (pose.angle.sin() * 16.0 * scale + pose.angle.cos() * radius - side / 2.0) * ratio;
        if px >= w as f64 || px + side <= 0.0 || py >= bottom as f64 || py + side * ratio <= area_top as f64 {
            continue;
        }
        if let Some(hand) =
            sprites.get_rotated_sprite("cursor.png", 0, 0, 32, 32, side, side * ratio, pose.angle)
        {
            let opts = BlitOpts {
                brightness: if hd { 1.0 } else { 1.35 },
                alpha_scale: if has_dragon_buff { 0.25 } else { 1.0 },
                ..Default::default()
            };
            screen.blit_sprite(&hand, px, py, &opts);
        }
    }
    screen.pop_clip();
}

pub(crate) fn bakery_tooltip(g: &GameState) -> String {
    format!(
        "<div class=\"name\">{}</div><div class=\"line\"></div>Click to rename your bakery.",
        bakery_title(g)
    )
}

fn add_bakery_hit(screen: &mut ScreenBuffer, g: &GameState, x: i32, y: i32, w: i32) {
    let mut hit = HitRegion::new("bakeryName", x, y, w, 1, 18);
    hit.on_click = Some(HitAction::OpenRenameBakery);
    hit.tooltip = Some(TooltipSource::Static(bakery_tooltip(g)));
    screen.add_hit(hit);
}

fn add_cookie_hit(screen: &mut ScreenBuffer, mut hit: HitRegion) {
    hit.on_click = Some(HitAction::ClickBigCookie);
    hit.on_wheel = Some(WheelAction::BigCookieTriggerFinger);
    screen.add_hit(hit);
}

pub(crate) fn wrinkler_tooltip(g: &GameState, wr: &Wrinkler) -> String {
    let title = if wr.kind == 1 { "Shiny Wrinkler" } else { "Wrinkler" };
    let sucked_line = if g.has("Eye of the wrinkler") || g.sesame {
        format!("<br>Swallowed: <b>{}</b> cookies", fmt(g, wr.sucked, 0))
    } else {
        "<br>Withers 5% CpS — bursts for <b>&gt;110%</b> cookies when popped!".to_string()
    };
    format!(
        "<div class=\"name\">{title} #{}</div><div class=\"line\"></div>HP: <b>{:.1}</b>{sucked_line}<br><small>Click repeatedly to pop!</small>",
        wr.id + 1,
        wr.hp
    )
}

fn add_wrinkler_hit(screen: &mut ScreenBuffer, g: &GameState, wr: &Wrinkler, rect: PanelRect) {
    let mut hit = HitRegion::new(format!("wrinkler-{}", wr.id), rect.x, rect.y, rect.w, rect.h, 24);
    hit.on_click = Some(HitAction::ClickWrinkler(wr.id));
    hit.tooltip = Some(TooltipSource::Static(wrinkler_tooltip(g, wr)));
    screen.add_hit(hit);
}

pub(crate) fn special_tab_tooltip(g: &GameState, tab: &str) -> String {
    if tab == "dragon" {
        let dname = DRAGON_LEVELS[g.dragon_level.min(DRAGON_LEVELS.len() - 1)].name;
        format!("<div class=\"name\">{dname}</div><div class=\"line\"></div>Click to manage Krumblor, pet, train, and set Dragon Auras.")
    } else {
        let sname = SANTA_LEVELS[g.santa_level.min(SANTA_LEVELS.len() - 1)];
        format!("<div class=\"name\">{sname}</div><div class=\"line\"></div>Click to evolve Santa and unlock festive upgrades.")
    }
}

fn add_tab_hit(screen: &mut ScreenBuffer, g: &GameState, tab: &str, rect: PanelRect) {
    let mut hit = HitRegion::new(format!("specialTab-{tab}"), rect.x, rect.y, rect.w, rect.h, 28);
    hit.on_click = Some(HitAction::ToggleSpecialTab(tab.to_string()));
    hit.tooltip = Some(TooltipSource::Static(special_tab_tooltip(g, tab)));
    screen.add_hit(hit);
}

fn buff_name(buff: &Buff) -> &str {
    if buff.dname.is_empty() { &buff.name } else { &buff.dname }
}

fn harmful_buff(buff: &Buff) -> bool {
    buff.aura == 2
        || matches!(
            buff.name.as_str(),
            "Clot" | "Cursed finger" | "Ruin" | "Haggler's misery" | "Nasty goblins" | "Magic inept"
        )
        || buff.mult_cps.is_some_and(|m| m < 1.0)
}

pub(crate) fn buff_details(buff: &Buff, time: &str) -> String {
    format!(
        "<div class=\"name\">{}</div><div class=\"line\"></div>{}<br><small>{time} remaining</small>",
        buff_name(buff), buff.desc
    )
}

fn render_minimal_buffs(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, area: PanelRect) {
    let PanelRect { x, y, w, h } = area;
    if w <= 0 || h <= 0 {
        return;
    }
    let mut buffs = g.buffs.values().filter(|b| b.visible).peekable();
    let mut row = y;
    while let Some(buff) = buffs.next() {
        if row >= y + h {
            break;
        }
        let time = fmt_seconds(buff.time / g.fps);
        let mut details = buff_details(buff, &time);
        if over(state, x, row, w, 1) {
            screen.fill_rect(x, row, w, 1, ' ', THEME.text, Some(THEME.bg_hover), 0);
        }
        let mut hit = HitRegion::new(format!("buff-{}", buff.name), x, row, w, 1, 19);
        if row == y + h - 1 && buffs.peek().is_some() {
            // Keep every description and remaining time accessible on a crowded panel.
            let mut count = 1;
            for extra in buffs.by_ref() {
                details.push_str("<br>");
                details.push_str(&buff_details(extra, &fmt_seconds(extra.time / g.fps)));
                count += 1;
            }
            screen.draw_centered(x, row, w, &format!("+{count} more effects"), THEME.cyan, None, 0);
        } else {
            let fg = if harmful_buff(buff) { CORAL } else { MINT };
            let remaining = buff.time / buff.max_time.max(1.0);
            let name_w = (w - time.len() as i32 - 1).max(0);
            let bar = (name_w - display_width(buff_name(buff)) as i32 - 2).clamp(0, 8);
            let used = screen.draw_text(x, row, buff_name(buff), fg, None, ATTR_BOLD, name_w as usize);
            if bar >= 3 { meter(screen, x + used as i32 + 1, row, bar, remaining, fg); }
            screen.draw_right(x, row, w, &time, THEME.text, None, 0);
        }
        hit.tooltip = Some(TooltipSource::Static(details));
        screen.add_hit(hit);
        row += 1;
    }
}

// A stamped biscuit in terminal cells. Each row has two ink samples; no atlas,
// image protocol or glyph rasterizer is needed, even when the panel resizes.
fn biscuit_ink(u: i32, v: i32, hot: bool, base: i32) -> i32 {
    let d = u * u + v * v;
    if d > 1024 { return base; }
    if d > 925 { return if u + v > 0 { 0x91512e } else { 0xffdc91 }; }
    if d > 770 { return if u + v > 0 { 0xb96b35 } else { 0xf4aa51 }; }
    const CHIPS: [(i32, i32, i32); 10] = [
        (-9, -19, 18), (10, -17, 12), (21, -5, 15), (-21, -5, 13),
        (-5, -5, 23), (8, 4, 17), (-16, 11, 20), (-3, 20, 12),
        (15, 15, 15), (1, -24, 5),
    ];
    for (cx, cy, size) in CHIPS {
        let (dx, dy) = (u - cx, v - cy);
        if dx * dx + dy * dy <= size {
            return if dx + dy < -2 { 0x884828 } else { 0x542b24 };
        }
    }
    match u + v {
        -64..=-18 => if hot { 0xffe5a4 } else { 0xffce7b },
        -17..=15 => if hot { 0xffc369 } else { 0xefa54e },
        _ => if hot { 0xf5a545 } else { 0xd88740 },
    }
}

fn draw_biscuit(screen: &mut ScreenBuffer, g: &GameState, area: PanelRect, hot: bool, pressed: bool) {
    let PanelRect { x, y, w, h } = area;
    let diameter = ((h as f64 / screen.cell_aspect()).round() as i32).min(w);
    let inset = i32::from(g.prefs.wobbly && pressed && h >= 6);
    let cols = diameter - inset * 2;
    let rows = h - inset;
    let left = x + (w - cols) / 2;
    let top = y + inset;
    for row in 0..rows {
        let v = (4 * row + 1 - 2 * rows) * 16 / rows;
        let v2 = (4 * row + 3 - 2 * rows) * 16 / rows;
        for col in 0..cols {
            let u = (2 * col + 1 - cols) * 32 / cols;
            let upper = biscuit_ink(u, v, hot, THEME.bg_deep);
            let lower = biscuit_ink(u, v2, hot, THEME.bg_deep);
            if upper != THEME.bg_deep || lower != THEME.bg_deep {
                screen.set_cell(left + col, top + row, '▀', upper, Some(lower), 0);
            }
        }
    }
    if w - cols < 4 { return; }
    let cursors = if g.prefs.cursors { g.buildings[0].amount as usize } else { 0 };
    let phase = if g.prefs.fancy { (g.t / 18) as usize } else { 0 };
    // Dots of flour turn into inward-facing cursor marks as the bakery grows.
    for i in 0..(h / 2).min(5) {
        for side in 0..2 {
            let k = (i * 2 + side) as usize;
            let dx = if i == 0 || i * 2 + 3 >= h { 1 } else { 0 };
            let sx = if side == 0 { left - 2 + dx } else { left + cols + 1 - dx };
            let sy = y + i * 2 + side;
            let (ch, ink) = if k < cursors {
                (if side == 0 { '›' } else { '‹' }, if (k + phase) % 5 == 0 { THEME.text } else { SKY })
            } else if (k + phase) % 5 == 0 || pressed {
                ('+', BRASS)
            } else {
                ('·', THEME.border_bright)
            };
            screen.set_cell(sx, sy, ch, ink, None, ATTR_BOLD);
        }
    }
}

fn render_minimal_bakery(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, rect: PanelRect, now: f64) {
    let pad = i32::from(rect.w >= 12);
    let (x, y, w, h) = (rect.x + pad, rect.y, (rect.w - pad * 2).max(1), rect.h);
    let bottom = y + h;
    let hover = over(state, rect.x, y, rect.w, 1);
    let bg = if hover { THEME.bg_hover } else { BAND };
    screen.fill_rect(rect.x, y, rect.w, 1, ' ', BRASS, Some(bg), 0);
    screen.draw_centered(x, y, w, &bakery_title(g), BRASS, None, ATTR_BOLD);
    add_bakery_hit(screen, g, rect.x, y, rect.w);

    let counter_y = y + if h >= 22 { 2 } else { 1 };
    let unit = if g.cookies == 1.0 { "cookie" } else { "cookies" };
    let value = amount(g, g.cookies, 0, (w - unit.len() as i32 - 1).max(7));
    let count = if value.len() + unit.len() < w as usize { format!("{value} {unit}") } else { value };
    let cps = amount(g, g.cookies_ps * (1.0 - g.cps_sucked), 1, (w - 4).max(5));
    let rate_color = if g.cps_sucked > 0.0 { CORAL } else { SKY };
    screen.draw_centered(x, counter_y, w, &count, THEME.text_bright, None, ATTR_BOLD);
    screen.draw_centered(x, counter_y + 1, w, &format!("{cps} CpS"), rate_color, None, 0);

    // Pack persistent controls from the bottom up before sizing the click target.
    let start = (counter_y + 2).min((bottom - 2).max(y));
    let mut end = (bottom - 3).max(start + 1);
    if !g.special_tabs.is_empty() && end > start + 1 {
        end -= 1;
        let n = g.special_tabs.len() as i32;
        for (i, tab) in g.special_tabs.iter().enumerate() {
            let left = x + (w + 1) * i as i32 / n;
            let width = (x + (w + 1) * (i as i32 + 1) / n - left - 1).max(1);
            let label = if tab == "dragon" {
                format!("Dragon L{}", g.dragon_level)
            } else {
                format!("Santa L{}", g.santa_level)
            };
            let hover = over(state, left, end, width, 1);
            let bg = if hover { THEME.bg_hover } else { BAND };
            let fg = if g.special_tab == *tab { BRASS } else { SKY };
            screen.fill_rect(left, end, width, 1, ' ', fg, Some(bg), 0);
            screen.draw_centered(left, end, width, &label, fg, None, ATTR_BOLD);
            add_tab_hit(screen, g, tab, PanelRect { x: left, y: end, w: width, h: 1 });
        }
    }

    let count = g.wrinklers.iter().filter(|wr| wr.phase != 0).count();
    if count > 0 {
        // Fixed slots keep the next wrinkler from moving under a repeated click.
        let cols = (w / 3).max(1);
        let needed = 1 + (g.wrinklers.len() as i32 + cols - 1) / cols;
        if end - needed > start {
            end -= needed;
            screen.draw_text(x, end, &format!("Wrinklers: {count}"), THEME.text_muted, None, 0, w as usize);
            for wr in g.wrinklers.iter().filter(|wr| wr.phase != 0) {
                let wx = x + wr.id as i32 % cols * 3;
                let wy = end + 1 + wr.id as i32 / cols;
                let hover = over(state, wx, wy, 3, 1);
                let bg = if hover { THEME.bg_hover } else { THEME.bg_panel };
                let fg = if wr.hurt > 0.15 { THEME.red } else if wr.kind == 1 { THEME.gold } else { THEME.text };
                let marker = if wr.kind == 1 { '*' } else { 'W' };
                screen.draw_text(wx, wy, &format!("{marker}{:<2}", wr.id + 1), fg, Some(bg), ATTR_BOLD, 3);
                add_wrinkler_hit(screen, g, wr, PanelRect { x: wx, y: wy, w: 3, h: 1 });
            }
        }
    }
    let effects = (g.buffs.values().filter(|b| b.visible).count() as i32).min((end - start - 3).max(0));
    let room = end - start - effects;
    let captions = if room >= 2 { 2 } else { 1 };
    let margin = i32::from(room >= 9) * 2;
    let art_h = (room - captions - margin).min(((w - 4) as f64 * screen.cell_aspect()).round() as i32).min(15);
    let art_h = if art_h >= 3 { art_h } else { 0 };
    let bake_y = start + (room - captions - art_h) / 2;
    let hover = over(state, x, bake_y, w, art_h + captions);
    let pressed = (hover && state.mouse.down) || now - state.last_cookie_click_ms < 150.0;
    if art_h > 0 {
        draw_biscuit(screen, g, PanelRect { x, y: bake_y, w, h: art_h }, hover, pressed);
    }
    let label = if w >= 16 { "Bake  [Space]" } else if w >= 10 { "Bake Space" } else { "Bake" };
    let bw = w.min(label.len() as i32 + 4);
    let bx = x + (w - bw) / 2;
    let by = bake_y + art_h;
    let bg = if pressed { MINT } else if hover { 0xffdf9b } else { BRASS };
    screen.fill_rect(bx, by, bw, 1, ' ', THEME.bg_deep, Some(bg), 0);
    screen.draw_centered(bx, by, bw, label, THEME.bg_deep, None, ATTR_BOLD);
    if captions == 2 {
        if let Some(click) = state.click_particles.last() {
            screen.draw_centered(x, by + 1, w, &click.text, MINT, None, ATTR_BOLD);
        } else {
            let suffix = if w >= 16 { " per click" } else { "/tap" };
            let gain = amount(g, g.computed_mouse_cps, 1, w - suffix.len() as i32 - 1);
            screen.draw_centered(x, by + 1, w, &format!("+{gain}{suffix}"), THEME.text_muted, None, 0);
        }
    }
    add_cookie_hit(screen, HitRegion::new("bigCookie", x, bake_y, w, art_h + captions, 14));
    render_minimal_buffs(screen, state, g, PanelRect { x, y: end - effects, w, h: effects });

    let milk = get_milk_visual(g);
    let ink = lerp_color(milk.color, THEME.text_bright, 0.38);
    if bottom - 3 >= end {
        let fy = bottom - 3;
        if g.prefs.milk && g.milk_progress > 0.0 {
            let tint = lerp_color(THEME.bg_deep, milk.color, 0.16);
            screen.fill_rect(rect.x, fy, rect.w, 2, ' ', ink, Some(tint), 0);
            if effects == 0 && count == 0 && g.special_tabs.is_empty() && fy > by + captions {
                let phase = if g.prefs.fancy { (g.t / 12) as i32 } else { 0 };
                for i in 0..rect.w {
                    let ch = if (i + phase) % 8 < 4 { '▄' } else { ' ' };
                    screen.set_cell(rect.x + i, fy - 1, ch, tint, None, 0);
                }
            }
        }
        pair(screen, x, fy, w, milk.name, &format!("{:.0}%", g.milk_progress * 100.0), ink);
    }
    if bottom - 2 >= end {
        pair(screen, x, bottom - 2, w, "Cursors", &g.buildings[0].amount.to_string(), SKY);
    }
}

pub(crate) fn pad_million_cookies(mut s: String, cookies: f64, raw_format: bool) -> String {
    if cookies >= 1_000_000.0 && !raw_format {
        if let Some(space_pos) = s.find(' ') {
            let add = match s.find('.') {
                None => ".000",
                Some(dot_pos) if space_pos.saturating_sub(dot_pos) == 2 => "00",
                Some(dot_pos) if space_pos.saturating_sub(dot_pos) == 3 => "0",
                _ => "",
            };
            if !add.is_empty() {
                s.insert_str(space_pos, add);
            }
        }
    }
    s
}

pub(crate) fn dragon_aura_tooltip(aura: &cookie_engine::data::DragonAuraDef, slot: usize) -> String {
    format!(
        "<div class=\"name\">{}</div><div class=\"line\"></div>{}<br><small>Click to change {} Dragon Aura.</small>",
        aura.name,
        aura.desc,
        if slot == 0 { "primary" } else { "secondary" }
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_dragon_aura_slot(
    screen: &mut ScreenBuffer,
    state: &UiState,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    aura: &cookie_engine::data::DragonAuraDef,
    slot: usize,
    fg_accent: i32,
) {
    let minimal = screen.minimal;
    let id = if slot == 0 { "dragonAura1" } else { "dragonAura2" };
    let tip = TooltipSource::Static(dragon_aura_tooltip(aura, slot));
    if !minimal && screen.pixels.is_some() && w >= 8 {
        let hover = over(state, x, y, w, 2);
        let cw_box = 4;
        let ch_box = 2;
        crate_box_real(screen, sprites, x, y, cw_box, ch_box, true, hover, false);
        let (iw, ih) = crate_icon_size(screen, cw_box, ch_box);
        if let Some(sp) = sprites.get_icon(aura.pic, iw, ih) {
            screen.blit_sprite(
                &sp,
                x as f64 + (cw_box as f64 - iw) * 0.5,
                y as f64 + (ch_box as f64 - ih) * 0.5,
                &BlitOpts {
                    brightness: if hover { 1.15 } else { 1.0 },
                    ..Default::default()
                },
            );
        }
        let label_x = (x + cw_box) as f64 + 0.5;
        let label_w = (w - cw_box) as f64 - 0.5;
        let sub = if slot == 0 { "Primary aura" } else { "Secondary aura" };
        label_left(
            screen,
            label_x,
            y as f64,
            label_w,
            aura.name,
            if hover { 0xffffff } else { fg_accent },
            0.88,
            1.0,
            false,
            true,
        );
        label_left(
            screen,
            label_x,
            (y + 1) as f64,
            label_w,
            sub,
            0x999999,
            0.76,
            0.85,
            false,
            false,
        );
        let mut hit = HitRegion::new(id, x, y, w, 2, 62);
        hit.on_click = Some(HitAction::SelectDragonAura(slot));
        hit.tooltip = Some(tip);
        screen.add_hit(hit);
    } else {
        button(
            screen,
            state,
            x,
            y,
            w,
            &format!("{} {}", if minimal { if slot == 0 { "1:" } else { "2:" } } else { "*" }, aura.name),
            ButtonOpts {
                id: id.to_string(),
                z: 62,
                fg: Some(fg_accent),
                on_click: Some(HitAction::SelectDragonAura(slot)),
                tooltip: Some(tip),
                ..Default::default()
            },
        );
    }
}

fn render_full_bakery(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    now: f64,
) -> bool {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let mouse = state.mouse;

    let bg_theme = get_background_theme(g);
    let milk_vis = get_milk_visual(g);
    let good_buff = g.buffs.values().any(|b| b.aura == 1);
    let bad_buff = !good_buff && g.buffs.values().any(|b| b.aura == 2);
    let intro = if g.reincarnate_timer > 0 && g.reincarnate_duration > 0 {
        g.reincarnate_timer as f64 / g.reincarnate_duration as f64
    } else {
        1.0
    };

    let has_special_tabs = !g.special_tabs.is_empty();
    let pixel_mode = screen.pixels.is_some();
    let (cw, ch) = screen.pixels.as_ref()
        .map_or((1.0, 1.0 / screen.cell_aspect()), |p| (p.cw as f64, p.ch as f64));
    let (tab_w, tab_h) = crate_size(screen);
    let tall = h >= 36;
    let name_y = y + if tall { (h / 14).min(6) } else { 0 };
    let counter_y = name_y + if tall && pixel_mode { 2 } else { 1 };
    // Pad before fitting: otherwise a trailing zero moves the centered
    // caption and can even switch between one and two lines every tick.
    let value = pad_million_cookies(fmt(g, g.cookies, 0), g.cookies, g.prefs.format);
    let value = if pixel_mode { value } else { fit_amount(value, g.cookies, w - 2) };
    let unit = if (g.cookies - 1.0).abs() < 1e-9 { "cookie" } else { "cookies" };
    let counter = if g.loc.is_en {
        format!("{value} {unit}")
    } else {
        strip_html(&g.loc.plural("%1 cookie", g.cookies, &value))
    };
    let count_width = (w - 2).max(0) as usize;
    let wrap_count = tall && display_width(&counter) > if pixel_mode { count_width * 3 / 4 } else { count_width };
    let line_step = if tall && pixel_mode { 1.5 } else { 1.0 };
    let count_rows = (line_step * if wrap_count { 2.0_f64 } else { 1.0 }).ceil() as i32;
    let counter_end = counter_y + count_rows + 1;
    let buff_y = if tall { y } else { counter_end };
    let cookie_area_top = if !tall && g.buffs.values().any(|b| b.visible) {
        buff_y + 2
    } else {
        counter_end + 1
    };
    let bottom_reserved = if has_special_tabs { tab_h + 1 } else { 2 }.min((h / 3).max(1));
    let cookie_area_h = (y + h - bottom_reserved - cookie_area_top).max(2);
    let resting = (((w - 1).clamp(4, 32) as f64) * cw)
        .min((cookie_area_h as f64) * ch * 0.82)
        .max(cw.min(ch) * 2.0);
    let base_w = (resting / cw).round().max(2.0) as i32;
    let cookie_cx = x as f64 + w as f64 / 2.0;
    let half_h = resting / ch / 2.0;
    let cy_lo = cookie_area_top as f64 + half_h;
    let cy_hi = (y + h - bottom_reserved) as f64 - half_h;
    let cookie_cy = if cy_lo <= cy_hi {
        (y as f64 + h as f64 * 0.40).clamp(cy_lo, cy_hi)
    } else {
        (y as f64 + h as f64 * 0.50).max(y as f64 + 2.0)
    };

    if pixel_mode {
        // 1. REAL Cookie Clicker background (`main.js:15296`: bgBlue.jpg / grandmas1..3.jpg / chosen bg)
        let bg_file = format!("{}.jpg", bg_theme.pic);
        screen.draw_tiled_bg(sprites, &bg_file, x, y, w, h, 0, 0, 0.0, None);

        // 2. REAL `#sectionLeft .blackGradient` + `.blackFiller` (`style.css:692-709`)
        let grad_top = y as f64 + (h as f64 * 0.34);
        let grad_h = (h as f64 * 0.66).max(2.0);
        screen.draw_stretched_tex(
            sprites,
            "blackGradient.png",
            x as f64,
            grad_top,
            w as f64,
            grad_h,
            &BlitOpts::default(),
        );

        // 3. REAL falling cookie rain + Christmas snow + Valentine hearts (`main.js:15331-15371`)
        if g.prefs.particles {
            let show_rain = (g.elder_wrath == 0 && (g.elder_wrath_d <= 1.5 || g.elder_wrath_d == 0.0))
                || g.prefs.not_scary;
            let rain_pic = if !show_rain {
                ""
            } else if g.cookies_ps >= 1000.0 {
                "cookieShower3.png"
            } else if g.cookies_ps >= 500.0 {
                "cookieShower2.png"
            } else if g.cookies_ps >= 50.0 {
                "cookieShower1.png"
            } else {
                ""
            };
            if !rain_pic.is_empty() {
                let fade = if !g.prefs.not_scary && g.elder_wrath_d >= 1.0 {
                    (1.0 - (g.elder_wrath_d.min(1.5) - 1.0) / 0.5).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if fade > 0.02 {
                    let scroll_y = ((g.t as i32) * 2) % 512;
                    screen.draw_tiled_overlay(
                        sprites,
                        rain_pic,
                        x,
                        y,
                        w,
                        h,
                        0,
                        scroll_y,
                        &BlitOpts {
                            // Keep the tiled layer behind the moving foreground particles.
                            alpha_scale: 0.24 * fade,
                            ..Default::default()
                        },
                    );
                }
            }
            if g.season == "christmas" {
                let scroll_y = (((g.t as f64) * 2.5) as i32) % 512;
                screen.draw_tiled_overlay(
                    sprites,
                    "snow2.jpg",
                    x,
                    y,
                    w,
                    h,
                    0,
                    scroll_y,
                    &BlitOpts {
                        alpha_scale: 0.38,
                        additive: true,
                        ..Default::default()
                    },
                );
            } else if g.season == "valentines" {
                let scroll_y = (((g.t as f64) * 2.5) as i32) % 512;
                screen.draw_tiled_overlay(
                    sprites,
                    "heartStorm.png",
                    x,
                    y,
                    w,
                    h,
                    0,
                    scroll_y,
                    &BlitOpts::default(),
                );
            }

            // Ambient falling z=0 cookies / Business Day falling dollars (`main.js:5921-5990, 16307`).
            // Use full `splitmix64` avalanche mixing so consecutive `spawn_t` ticks disperse uniformly
            // across the full panel width instead of stepping in a diagonal line!
            if g.cookies_ps > 0.0 && w > 4 && h > 4 {
                let splitmix64 = |mut z: u64| -> u64 {
                    z = z.wrapping_add(0x9e3779b97f4a7c15);
                    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
                    z ^ (z >> 31)
                };
                let interval = (g.fps / g.cookies_ps.min(10.0)).ceil().max(3.0) as u64;
                let life_ticks = 60u64;
                let first_spawn = g.t.saturating_sub(life_ticks);
                let mut spawn_t = (first_spawn / interval) * interval;
                if spawn_t < first_spawn {
                    spawn_t += interval;
                }
                let is_fools = g.season == "fools";
                let is_orteil = g.bakery_name.eq_ignore_ascii_case("ortiel");
                // Collect `[10, 0]` + owned `Pool::Cookie` upgrade icons (`main.js:5979-5985`)
                let cookie_icons = if !is_fools && !is_orteil {
                    crate::ui::helpers::cookie_icons(g, &mut state.cookie_icons)
                } else {
                    &[]
                };
                while spawn_t <= g.t {
                    let age = (g.t - spawn_t) as f64;
                    let opacity = (1.0 - age / life_ticks as f64).clamp(0.0, 1.0);
                    if opacity > 0.04 {
                        let h1 = splitmix64(spawn_t);
                        let h2 = splitmix64(spawn_t ^ 0x517cc1b727220a95);
                        let frac_x = ((h1 >> 11) as f64) / ((1u64 << 53) as f64);
                        let accel = 0.20 + 0.10 * (((h2 >> 11) as f64) / ((1u64 << 53) as f64));
                        let px = x as f64 + frac_x * (w as f64);
                        // `main.js:5928, 5962`: starts at `y = -64px`, `yd += 0.2..0.3` per tick.
                        let py = y as f64 + (-32.0 + 0.5 * accel * age * age) / ch;
                        if py < (y + h) as f64 {
                            let sz_h = (48.0 / ch).clamp(1.2, 2.6);
                            let sz_w = sz_h * (ch / cw);
                            let rot = (((h2 & 0xffff) as f64) / 65535.0) * std::f64::consts::TAU;
                            let sp = if is_fools {
                                sprites.get_rotated_sprite(
                                    "smallDollars.png",
                                    ((h1 & 7) as usize) * 64,
                                    0,
                                    64,
                                    64,
                                    sz_w,
                                    sz_h,
                                    rot,
                                )
                            } else {
                                let icon_pos = if is_orteil || (h1 % 10_000 == 0) {
                                    [17u16, 5]
                                } else {
                                    cookie_icons[(h2 as usize) % cookie_icons.len()]
                                };
                                sprites.get_rotated_sprite(
                                    "icons.png",
                                    icon_pos[0] as usize * 48,
                                    icon_pos[1] as usize * 48,
                                    48,
                                    48,
                                    sz_w,
                                    sz_h,
                                    rot,
                                )
                            };
                            if let Some(sp) = sp {
                                screen.blit_sprite(
                                    &sp,
                                    px - sz_w * 0.5,
                                    py - sz_h * 0.5,
                                    &BlitOpts {
                                        alpha_scale: opacity,
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                    }
                    spawn_t += interval;
                }
            }
        }

        // 4. REAL dual counter-rotating `shine.png` / `shineGold.png` / `shineRed.png` (`main.js:15375-15397, 15477-15484`)
        let shine_px = resting * 1.95;
        let shine_w = shine_px / cw;
        let shine_h = shine_px / ch;
        if g.prefs.particles {
            let shine_pic = if good_buff {
                "shineGold.png"
            } else if bad_buff {
                "shineRed.png"
            } else {
                "shine.png"
            };
            let rot = ((g.t as f64 * 0.5) % 360.0).to_radians();
            let alpha_mult = if !good_buff
                && !bad_buff
                && g.ascension_mode != 1
                && (g.bg_type == 2 || g.bg_type == 4)
            {
                0.5
            } else {
                1.0
            };
            let add_shine = good_buff && g.prefs.fancy;
            screen.draw_rotated_tex(
                sprites,
                shine_pic,
                cookie_cx - shine_w * 0.5,
                cookie_cy - shine_h * 0.5,
                shine_w,
                shine_h,
                rot,
                &BlitOpts {
                    alpha_scale: 0.5 * alpha_mult,
                    additive: add_shine,
                    ..Default::default()
                },
            );
            screen.draw_rotated_tex(
                sprites,
                shine_pic,
                cookie_cx - shine_w * 0.5,
                cookie_cy - shine_h * 0.5,
                shine_w,
                shine_h,
                -rot,
                &BlitOpts {
                    alpha_scale: 0.25 * alpha_mult,
                    additive: add_shine,
                    ..Default::default()
                },
            );
        } else {
            screen.draw_rotated_tex(
                sprites,
                "shine.png",
                cookie_cx - shine_w * 0.5,
                cookie_cy - shine_h * 0.5,
                shine_w,
                shine_h,
                0.0,
                &BlitOpts {
                    alpha_scale: 0.5,
                    ..Default::default()
                },
            );
        }

        // Dragonflight / Dragon Harvest background dragon (`main.js:15407-15414`)
        if g.has_buff("Dragonflight").is_some() || g.has_buff("Dragon Harvest").is_some() {
            let ds = resting * (600.0 / 256.0) * (1.0 + (g.t as f64 * 0.013).sin() * 0.1);
            let dw = ds / cw;
            let dh = ds / ch;
            let dy = cookie_cy - dh / (1.4 + 0.2 * (g.t as f64 * 0.01).sin());
            screen.draw_stretched_tex(
                sprites,
                "dragonBG.png",
                cookie_cx - dw * 0.5,
                dy,
                dw,
                dh,
                &BlitOpts::default(),
            );
        }
    } else {
        // Half-block fallback retains crisp striped wallpaper & shower
        paint_striped_wallpaper_with_rays(
            screen,
            x,
            y,
            w,
            h,
            bg_theme,
            cookie_cx,
            cookie_cy,
            g.prefs.fancy,
            good_buff,
            bad_buff,
            if g.prefs.not_scary { 0 } else { g.elder_wrath },
            now,
        );
        if bg_theme.pic != "bgBlue" {
            let bg_file = format!("{}.jpg", bg_theme.pic);
            if let Some(bg) = sprites.get_full_sprite(&bg_file, 52.0, 26.0) {
                let opts = BlitOpts {
                    alpha_scale: 0.58,
                    brightness: 0.78,
                    ..Default::default()
                };
                let mut tx = x;
                while tx < x + w {
                    let mut ty = y;
                    while ty < y + h {
                        screen.blit_sprite(&bg, tx as f64, ty as f64, &opts);
                        ty += 26;
                    }
                    tx += 52;
                }
            }
        }
        if g.prefs.particles {
            let tmp_milk_h = if g.prefs.milk && g.milk_progress > 0.0 {
                (g.milk_hd * h as f64 * (1.0 - (1.0 - intro).powi(2)) + 1.0).max(2.0)
            } else {
                0.0
            };
            let tmp_milk_top = y + h - tmp_milk_h.round() as i32;
            paint_cookie_shower(screen, g, sprites, x, y, w, tmp_milk_top);
        }
    }

    let milk_height = if g.prefs.milk && g.milk_progress > 0.0 {
        (g.milk_hd * h as f64 * (1.0 - (1.0 - intro).powi(2)) + 1.0).max(2.0)
    } else {
        0.0
    };
    if g.milk_progress > 0.1
        && milk_height > 0.0
        && (cookie_cy + half_h) > (y + h) as f64 - milk_height + (16.0 / ch).min(half_h * 0.25).max(0.2)
    {
        state.cookie_dunked = true;
    }

    // Draw orbiting cursors BEFORE Big Cookie & Wrinklers (`#backgroundLeftCanvas` layer)
    if g.prefs.cursors && g.buildings[0].amount > 0 && w >= 12 && intro > 0.35 {
        draw_hands(
            screen,
            g,
            sprites,
            cookie_cx,
            cookie_cy,
            resting / cw,
            cookie_area_top,
            y + h,
            w,
        );
    }

    // Use the resting disc for both the spring and input, independent of its animation.
    let cookie_hit = HitRegion::ellipse("bigCookie", cookie_cx, cookie_cy, resting / (2.0 * cw), half_h, 14);
    let cookie_hover = cookie_hit.contains(mouse.x, mouse.y);

    let scale = if g.prefs.wobbly {
        state.step_cookie_spring(cookie_hover, mouse.down, now)
    } else {
        1.0
    };
    let desired = resting * scale * (1.0 - (1.0 - intro).powi(3));
    let diameter = if pixel_mode {
        ((desired / 2.0).round() * 2.0).max(2.0) as usize
    } else {
        desired.round().max(1.0) as usize
    };
    let frame = if pixel_mode {
        diameter
    } else {
        (((base_w + 2) as f64 / 4.0).ceil() as usize) * 4
    };
    let cookie_left = cookie_cx - frame as f64 / (2.0 * cw);
    let block_height = (!pixel_mode).then(|| (frame as f64 * 2.0 / ch).round() as usize);
    let cookie_top = cookie_cy - block_height.map_or(frame as f64 / (2.0 * ch), |h| h as f64 / 4.0);

    if g.prefs.fancy {
        if let Some(shadow_sp) =
            sprites.get_scaled_disc("cookieShadow.png", diameter, frame, block_height)
        {
            let opts = BlitOpts {
                alpha_scale: 0.55,
                ..Default::default()
            };
            screen.blit_sprite(
                &shadow_sp,
                cookie_left,
                cookie_top + if pixel_mode { desired * (20.0 / 256.0) / ch } else { 1.0 },
                &opts,
            );
        }
    }

    // Easter nest behind Big Cookie (`main.js:15450-15455`)
    if pixel_mode && g.season == "easter" {
        let nest_w = desired * (304.0 * 0.98 / 256.0) / cw;
        let nest_h = desired * (161.0 * 0.98 / 256.0) / ch;
        screen.draw_stretched_tex(
            sprites,
            "nest.png",
            cookie_cx - nest_w * 0.5,
            cookie_cy + desired * (130.0 / 256.0) / ch - nest_h * 0.5,
            nest_w,
            nest_h,
            &BlitOpts::default(),
        );
    }

    // REAL `main.js:15500`: Cookie Clicker v2.053 ALWAYS draws `perfectCookie.png`!
    // (`imperfectCookie.png` is only an unused commented-out joke in `main.js:1227`.)
    let cookie_file = "perfectCookie.png";
    if let Some(cookie_sp) =
        sprites.get_scaled_disc(cookie_file, diameter, frame, block_height)
    {
        let tint = if pixel_mode {
            None
        } else if bad_buff {
            Some([240.0, 20.0, 18.0, 0.30])
        } else if good_buff {
            Some([255.0, 210.0, 60.0, 0.14])
        } else {
            None
        };
        let opts = BlitOpts {
            brightness: (if cookie_hover { 1.06 } else { 1.0 })
                * (if !pixel_mode && good_buff { 1.12 } else { 1.0 }),
            alpha_scale: (intro * 3.0).min(1.0),
            tint,
            ..Default::default()
        };
        screen.blit_sprite(&cookie_sp, cookie_left, cookie_top, &opts);
    }

    // REAL `glint.png` golden sparkles around Big Cookie during good buffs (`main.js:15459-15470`)
    if pixel_mode && good_buff && g.prefs.particles {
        for i in 0..4usize {
            let phase = (g.t as f64 * 0.045 + i as f64 * 1.7) % 3.0;
            if phase < 1.2 {
                let ang = i as f64 * 1.57 + (g.t as f64 * 0.01);
                let dist = resting * (0.42 + (i % 2) as f64 * 0.09);
                let gx = cookie_cx + ang.cos() * dist / cw;
                let gy = cookie_cy + ang.sin() * dist / ch;
                let pulse = (phase / 1.2 * std::f64::consts::PI).sin();
                let gs = (resting * 0.16 * pulse).max(4.0);
                screen.draw_stretched_tex(
                    sprites,
                    "glint.png",
                    gx - gs / (2.0 * cw),
                    gy - gs / (2.0 * ch),
                    gs / cw,
                    gs / ch,
                    &BlitOpts {
                        additive: true,
                        alpha_scale: 0.75 * pulse,
                        ..Default::default()
                    },
                );
            }
        }
    }

    add_cookie_hit(screen, cookie_hit);

    if milk_height > 0.0 {
        paint_dual_layer_milk(screen, g, sprites, rect, milk_vis, milk_height);
    }

    // REAL Wrinklers (`main.js:14407-14415, 14551-14642`): mouths latch radially onto cookie rim,
    // rotated toward cookie center, with `wrinklerShadow.png` and `wrinklerGooglies.png`/`wrinklerBlink.png` overlay!
    let max_w = g.get_wrinklers_max().max(1) as f64;
    let is_winter = g.season == "christmas";
    let mut hovered_wrinkler: Option<(f64, f64, f64)> = None;
    for wr in &g.wrinklers {
        if wr.phase == 0 {
            continue;
        }
        let id_f = wr.id as f64;
        let t_f = g.t as f64;
        let d_bob = if g.prefs.fancy {
            (t_f * 0.05 + id_f).cos() * 4.0 * (resting / 256.0)
        } else {
            0.0
        };
        let r_bob1 = if g.prefs.fancy {
            ((t_f * 0.05 + id_f).sin() * 4.0).to_radians()
        } else {
            0.0
        };
        let r_bob2 = if g.prefs.fancy {
            ((t_f * 0.09 + id_f).sin() * 4.0).to_radians()
        } else {
            0.0
        };
        let hurt_wobble = if wr.hurt > 0.0 {
            ((t_f * 1.0).sin() * wr.hurt * 18.0).to_radians()
        } else {
            0.0
        };
        let r_pos = (id_f / max_w) * std::f64::consts::TAU + r_bob1;
        let r_rot = r_pos + r_bob2 + hurt_wobble;
        // REAL Wrinkler dimensions (`main.js:14563-14580`): `100x200` relative to `256px` Big Cookie!
        let wr_scale = resting / 256.0;
        let sw_px = 100.0 + if g.prefs.fancy { 2.0 * (t_f * 0.2 + id_f * 3.0).sin() } else { 0.0 };
        let sh_px = 200.0 + if g.prefs.fancy { 5.0 * (t_f * 0.2 - 2.0 + id_f * 3.0).sin() } else { 0.0 };
        let wr_h_f = ((sh_px * wr_scale / ch).max(2.2) * 10.0).round() / 10.0;
        let wr_w_f = ((sw_px * wr_scale / cw).max(2.0) * 10.0).round() / 10.0;
        // `main.js:14407, 14580`: `d = 128 * (2 - close)` is mouth position on rim, drawn at `y = -10` -> center is `90/200 = 0.45 * H` outward.
        let d_px = (resting * 0.5) * (2.0 - wr.close) + d_bob;
        let mouth_x = cookie_cx + r_pos.sin() * d_px / cw;
        let mouth_y = cookie_cy + r_pos.cos() * d_px / ch;
        let wcx = mouth_x + r_rot.sin() * (0.45 * wr_h_f * (ch / cw));
        let wcy = mouth_y + r_rot.cos() * (0.45 * wr_h_f);
        let is_shiny = wr.kind == 1;
        let w_file = if is_shiny {
            "shinyWrinkler.png"
        } else if is_winter {
            "winterWrinkler.png"
        } else {
            "wrinkler.png"
        };
        let rot_rad = -r_rot;
        let wr_alpha = wr.close.clamp(0.0, 1.0);
        let aspect = screen.cell_aspect();
        let ac = rot_rad.cos().abs();
        let as_ = rot_rad.sin().abs();
        let box_w = wr_w_f * ac + (wr_h_f / aspect) * as_;
        let box_h = (wr_w_f * aspect) * as_ + wr_h_f * ac;
        let bx_f = wcx - box_w * 0.5;
        let by_f = wcy - box_h * 0.5;
        let wx = bx_f.round() as i32;
        let wy = by_f.round() as i32;
        let wr_w = box_w.ceil().max(2.0) as i32;
        let wr_h = box_h.ceil().max(2.0) as i32;
        let w_hover = mouse.x >= wx && mouse.x < wx + wr_w && mouse.y >= wy && mouse.y < wy + wr_h;
        if w_hover {
            hovered_wrinkler = Some((wr.sucked, wcx, wcy));
        }
        if pixel_mode && g.prefs.fancy {
            if let Some((sh_sp, sw_b, sh_b)) = sprites.get_rotated_sprite_fit(
                "wrinklerShadow.png",
                0,
                0,
                0,
                0,
                wr_w_f,
                wr_h_f,
                aspect,
                rot_rad,
            ) {
                screen.blit_sprite(
                    &sh_sp,
                    wcx - sw_b * 0.5,
                    wcy - sh_b * 0.5 + (0.15 * wr_h_f).max(0.25),
                    &BlitOpts {
                        alpha_scale: 0.55 * wr_alpha,
                        ..Default::default()
                    },
                );
            }
        }
        if let Some((wr_sp, sw_b, sh_b)) = sprites.get_rotated_sprite_fit(
            w_file, 0, 0, 100, 200, wr_w_f, wr_h_f, aspect, rot_rad,
        ) {
            let draw_x = wcx - sw_b * 0.5;
            let draw_y = wcy - sh_b * 0.5;
            let opts = BlitOpts {
                brightness: if w_hover { 1.25 } else { 1.0 },
                alpha_scale: wr_alpha,
                tint: if wr.hurt > 0.15 {
                    Some([255.0, 60.0, 60.0, 0.55])
                } else {
                    None
                },
                ..Default::default()
            };
            screen.blit_sprite(&wr_sp, draw_x, draw_y, &opts);
            if pixel_mode && g.prefs.not_scary {
                let blink = (t_f * 0.003 + id_f * 11.0 + 137.0 + (t_f * 0.017 + id_f * 13.0).sin()).sin() > 0.9997;
                let eye_file = if blink { "wrinklerBlink.png" } else { "wrinklerGooglies.png" };
                if let Some((eye_sp, ew_b, eh_b)) = sprites.get_rotated_sprite_fit(
                    eye_file, 0, 0, 100, 200, wr_w_f, wr_h_f, aspect, rot_rad,
                ) {
                    screen.blit_sprite(
                        &eye_sp,
                        wcx - ew_b * 0.5,
                        wcy - eh_b * 0.5,
                        &BlitOpts {
                            alpha_scale: wr_alpha,
                            ..Default::default()
                        },
                    );
                }
            }
            if pixel_mode && is_shiny && g.prefs.particles {
                let phase = (t_f * 0.08 + id_f * 1.9) % 2.4;
                if phase < 1.0 {
                    let pulse = (phase * std::f64::consts::PI).sin();
                    let gs = (wr_h_f * 0.35 * pulse).max(0.8);
                    screen.draw_stretched_tex(
                        sprites,
                        "glint.png",
                        wcx - gs * (ch / cw) * 0.5,
                        wcy - gs * 0.5,
                        gs * (ch / cw),
                        gs,
                        &BlitOpts {
                            additive: true,
                            alpha_scale: 0.75 * pulse * wr_alpha,
                            ..Default::default()
                        },
                    );
                }
            }
        } else {
            screen.draw_text(
                wx,
                wy,
                if is_shiny { "*W*" } else { "~W~" },
                if is_shiny { THEME.gold } else { THEME.red },
                Some(0x3b1822),
                ATTR_BOLD,
                3,
            );
        }

        let max_hp = if is_shiny {
            g.wrinkler_hp * 3.0
        } else {
            g.wrinkler_hp
        };
        if wr.hp < max_hp - 0.1 {
            let pips = "+".repeat((wr.hp.ceil() as usize).clamp(1, 4));
            screen.draw_overlay_text(
                wx as f64,
                (wy + wr_h - 1) as f64,
                &pips,
                if is_shiny { THEME.gold } else { THEME.red },
                wr_w as usize,
                1.0,
            );
        }

        add_wrinkler_hit(screen, g, wr, PanelRect { x: wx, y: wy, w: wr_w, h: wr_h });
    }

    // REAL Shimmering Veil aura + 6 orbiting `glint.png` sparkles (`main.js:15836-15862`)
    if pixel_mode && g.has("Shimmering veil [off]") {
        let veil_s = (300.0 + (g.t as f64 * 0.037).sin() * 20.0) * (desired / 256.0);
        let vw = veil_s / cw;
        let vh = veil_s / ch;
        screen.draw_rotated_tex(
            sprites,
            "shimmeringVeil.png",
            cookie_cx - vw * 0.5,
            cookie_cy - vh * 0.5,
            vw,
            vh,
            -(g.t as f64 * 0.01),
            &BlitOpts {
                alpha_scale: 1.0,
                additive: true,
                ..Default::default()
            },
        );
        if g.prefs.particles {
            let scale_f = resting / 256.0;
            for i in 0..6usize {
                let t = g.t as f64 + i as f64 * 15.0;
                let r = (t % 30.0) / 30.0;
                let a = ((t / 30.0).floor() * 30.0 * 6.0 - i as f64 * 30.0) * 0.01;
                let size = 32.0 * (1.0 - (r * 2.0 - 1.0).powi(2)) * scale_f;
                if size > 1.0 {
                    let rad = (110.0 + r * 16.0) * scale_f;
                    let xx = cookie_cx + a.sin() * rad / cw;
                    let yy = cookie_cy + a.cos() * rad / ch;
                    screen.draw_stretched_tex(
                        sprites,
                        "glint.png",
                        xx - size / (2.0 * cw),
                        yy - size / (2.0 * ch),
                        size / cw,
                        size / ch,
                        &BlitOpts {
                            additive: true,
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    // REAL `Eye of the wrinkler` centered readout over Big Cookie on hover (`main.js:14601-14642`)
    if let Some((sucked, _wcx, _wcy)) = hovered_wrinkler {
        if g.has("Eye of the wrinkler") || g.sesame {
            let label = format!("Swallowed: {}", fmt(g, sucked, 0));
            let rw = (w - 2).max(8);
            let ry = cookie_cy.round() as i32;
            let rh = if pixel_mode && h >= 20 { 2 } else { 1 };
            let box_y = ry - rh / 2;
            if pixel_mode {
                screen.paint_rgba_surface(x + 1, box_y, rw, rh, "eyeWrinkBox", &BlitOpts::default(), |i, j, ww, hh| {
                    let border = i == 1 || j == 1 || i + 2 == ww || j + 2 == hh;
                    if border { [255, 255, 255, 166] } else { [0, 0, 0, 166] }
                });
                if rh >= 2 && rw >= 12 {
                    if let Some(eye_ic) = sprites.get_icon([27, 26], 2.4, 1.2) {
                        screen.blit_sprite(&eye_ic, (x + 2) as f64, box_y as f64 + 0.4, &BlitOpts::default());
                    }
                    caption(screen, (x + 4) as f64, box_y as f64 + 0.1, (rw - 4) as f64, "Swallowed:", 0xffffff, 0.86, 1.0, true);
                    caption(screen, (x + 4) as f64, (box_y + 1) as f64 - 0.1, (rw - 4) as f64, &fmt(g, sucked, 0), 0xffffff, 0.92, 1.0, true);
                } else {
                    caption(screen, (x + 1) as f64, box_y as f64, rw as f64, &label, 0xffffff, 0.92, 1.0, true);
                }
            } else {
                caption(screen, (x + 1) as f64, box_y as f64, rw as f64, &label, 0xffffff, 0.92, 1.0, true);
            }
        }
    }

    // REAL Cookie Clicker inner vignette / golden Frenzy glow / red Clot border (`main.js:15869-15875`)
    if pixel_mode {
        let border_tex = if good_buff {
            "shadedBordersGold.png"
        } else if bad_buff {
            "shadedBordersRed.png"
        } else {
            "shadedBordersSoft.png"
        };
        screen.draw_stretched_tex(
            sprites,
            border_tex,
            x as f64,
            y as f64,
            w as f64,
            h as f64,
            &BlitOpts {
                additive: good_buff && g.prefs.fancy,
                ..Default::default()
            },
        );
    }

    // Keep the name and production values readable over the moving background.
    let cur_y = name_y;
    let bakery_label = bakery_title(g);
    let rib_w = if pixel_mode { ((w as f64 * 0.78).round() as i32).clamp(1, (w - 2).max(1)) } else { w };
    let rib_x = x + (w - rib_w) / 2;
    let name_hover = mouse.y == cur_y && mouse.x >= rib_x && mouse.x < rib_x + rib_w;
    if pixel_mode {
        let alpha = if name_hover { 178u8 } else { 144u8 };
        let key = format!("bakeryPill/{alpha}");
        screen.paint_rgba_surface(rib_x, cur_y, rib_w, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
            let rad = (hh as f64 * 0.45).min(12.0);
            let cx = (i as f64 - (ww as f64 - 1.0) * 0.5).abs() - (ww as f64 * 0.5 - rad);
            let cy = (j as f64 - (hh as f64 - 1.0) * 0.5).abs() - (hh as f64 * 0.5 - rad);
            let outside = cx.max(0.0).hypot(cy.max(0.0)) > rad;
            if outside { [0, 0, 0, 0] } else { [0, 0, 0, alpha] }
        });
    } else {
        let bg = if name_hover { CLASSIC.hover } else { CLASSIC.row };
        screen.draw_h_line(rib_x, cur_y, rib_w, 0x886746, Some(bg), '─');
        let title_w = (display_width(&bakery_label) as i32 + 2).min(rib_w);
        screen.fill_rect(rib_x + (rib_w - title_w) / 2, cur_y, title_w, 1, ' ', BRASS, Some(bg), 0);
    }
    caption(
        screen,
        (rib_x + 1) as f64,
        cur_y as f64,
        (rib_w - 2).max(1) as f64,
        &bakery_label,
        if name_hover { 0xffffff } else if pixel_mode { 0xd8d8d8 } else { BRASS },
        if tall { 1.15 } else { 0.98 },
        1.0,
        !g.prefs.monospace,
    );
    add_bakery_hit(screen, g, rib_x, cur_y, rib_w);

    let rate = g.cookies_ps * (1.0 - g.cps_sucked);
    let cps = fmt(g, rate, 1);
    let cps = if pixel_mode { cps } else {
        fit_amount(pad_million_cookies(cps, rate, g.prefs.format), rate, w - 4)
    };
    let per_sec_lbl = get_loc(g, "per second:");
    let cps_str = if display_width(&cps) + display_width(&per_sec_lbl) + 1 <= (w - 2).max(1) as usize {
        format!("{per_sec_lbl} {cps}")
    } else {
        format!("{cps}/s")
    };
    let cps_color = match (pixel_mode, g.cps_sucked > 0.0) {
        (true, true) => 0xff0000,
        (true, false) => 0xffffff,
        (false, true) => CORAL,
        (false, false) => MINT,
    };

    if pixel_mode {
        let band_h = (counter_end - counter_y).max(1);
        screen.paint_rgba_surface(x, counter_y, w, band_h, "cookiesBand", &BlitOpts::default(), |_, _, _, _| {
            [0, 0, 0, 146]
        });
    } else {
        screen.fill_rect(x, counter_y, w, counter_end - counter_y, ' ', CLASSIC.ink, Some(CLASSIC.well), 0);
    }
    let lines: &[&str] = if wrap_count {
        &[&value, unit]
    } else if !tall && display_width(&counter) > (w - 2).max(1) as usize {
        &[&value]
    } else {
        &[&counter]
    };
    for (i, line) in lines.iter().enumerate() {
        caption(
            screen, (x + 1) as f64,
            counter_y as f64 + (i as f64 + 0.5) * line_step - 0.5,
            (w - 2).max(1) as f64, line, THEME.text_bright, line_step, 1.0, !g.prefs.monospace,
        );
    }
    caption(
        screen,
        (x + 1) as f64,
        (counter_end - 1) as f64,
        (w - 2).max(1) as f64,
        &cps_str,
        cps_color,
        0.96,
        1.0,
        !g.prefs.monospace,
    );

    if !g.buffs.is_empty() {
        let ratio = screen.cell_aspect();
        let ch_cells = 2;
        let cw_cells = (ch_cells as f64 / ratio).round().clamp(3.0, 6.0) as i32;
        let mut bx = x + w - 1;
        let mut by = buff_y;
        let slots = if pixel_mode { 1 } else { g.buffs.values().filter(|b| b.visible).count().max(1) as i32 };
        let slot_w = ((w - 1) / slots - 1).clamp(9, 18).min((w - 2).max(1));
        for buff in g.buffs.values() {
            if !buff.visible {
                continue;
            }
            let is_bad = harmful_buff(buff);
            let time_txt = fmt_seconds(buff.time / g.fps);
            if pixel_mode {
                // REAL `#buffs` (`index.html:106`, `style.css:2682-2694`, `main.js:13782-13808`):
                // 1:1 square `.crate.enabled.buff` at 0.75x scale, stacked vertically down the
                // top-right edge with ONLY the `pieFill.png` clock sweep (no text timer overlay).
                let slot_x = (x + w - cw_cells - 1).max(x);
                if by + ch_cells > y + h - 2 || slot_x + cw_cells > x + w {
                    break;
                }
                let b_hover = mouse.y >= by && mouse.y < by + ch_cells && mouse.x >= slot_x && mouse.x < slot_x + cw_cells;
                crate_box_real(screen, sprites, slot_x, by, cw_cells, ch_cells, true, b_hover, false);
                let (iw, ih) = crate_icon_size(screen, cw_cells, ch_cells);
                let ix = slot_x as f64 + (cw_cells as f64 - iw) * 0.5;
                let iy = by as f64 + (ch_cells as f64 - ih) * 0.5;
                if let Some(icon_sp) = sprites.get_icon(buff.icon, iw, ih) {
                    screen.blit_sprite(&icon_sp, ix, iy, &BlitOpts::default());
                }
                if buff.time >= 0.0 && buff.max_time > 0.0 {
                    let frac = (1.0 - buff.time / buff.max_time).clamp(0.0, 0.9999);
                    let frame = ((frac * 144.0) as usize).min(143);
                    let col = frame % 18;
                    let row = frame / 18;
                    screen.draw_tex_rect(
                        sprites,
                        "pieFill.png",
                        (col * 48) as f64,
                        (row * 48) as f64,
                        48.0,
                        48.0,
                        ix,
                        iy,
                        iw,
                        ih,
                        &BlitOpts {
                            alpha_scale: 0.5,
                            ..Default::default()
                        },
                    );
                }
                let mut bhit = HitRegion::new(format!("buff-{}", buff.name), slot_x, by, cw_cells, ch_cells, 19);
                bhit.tooltip = Some(TooltipSource::Static(buff_details(buff, &time_txt)));
                screen.add_hit(bhit);
                by += ch_cells + 1;
            } else {
                let pill_w = (display_width(buff_name(buff)).max(time_txt.len()) as i32 + 5).min(slot_w);
                bx -= pill_w;
                if bx < x + 1 {
                    break;
                }
                let b_hover = mouse.y >= by && mouse.y < by + 2 && mouse.x >= bx && mouse.x < bx + pill_w;
                let pill_bg = if b_hover { CLASSIC.hover } else if is_bad { 0x49222b } else { CLASSIC.row };
                let border_col = if is_bad { CORAL } else { BRASS };
                screen.draw_plate(bx as f64, by as f64, pill_w as usize, pill_bg, 0.92);
                screen.draw_plate(bx as f64, (by + 1) as f64, pill_w as usize, pill_bg, 0.92);
                if let Some(icon_sp) = sprites.get_icon(buff.icon, 4.0, 2.0) {
                    screen.blit_sprite(&icon_sp, bx as f64, by as f64, &BlitOpts::default());
                }
                let text_w = (pill_w - 4).max(0) as usize;
                screen.draw_text(bx + 4, by, buff_name(buff), border_col, None, ATTR_BOLD, text_w);
                screen.draw_text(bx + 4, by + 1, &time_txt, CLASSIC.ink, None, 0, text_w);
                let mut bhit = HitRegion::new(format!("buff-{}", buff.name), bx, by, pill_w, 2, 19);
                bhit.tooltip = Some(TooltipSource::Static(buff_details(buff, &time_txt)));
                screen.add_hit(bhit);
                bx -= 1;
            }
        }
    }

    // REAL `main.js:4782-4788, 5997-6039`:
    // 1. Popping rotating cookie sprite (`icons.png` / `smallDollars.png`) arcing with gravity over 1.0s
    // 2. Pure white `Merriweather-Black` `+N` floating straight up smoothly over 3.2s with linear fade!
    screen.push_clip(x, y, w, h);
    for c in &state.crumb_particles {
        let elapsed_s = ((now - c.created_at_ms).max(0.0)) / 1000.0;
        let age = (elapsed_s / 1.0).clamp(0.0, 1.0);
        let opacity = (1.0 - age).clamp(0.0, 1.0);
        if opacity <= 0.02 {
            continue;
        }
        let cx = c.x + c.vx * elapsed_s * 6.0;
        let cy = c.y + c.vy * elapsed_s * 4.5 + 14.0 * elapsed_s * elapsed_s;
        if pixel_mode {
            let sz_h = (1.35 * c.scale).clamp(0.9, 2.2);
            let sz_w = sz_h * (ch / cw);
            let rot = c.angle + elapsed_s * 3.0;
            let sp = if g.season == "fools" {
                sprites.get_rotated_sprite(
                    "smallDollars.png",
                    ((c.angle * 100.0) as usize % 8) * 64,
                    0,
                    64,
                    64,
                    sz_w,
                    sz_h,
                    rot,
                )
            } else {
                sprites.get_rotated_sprite(
                    "icons.png",
                    c.icon[0] * 48,
                    c.icon[1] * 48,
                    48,
                    48,
                    sz_w,
                    sz_h,
                    rot,
                )
            };
            if let Some(sp) = sp {
                screen.blit_sprite(
                    &sp,
                    cx - sz_w * 0.5,
                    cy - sz_h * 0.5,
                    &BlitOpts {
                        alpha_scale: opacity,
                        ..Default::default()
                    },
                );
            }
        } else {
            let s = c.ch.to_string();
            screen.draw_overlay_text(cx, cy, &s, 0xffd87a, 1, opacity);
        }
    }

    let drift = (60.0 / ch).clamp(2.2, 4.5);
    let click_row = |p: &crate::ui::state::ClickParticle| {
        let elapsed = (now - p.created_at_ms).max(0.0) / 1000.0;
        (p.y.unwrap_or(cookie_cy) - elapsed * drift, elapsed)
    };
    let click_span = |p: &crate::ui::state::ClickParticle| {
        let width = display_width(&p.text).min((w - 2).max(1) as usize) as i32;
        let left = (p.x.unwrap_or(cookie_cx) - width as f64 * 0.5).round() as i32;
        (left.clamp(x + 1, (x + w - 1 - width).max(x + 1)), width)
    };
    for (i, p) in state.click_particles.iter().enumerate() {
        let (py, elapsed_s) = click_row(p);
        let age = (elapsed_s / 3.2).clamp(0.0, 1.0);
        let opacity = (1.0 - age).clamp(0.0, 1.0);
        if opacity <= 0.02 {
            continue;
        }
        if py < (y - 1) as f64 {
            continue;
        }
        let cx = p.x.unwrap_or(cookie_cx);
        if pixel_mode {
            let max_cells = (w - 2).max(4) as f64;
            let box_x = (cx - max_cells * 0.5).clamp(x as f64, (x + w) as f64 - max_cells);
            caption(
                screen,
                box_x,
                py,
                max_cells,
                &p.text,
                0xffffff,
                1.08,
                opacity,
                !g.prefs.monospace,
            );
        } else {
            // Two overlapping labels can't share a terminal cell. Show the
            // newer one intact instead of leaving stray digits at its edges.
            let (px, width) = click_span(p);
            if state.click_particles[i + 1..].iter().any(|later| {
                if click_row(later).0.round() != py.round() {
                    return false;
                }
                let (lx, lw) = click_span(later);
                lx < px + width && px < lx + lw
            }) {
                continue;
            }
            screen.draw_overlay_text(px as f64, py, &p.text, 0xffffff, width as usize, opacity);
        }
    }
    screen.pop_clip();

    // REAL Cookie Clicker special tabs (`main.js:15075-15102`): Santa & Krumblor sit directly on the
    // left panel with a spinning `shine.png` halo on hover/select — NO invented brown crate boxes!
    if has_special_tabs && w >= 2 && h >= 2 {
        let mut sx = x + 1;
        let portrait_h = (tab_h as f64 - 0.4).min((tab_w as f64) * cw / ch);
        let portrait_w = portrait_h * ch / cw;
        let sy = (y + h - tab_h - 1).max(cookie_area_top + 2);
        for (ti, tab) in g.special_tabs.iter().enumerate() {
            let is_selected = g.special_tab == *tab;
            let hover = mouse.x >= sx && mouse.x < sx + tab_w && mouse.y >= sy && mouse.y < sy + tab_h;
            if pixel_mode && (hover || is_selected) {
                let sw = portrait_w * 1.45;
                let sh = portrait_h * 1.45;
                let cx = sx as f64 + tab_w as f64 * 0.5;
                let cy = sy as f64 + tab_h as f64 * 0.5;
                let ang = if g.prefs.fancy { ((g.t as f64 * 0.5) % 360.0).to_radians() } else { 0.0 };
                screen.draw_rotated_tex(
                    sprites,
                    "shine.png",
                    cx - sw * 0.5,
                    cy - sh * 0.5,
                    sw,
                    sh,
                    ang,
                    &BlitOpts { alpha_scale: 0.78, additive: true, ..Default::default() },
                );
            } else if !pixel_mode {
                crate_box_real(screen, sprites, sx, sy, tab_w, tab_h, true, hover || is_selected, false);
            }
            let sp = if tab == "dragon" {
                let dl = &DRAGON_LEVELS[g.dragon_level.min(DRAGON_LEVELS.len() - 1)];
                sprites.get_dragon_frame(dl.pic as usize, portrait_w, portrait_h)
            } else {
                sprites.get_santa_frame(g.santa_level, portrait_w, portrait_h)
            };
            if let Some(sp) = sp {
                let (bob_x, bob_y) = if is_selected {
                    (0.0, -0.22)
                } else if g.prefs.fancy {
                    (
                        (g.t as f64 * 0.14 + ti as f64).sin() * 0.12,
                        -((g.t as f64 * 0.14 + ti as f64).cos().abs() * 0.22),
                    )
                } else {
                    (0.0, 0.0)
                };
                let opts = BlitOpts {
                    brightness: if hover || is_selected { 1.15 } else { 1.0 },
                    ..Default::default()
                };
                screen.blit_sprite(
                    &sp,
                    sx as f64 + (tab_w as f64 - portrait_w) / 2.0 + bob_x,
                    sy as f64 + bob_y,
                    &opts,
                );
            }
            add_tab_hit(screen, g, tab, PanelRect { x: sx, y: sy, w: tab_w, h: tab_h });
            sx += tab_w;
        }
    }

    milk_height > 0.0
}

pub fn render_left_panel(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let mouse = state.mouse;
    let now = now_ms();
    state.prune_particles(now);
    screen.push_clip(x, y, w, h);
    let milk_visible = if screen.minimal {
        render_minimal_bakery(screen, state, g, rect, now);
        false
    } else {
        render_full_bakery(screen, state, g, sprites, rect, now)
    };

    let footer_y = y + h - 1;
    let ver_txt = format!("v. {}", g.version);
    if !screen.minimal && screen.pixels.is_none() {
        screen.fill_rect(x, footer_y, w, 1, ' ', CLASSIC.muted, Some(CLASSIC.base), 0);
        if !g.can_lumps() || g.buildings[0].amount == 0 {
            screen.draw_right(x, footer_y, w - 1, if w >= 24 { "Space · Bake" } else if w >= 16 { "Space" } else { "" }, BRASS, None, 0);
        }
    }
    if !screen.minimal && screen.pixels.is_some() {
        // Real `#versionNumber` (`style.css:3055-3064`): Merriweather-Black at 50% opacity!
        label_left(
            screen,
            (x + 1) as f64,
            footer_y as f64,
            12.0,
            &ver_txt,
            0xffffff,
            1.05,
            0.55,
            true,
            true,
        );
    } else {
        let footer_fg = if milk_visible { THEME.text_bright } else { THEME.text_muted };
        screen.draw_overlay_text((x + 1) as f64, footer_y as f64, &ver_txt, footer_fg, (w - 2).clamp(1, 12) as usize, 1.0);
    }

    let cursors = &g.buildings[0];
    if g.can_lumps() && cursors.amount > 0 && w >= 14 {
        let title = format!("{}lvl {}", if w >= 28 { "Cursor " } else { "" }, cursors.level);
        let bw = (title.len() as i32 + 2).min((w - 11).max(4));
        let left = x + w - bw - 1;
        let can_lv = g.lumps >= (cursors.level + 1) as f64;
        screen.draw_overlay_button(
            left,
            footer_y,
            bw,
            &title,
            if can_lv { THEME.lump } else { 0xc5bdb6 },
            if screen.minimal { THEME.bg_panel_alt } else { 0x140f0c },
            mouse.y == footer_y && mouse.x >= left && mouse.x < left + bw,
            !can_lv,
            "lvlBld-0",
            19,
            Some(HitAction::LevelUpBuilding(0)),
            Some(TooltipSource::BuildingLevel(0)),
        );
    }

    if !g.special_tab.is_empty() && g.special_tabs.contains(&g.special_tab) {
        render_special_popup(screen, state, g, sprites, rect);
    }

    screen.pop_clip();
}

fn render_special_popup(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    if rect.w < 8 || rect.h < 8 {
        return;
    }
    let minimal = screen.minimal;
    let is_dragon = g.special_tab == "dragon";
    let has_aura1 = is_dragon && g.dragon_level >= 5;
    let has_aura2 = is_dragon && g.dragon_level >= 27;
    let can_pet = is_dragon && g.dragon_level >= 4 && g.has("Pet the dragon");

    let (px, pop_w, pop_h, inset, reserved) = if minimal {
        // The final stage trades the upgrade button for the second aura row.
        (rect.x, rect.w, if has_aura1 { 8 } else { 7 }, 1, 4)
    } else {
        let h = if has_aura1 { 11 } else if is_dragon { 9 } else { 8 };
        (rect.x + 1, rect.w - 2, h, 2, 5)
    };
    let py = (rect.y + rect.h - pop_h - reserved).max(rect.y + 3);
    let body_x = px + inset;
    let body_w = pop_w - 2 * inset;
    let body_y = py + if minimal { 4 } else { 5 };

    let d_lv = &DRAGON_LEVELS[g.dragon_level.min(DRAGON_LEVELS.len() - 1)];
    let title = if is_dragon {
        d_lv.name
    } else {
        SANTA_LEVELS[g.santa_level.min(SANTA_LEVELS.len() - 1)]
    };
    let modal_bg = if minimal { THEME.bg_panel } else { 0x101010 };
    let heading = if !minimal { title } else if is_dragon { "Dragon" } else { "Santa" };
    if !minimal && screen.pixels.is_some() {
        dialog_framed(
            screen,
            sprites,
            state,
            px,
            py,
            pop_w,
            pop_h,
            heading,
            "specialPopupClose",
            Some(HitAction::CloseSpecialTab),
            62,
        );
    } else {
        let t_trunc = truncate_text(heading, (pop_w - 8).max(4) as usize);
        screen.draw_box(
            px,
            py,
            pop_w,
            pop_h,
            if minimal { THEME.text_muted } else { THEME.border_gold },
            modal_bg,
            !minimal,
            Some(&t_trunc),
            THEME.gold,
        );
        button(
            screen,
            state,
            px + pop_w - 4,
            py,
            3,
            "x",
            ButtonOpts {
                id: "specialPopupClose".to_string(),
                z: 62,
                fg: Some(THEME.red),
                bg: Some(modal_bg),
                on_click: Some(HitAction::CloseSpecialTab),
                ..Default::default()
            },
        );
    }
    let mut bg_hit = HitRegion::new("specialPopupBg", px, py, pop_w, pop_h, 58);
    bg_hit.on_click = Some(HitAction::Noop);
    bg_hit.barrier = true;
    screen.add_hit(bg_hit);

    let (port_y, port_w, port_h) = if minimal {
        (py + 2, body_w, 1)
    } else {
        (py + 1, (pop_w / 3).clamp(4, 8), 4)
    };
    if !minimal {
        let port_sp = if is_dragon {
            sprites.get_dragon_frame(d_lv.pic as usize, port_w as f64, port_h as f64)
        } else {
            sprites.get_santa_frame(g.santa_level, port_w as f64, port_h as f64)
        };
        if let Some(sp) = port_sp {
            screen.blit_sprite(&sp, body_x as f64, port_y as f64, &BlitOpts::default());
        }
    }
    if can_pet {
        if minimal && over(state, body_x, port_y, port_w, port_h) {
            screen.fill_rect(body_x, port_y, port_w, port_h, ' ', THEME.text, Some(THEME.bg_hover), 0);
        }
        let mut phit = HitRegion::new("petDragonPortrait", body_x, port_y, port_w, port_h, 62);
        phit.on_click = Some(HitAction::ClickSpecialPic);
        phit.tooltip = Some(TooltipSource::Static(
            "<div class=\"name\">Pet Krumblor!</div><div class=\"line\"></div>Click Krumblor to pet him for a chance at rare Dragon drops!".to_string(),
        ));
        screen.add_hit(phit);
    }

    let (info_x, info_w) = if minimal {
        (body_x, body_w)
    } else {
        (px + port_w + 3, (pop_w - port_w - 5).max(4))
    };

    if is_dragon {
        screen.draw_text(
            info_x,
            py + 1,
            &format!("Stage {}/{}", g.dragon_level, DRAGON_LEVELS.len() - 1),
            THEME.amber,
            None,
            ATTR_BOLD,
            info_w as usize,
        );
        screen.draw_text(info_x, py + 2, d_lv.name, THEME.text_bright, None, 0, info_w as usize);
        if can_pet {
            button(
                screen,
                state,
                info_x,
                py + 3,
                info_w,
                "+ Pet Dragon",
                ButtonOpts {
                    id: "petDragon".to_string(),
                    z: 62,
                    fg: Some(THEME.pink),
                    on_click: Some(HitAction::ClickSpecialPic),
                    ..Default::default()
                },
            );
        }

        let mut row_y = body_y;
        if has_aura1 {
            let a1 = &DRAGON_AURAS[g.dragon_aura.min(DRAGON_AURAS.len() - 1)];
            let a1_w = if has_aura2 && !minimal { (body_w - 1) / 2 } else { body_w };
            draw_dragon_aura_slot(screen, state, sprites, body_x, row_y, a1_w, a1, 0, THEME.cyan);
            if has_aura2 {
                let a2 = &DRAGON_AURAS[g.dragon_aura2.min(DRAGON_AURAS.len() - 1)];
                let (a2_x, a2_w) = if minimal {
                    row_y += 1;
                    (body_x, body_w)
                } else {
                    (body_x + a1_w + 1, (body_w - a1_w - 1).max(4))
                };
                draw_dragon_aura_slot(screen, state, sprites, a2_x, row_y, a2_w, a2, 1, THEME.purple);
            }
            row_y += if minimal { 1 } else { 2 };
        }

        if g.dragon_level < DRAGON_LEVELS.len() - 1 {
            let can_afford = g.dragon_can_upgrade();
            let cost_text = strip_html(&g.dragon_cost_str());
            let tooltip = minimal.then(|| TooltipSource::Static(format!(
                "{}<div class=\"line\"></div>Sacrifice: {cost_text}", d_lv.action
            )));
            let price = if minimal && display_width(&cost_text) + 11 > body_w as usize {
                format!("-{cost_text}")
            } else {
                format!("Sacrifice: {cost_text}")
            };
            screen.draw_text(
                body_x,
                row_y,
                &price,
                if can_afford { THEME.green } else { THEME.text_muted },
                None,
                0,
                body_w as usize,
            );
            row_y += 1;
            let action = if minimal {
                d_lv.action.split_once("<br>").map_or(d_lv.action, |(name, _)| name)
            } else {
                d_lv.action
            };
            button(
                screen,
                state,
                body_x,
                row_y,
                body_w,
                &strip_html(action),
                ButtonOpts {
                    id: "upgradeDragon".to_string(),
                    z: 62,
                    disabled: !can_afford,
                    fg: Some(if can_afford { THEME.gold } else { THEME.text_dim }),
                    on_click: Some(HitAction::UpgradeDragon),
                    tooltip,
                    ..Default::default()
                },
            );
        } else {
            let action = if minimal { "Fully trained" } else { d_lv.action };
            screen.draw_centered(body_x, row_y, body_w, &strip_html(action), THEME.gold, None, ATTR_ITALIC);
        }
    } else {
        screen.draw_text(
            info_x,
            py + 1,
            &format!("Santa Lv.{} / 14", g.santa_level),
            THEME.red,
            None,
            ATTR_BOLD,
            info_w as usize,
        );
        screen.draw_text(
            info_x,
            py + 2,
            SANTA_LEVELS[g.santa_level.min(SANTA_LEVELS.len() - 1)],
            THEME.text_bright,
            None,
            0,
            info_w as usize,
        );
        if g.santa_level < 14 {
            let lv1 = (g.santa_level + 1) as f64;
            let cost = lv1.powf(lv1);
            let can_afford = g.cookies >= cost;
            let price = if minimal {
                screen.draw_text(body_x, body_y - 1, "Sacrifice:", THEME.text_muted, None, 0, body_w as usize);
                format!("{} cookies", amount(g, cost, 0, body_w - 8))
            } else {
                format!("Sacrifice: {} cookies", fmt(g, cost, 0))
            };
            screen.draw_text(
                body_x,
                body_y,
                &price,
                if can_afford { THEME.green } else { THEME.red },
                None,
                0,
                body_w as usize,
            );
            button(
                screen,
                state,
                body_x,
                body_y + 1,
                body_w,
                "Evolve Santa!",
                ButtonOpts {
                    id: "upgradeSanta".to_string(),
                    z: 62,
                    disabled: !can_afford,
                    fg: Some(if can_afford { THEME.gold } else { THEME.text_dim }),
                    on_click: Some(HitAction::UpgradeSanta),
                    ..Default::default()
                },
            );
        } else {
            screen.draw_centered(
                body_x,
                body_y,
                body_w,
                if minimal { "Final form" } else { "Santa is at final form!" },
                THEME.gold,
                None,
                ATTR_BOLD,
            );
        }
    }
}
