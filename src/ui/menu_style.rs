//! Authentic Cookie Clicker v2.053 UI chrome matching `style.css` 1:1.
//! Uses real embedded game textures (`darkNoise.jpg`, `shadedBordersSoft.png`, `frameBorder.png`,
//! `panelHorizontal.png`, `upgradeFrame.png`, `featherLeft.png`, `featherRight.png`) and
//! embedded `Merriweather-Black.ttf` + Tahoma/Arial typography in Full mode, while preserving
//! the cell-native Minimal interface.

use cookie_engine::GameState;

use crate::tui::richtext::{draw_rich_lines, RichLine};
use crate::tui::screen::{
    display_width, lerp_color as mix, truncate_text, BlitOpts, HitAction, HitRegion, ScreenBuffer,
    TooltipSource, WheelAction, ATTR_BOLD, ATTR_SANS, ATTR_SANS_REG, ATTR_SERIF, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::minimal::{heading, meter, BAND, BRASS, CORAL, MINT, RULE, SKY};
use crate::ui::state::UiState;

pub struct MenuPalette {
    pub base: i32,
    pub row: i32,
    pub hover: i32,
    pub well: i32,
    pub rule: i32,
    pub ink: i32,
    pub muted: i32,
    pub gold: i32,
    pub green: i32,
    pub red: i32,
}

/// Exact neutral-charcoal Cookie Clicker `darkNoise.jpg` + `style.css` palette.
pub const MENU: MenuPalette = MenuPalette {
    base: 0x111111,
    row: 0x161616,
    hover: 0x242424,
    well: 0x090909,
    rule: 0x606060,
    ink: 0xcccccc,
    muted: 0x888888,
    gold: 0xece2b6,
    green: 0x66ff66,
    red: 0xff6666,
};

/// Opaque ink wells keep terminal glyphs legible next to half-block artwork.
pub(super) const CLASSIC: MenuPalette = MenuPalette {
    base: 0x10141c,
    row: 0x1c2430,
    hover: 0x2c4054,
    well: 0x0b0f16,
    rule: 0x52647b,
    ink: 0xfff7e9,
    muted: 0xc3d1e3,
    gold: BRASS,
    green: MINT,
    red: CORAL,
};

pub(super) fn palette(screen: &ScreenBuffer) -> &'static MenuPalette {
    const MINIMAL: MenuPalette = MenuPalette {
        base: THEME.bg_panel,
        row: THEME.bg_panel_alt,
        hover: THEME.bg_hover,
        well: THEME.bg_deep,
        rule: RULE,
        ink: THEME.text,
        muted: 0xa3b7ca,
        gold: BRASS,
        green: MINT,
        red: CORAL,
    };
    if screen.minimal { &MINIMAL } else if screen.pixels.is_none() { &CLASSIC } else { &MENU }
}

#[inline]
pub fn over(state: &UiState, x: i32, y: i32, w: i32, h: i32) -> bool {
    let m = state.mouse;
    m.x >= x && m.x < x + w && m.y >= y && m.y < y + h
}

/// Centered caption with optical baseline, including fractional rows & proportional
/// `Merriweather-Black` (`serif = true`) or `Tahoma` (`serif = false`) auto-fit.
#[allow(clippy::too_many_arguments)]
pub fn caption(
    screen: &mut ScreenBuffer,
    x: f64,
    y: f64,
    w: f64,
    text: &str,
    fg: i32,
    scale: f64,
    opacity: f64,
    serif: bool,
) {
    if w <= 0.0 || text.is_empty() {
        return;
    }
    let has_px = screen.pixels.is_some();
    let (cw, ch) = screen
        .pixels
        .as_ref()
        .map(|p| (p.cw, p.ch))
        .unwrap_or((10, 20));
    let room = if has_px && scale < 1.0 {
        ((w * cw as f64) / ((cw as f64 * scale).round().max(1.0))).floor() as usize
    } else {
        w.floor().max(1.0) as usize
    };
    let prop_room = if serif {
        room.max((w * 1.45).floor() as usize)
    } else {
        room.max((w * 1.35).floor() as usize)
    };
    let t = truncate_text(text, prop_room);
    let n = display_width(&t);
    if has_px && n == t.chars().count() {
        let attr = if serif { ATTR_SERIF } else { ATTR_SANS };
        let measured = screen
            .pixels
            .as_mut()
            .unwrap()
            .measure_label(&t, scale, attr);
        if measured > 0 {
            let avail_px = (w * cw as f64 - 4.0).max(cw as f64);
            let fit_scale = if (measured as f64) <= avail_px {
                scale
            } else {
                (scale * avail_px / measured as f64).max(0.62)
            };
            let final_px = if (fit_scale - scale).abs() < 1e-6 {
                measured
            } else {
                screen
                    .pixels
                    .as_mut()
                    .unwrap()
                    .measure_label(&t, fit_scale, attr)
            };
            if final_px > 0 && (final_px as f64) <= w * cw as f64 {
                let size = final_px as f64 / cw as f64;
                let top = y + (1.0 - (ch as f64 * fit_scale).round() / ch as f64) / 2.0;
                if screen.draw_pixel_label(
                    &t,
                    x + (w - size) / 2.0,
                    top,
                    fg,
                    opacity,
                    fit_scale,
                    attr,
                ) {
                    return;
                }
            }
        }
    }
    let t_mono = truncate_text(text, room);
    let n_mono = display_width(&t_mono);
    screen.draw_overlay_text(
        x + (w - (n_mono as f64).min(w)) / 2.0,
        y,
        &t_mono,
        fg,
        w.ceil().max(1.0) as usize,
        opacity,
    );
}

/// Left-aligned proportional `Merriweather-Black` (`serif`) or `Tahoma` (`!serif`) pixel label
/// with clean fallback to monospace ANSI text in half-block/minimal mode.
#[allow(clippy::too_many_arguments)]
pub fn label_left(
    screen: &mut ScreenBuffer,
    x: f64,
    y: f64,
    w: f64,
    text: &str,
    fg: i32,
    scale: f64,
    opacity: f64,
    serif: bool,
    bold: bool,
) {
    if w <= 0.0 || text.is_empty() {
        return;
    }
    if screen.pixels.is_some() && !screen.minimal {
        let attr = if serif {
            ATTR_SERIF
        } else if bold {
            ATTR_SANS
        } else {
            ATTR_SANS_REG
        };
        let cw = screen.pixels.as_ref().unwrap().cw as f64;
        let ch = screen.pixels.as_ref().unwrap().ch as f64;
        let max_px = (w * cw).max(cw);
        // Truncate by measured pixel width so proportional text never overflows its column
        let mut s = text.to_string();
        let mut measured = screen.pixels.as_mut().unwrap().measure_label(&s, scale, attr);
        if measured > 0 && measured as f64 > max_px {
            let mut chars: Vec<char> = s.chars().collect();
            let mut fit = false;
            while chars.len() > 1 {
                chars.pop();
                let cand: String = chars.iter().collect::<String>() + "…";
                measured = screen.pixels.as_mut().unwrap().measure_label(&cand, scale, attr);
                if measured > 0 && measured as f64 <= max_px {
                    s = cand;
                    fit = true;
                    break;
                }
            }
            if !fit {
                s = truncate_text(text, w.floor().max(1.0) as usize);
                measured = screen.pixels.as_mut().unwrap().measure_label(&s, scale, attr);
            }
        }
        if measured > 0 && s.chars().count() == display_width(&s) {
            let top = y + (1.0 - (ch * scale).round() / ch) / 2.0;
            if screen.draw_pixel_label(&s, x, top, fg, opacity, scale, attr) {
                return;
            }
        }
    }
    screen.draw_overlay_text(x, y, text, fg, w.floor().max(1.0) as usize, opacity);
}

/// Right-aligned proportional label.
#[allow(clippy::too_many_arguments)]
pub fn label_right(
    screen: &mut ScreenBuffer,
    x: f64,
    y: f64,
    w: f64,
    text: &str,
    fg: i32,
    scale: f64,
    opacity: f64,
    serif: bool,
    bold: bool,
) {
    if w <= 0.0 || text.is_empty() {
        return;
    }
    if screen.pixels.is_some() && !screen.minimal {
        let attr = if serif {
            ATTR_SERIF
        } else if bold {
            ATTR_SANS
        } else {
            ATTR_SANS_REG
        };
        let (cw, ch, measured) = {
            let p = screen.pixels.as_mut().unwrap();
            (p.cw as f64, p.ch as f64, p.measure_label(text, scale, attr))
        };
        if measured > 0 && text.chars().count() == display_width(text) {
            let width_cells = measured as f64 / cw;
            if width_cells <= w {
                let top = y + (1.0 - (ch * scale).round() / ch) / 2.0;
                if screen.draw_pixel_label(text, x + w - width_cells, top, fg, opacity, scale, attr) {
                    return;
                }
            }
        }
    }
    let t = truncate_text(text, w.floor().max(1.0) as usize);
    let tw = display_width(&t) as f64;
    screen.draw_overlay_text(x + (w - tw).max(0.0), y, &t, fg, w.ceil().max(1.0) as usize, opacity);
}

/// Cookie Clicker exact CSS 4-edge bevel (`style.css:770`: `border-color:#ece2b6 #875526 #733726 #dfbc9a`)
/// over a dark `#000`/`#0e0e0e` interior with subtle grain.
#[inline]
fn css_option_bevel_px(
    i: usize,
    j: usize,
    w: usize,
    h: usize,
    bg: i32,
    top_c: i32,
    right_c: i32,
    bot_c: i32,
    left_c: i32,
) -> [u8; 4] {
    if i == 0 || j == 0 || i + 1 == w || j + 1 == h {
        let col = if j == 0 {
            top_c
        } else if j + 1 == h {
            bot_c
        } else if i == 0 {
            left_c
        } else {
            right_c
        };
        return [
            ((col >> 16) & 0xff) as u8,
            ((col >> 8) & 0xff) as u8,
            (col & 0xff) as u8,
            255,
        ];
    }
    if i == 1 || j == 1 || i + 2 == w || j + 2 == h {
        // Subtle inner shadow (`0 0 2px 2px #000 inset`)
        let col = mix(bg, 0x000000, 0.55);
        return [
            ((col >> 16) & 0xff) as u8,
            ((col >> 8) & 0xff) as u8,
            (col & 0xff) as u8,
            245,
        ];
    }
    // Subtle darkNoise-like stipple so buttons match `url(img/darkNoise.jpg)` seamlessly
    let hash = ((i.wrapping_mul(374761393) ^ j.wrapping_mul(668265263)) >> 16) & 7;
    let delta = hash as i32 - 3;
    let r = (((bg >> 16) & 0xff) + delta).clamp(0, 255) as u8;
    let g = (((bg >> 8) & 0xff) + delta).clamp(0, 255) as u8;
    let b = ((bg & 0xff) + delta).clamp(0, 255) as u8;
    [r, g, b, 240]
}

/// Authentic Cookie Clicker `<input>` / `<textarea>` inset well (`style.css:774-784`).
pub fn input_well(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, focused: bool) {
    if w < 1 || screen.minimal || screen.pixels.is_none() {
        return;
    }
    let bg = if focused { 0x181512 } else { MENU.well };
    let (tc, rc, bc, lc) = if focused {
        (0xece2b6, 0xc99c62, 0x875526, 0xdfbc9a)
    } else {
        (0x76715b, 0x442a13, 0x391c13, 0x6f5e4d)
    };
    let key = format!("ccInput/{bg}/{focused}");
    screen.paint_rgba_surface(x, y, w, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
        css_option_bevel_px(i, j, ww, hh, bg, tc, rc, bc, lc)
    });
}

/// Legacy signature kept for minimal/custom callers — renders authentic `style.css` dark framed panel.
pub fn panel(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, h: i32, base: i32, rim: i32) {
    if screen.pixels.is_none() {
        return;
    }
    let key = format!("ccpanel/{base}/{rim}");
    screen.paint_rgba_surface(x, y, w, h, &key, &BlitOpts::default(), |i, j, ww, hh| {
        css_option_bevel_px(i, j, ww, hh, base, 0xece2b6, 0x875526, 0x733726, 0xdfbc9a)
    });
}

/// Choose whole cells for upgrade/achievement crate frame & hit target.
pub fn crate_size(screen: &ScreenBuffer) -> (i32, i32) {
    let ratio = screen.cell_aspect();
    let w = (3.0 / ratio).round().clamp(4.0, 9.0);
    (w as i32, (w * ratio).round().clamp(2.0, 4.0) as i32)
}

pub fn crate_icon_size(screen: &ScreenBuffer, w: i32, h: i32) -> (f64, f64) {
    let ratio = screen.cell_aspect();
    if screen.pixels.is_none() {
        let rows = (h - 1).max(1) as f64;
        return ((rows / ratio).round().min((w - 2) as f64), rows);
    }
    // Real `.crate` is 48x48 icon inside 60x60 `upgradeFrame.png` = exact 0.80 ratio!
    let side = (w as f64).min(h as f64 / ratio) * 0.80;
    (side, side * ratio)
}

/// Render an authentic `upgradeFrame.png` crate in Full pixel mode, or crisp box rim in half-block/minimal mode.
#[allow(clippy::too_many_arguments)]
pub fn crate_box_real(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    enabled: bool,
    hover: bool,
    shadow: bool,
) {
    if screen.minimal {
        let rim = if hover { THEME.text_bright } else if enabled { THEME.gold } else { THEME.border };
        let base = if hover { THEME.bg_hover } else { THEME.bg_panel };
        screen.fill_rect(x, y, w, h, ' ', rim, Some(base), 0);
        screen.draw_v_line(x, y, h, rim, Some(base), '│');
        return;
    }
    if screen.pixels.is_some() {
        screen.draw_upgrade_frame(sprites, x, y, w, h, enabled, hover, shadow);
        return;
    }
    let rim = if shadow {
        if hover { 0xe5a8ff } else if enabled { 0xa864cc } else { 0x4b3b55 }
    } else if hover {
        CLASSIC.ink
    } else if enabled {
        CLASSIC.gold
    } else {
        CLASSIC.rule
    };
    let base = if hover { CLASSIC.hover } else if enabled { 0x382b20 } else { CLASSIC.row };
    let shade = mix(rim, CLASSIC.well, 0.42);
    screen.fill_rect(x, y, w, h, ' ', rim, Some(base), 0);
    screen.draw_h_line(x, y, w, rim, Some(base), '▀');
    screen.draw_h_line(x, y + h - 1, w, shade, Some(base), '▄');
    screen.draw_v_line(x, y, h, rim, Some(base), '▐');
    screen.draw_v_line(x + w - 1, y, h, shade, Some(base), '▌');
}

/// Compatibility helper when `sprites` is not in scope (falls back cleanly to CSS bevel frame).
pub fn crate_box(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, h: i32, base: i32, rim: i32) {
    if screen.minimal {
        screen.fill_rect(x, y, w, h, ' ', rim, Some(base), 0);
        screen.draw_v_line(x, y, h, rim, Some(base), '│');
        return;
    }
    if screen.pixels.is_none() {
        screen.fill_rect(x, y, w, h, ' ', rim, Some(base), 0);
        screen.draw_h_line(x, y, w, rim, Some(base), '▀');
        screen.draw_h_line(x, y + h - 1, w, rim, Some(base), '▄');
        screen.draw_v_line(x, y, h, rim, Some(base), '▌');
        screen.draw_v_line(x + w - 1, y, h, rim, Some(base), '▐');
        return;
    }
    let key = format!("ccCrate/{base}/{rim}");
    screen.paint_rgba_surface(x, y, w, h, &key, &BlitOpts::default(), |i, j, ww, hh| {
        css_option_bevel_px(i, j, ww, hh, base, rim, mix(rim, 0x3b2210, 0.45), 0x4b2414, mix(rim, 0xece2b6, 0.3))
    });
}

/// Authentic REAL horizontal wood bar (`panelHorizontal.png` + `panelGradientLeft/Right.png`).
pub fn divider_real(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, x: i32, y: i32, w: i32) {
    screen.draw_real_wood_bar_h(sprites, x, y, w);
}

/// Subtle `.line` hairline divider (`style.css:1084-1106`):
/// `linear-gradient(to right, rgba(255,255,255,0), rgba(255,255,255,0.25), rgba(255,255,255,0))`.
pub fn hairline(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32) {
    if w < 1 {
        return;
    }
    if screen.minimal || screen.pixels.is_none() {
        screen.draw_h_line(x, y, w, THEME.border, None, '─');
        return;
    }
    screen.paint_rgba_surface(x, y, w, 1, "ccHairline", &BlitOpts::default(), |i, j, ww, hh| {
        let mid = hh / 2;
        let t = (std::f64::consts::PI * (i as f64 + 0.5) / ww.max(1) as f64).sin();
        if j == mid {
            [255, 255, 255, (72.0 * t).round() as u8]
        } else if j + 1 == mid || j == mid + 1 {
            [0, 0, 0, (70.0 * t).round() as u8]
        } else {
            [0, 0, 0, 0]
        }
    });
}

/// Compatibility divider (uses hairline in pixel menus when `sprites` isn't passed).
pub fn divider(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32) {
    if screen.minimal {
        screen.draw_h_line(x, y, w, THEME.border, Some(THEME.bg_panel), '─');
        return;
    }
    if screen.pixels.is_none() {
        screen.draw_wood_bar_h(x, y, w);
        return;
    }
    hairline(screen, x, y, w);
}

#[derive(Clone, Debug)]
pub struct ButtonOpts {
    pub id: String,
    pub active: bool,
    pub disabled: bool,
    pub danger: bool,
    pub primary: bool,
    pub bg: Option<i32>,
    pub fg: Option<i32>,
    pub align_left: bool,
    pub z: i32,
    pub on_click: Option<HitAction>,
    pub tooltip: Option<TooltipSource>,
}

impl Default for ButtonOpts {
    fn default() -> Self {
        Self {
            id: String::new(),
            active: false,
            disabled: false,
            danger: false,
            primary: false,
            bg: None,
            fg: None,
            align_left: false,
            z: 18,
            on_click: None,
            tooltip: None,
        }
    }
}

/// Authentic Cookie Clicker `a.option` / `a.option.smallFancyButton` button (`style.css:315-366, 753-779`):
/// dark `#000`/`darkNoise` fill, exact 4-edge warm bevel (`#ece2b6 #875526 #733726 #dfbc9a`),
/// `.warning` red `#c00`, `.neato`/primary teal-blue, crisp white hover!
pub fn button(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    opts: ButtonOpts,
) {
    if w < 1 {
        return;
    }
    let hover = over(state, x, y, w, 1) && !opts.disabled;
    let base_bg = if screen.minimal {
        if opts.disabled { THEME.bg_button_disabled }
        else if opts.danger { 0x4b2530 }
        else if opts.active { 0x2f506e }
        else if opts.primary { 0x21504c }
        else { BAND }
    } else if screen.pixels.is_none() {
        if opts.disabled { CLASSIC.well }
        else if opts.danger { 0x512633 }
        else if opts.primary { 0x205052 }
        else if opts.active { 0x574128 }
        else { opts.bg.unwrap_or(CLASSIC.row) }
    } else if opts.disabled {
        0x0d0d0d
    } else if opts.danger {
        if hover { 0x260808 } else { 0x140606 }
    } else if opts.primary {
        if hover { 0x0b75a8 } else { 0x06486b }
    } else if let Some(b) = opts.bg {
        b
    } else if opts.active {
        0x26211c
    } else {
        0x0e0e0e
    };
    let bg = if !hover {
        base_bg
    } else if screen.minimal {
        THEME.bg_button_hover
    } else if screen.pixels.is_none() {
        if opts.danger { 0x743346 } else { CLASSIC.hover }
    } else {
        mix(base_bg, 0x383838, 0.35)
    };
    let fg = if opts.disabled {
        if screen.minimal { THEME.text_muted } else if screen.pixels.is_none() { 0x9aaabf } else { 0x666666 }
    } else if opts.danger && !screen.minimal && screen.pixels.is_none() {
        if hover { 0xffffff } else { CORAL }
    } else if hover {
        if opts.danger { 0xff4444 } else { 0xffffff }
    } else if let Some(f) = opts.fg {
        f
    } else if screen.minimal {
        if opts.danger { CORAL } else if opts.primary { MINT } else if opts.active { THEME.text_bright } else { THEME.text }
    } else if screen.pixels.is_none() {
        if opts.active { BRASS } else if opts.primary { MINT } else { CLASSIC.ink }
    } else if opts.danger {
        0xcc2222
    } else if opts.primary {
        0xffffff
    } else if opts.active {
        0xffffff
    } else {
        palette(screen).ink
    };

    if screen.pixels.is_none() || screen.minimal {
        let attr = if opts.active || hover || opts.primary || opts.danger { ATTR_BOLD } else { 0 };
        screen.fill_rect(x, y, w, 1, ' ', fg, Some(bg), 0);
        if opts.align_left {
            let pad = i32::from(display_width(label) < w as usize);
            screen.draw_text(x + pad, y, label, fg, Some(bg), attr, (w - pad) as usize);
        } else {
            screen.draw_centered(x, y, w, label, fg, Some(bg), attr);
        }
    } else {
        let (tc, rc, bc, lc) = if opts.disabled {
            (0x4a453c, 0x2d241c, 0x221814, 0x423a30)
        } else if opts.danger {
            let c = if hover { 0xff3333 } else { 0xcc0000 };
            (c, c, c, c)
        } else if opts.primary {
            let c = if hover { 0x88eeff } else { 0x00ccff };
            (0xece2b6, c, 0x005588, c)
        } else if hover || opts.active {
            (0xffffff, 0xc99c62, 0x995838, 0xf2dcb8)
        } else {
            // Exact style.css:770 `border-color:#ece2b6 #875526 #733726 #dfbc9a`
            (0xece2b6, 0x875526, 0x733726, 0xdfbc9a)
        };
        let key = format!("ccBtn/{bg}/{tc}/{rc}/{bc}/{lc}");
        screen.paint_rgba_surface(x, y, w, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
            css_option_bevel_px(i, j, ww, hh, bg, tc, rc, bc, lc)
        });
        let t = truncate_text(label, (w as f64 * 1.35).ceil() as usize);
        if opts.align_left {
            label_left(screen, x as f64 + 0.6, y as f64, (w as f64 - 1.0).max(1.0), &t, fg, 0.86, 1.0, false, true);
        } else {
            caption(screen, x as f64, y as f64, w as f64, &t, fg, 0.86, 1.0, false);
        }
    }

    if !opts.id.is_empty() || opts.on_click.is_some() || opts.tooltip.is_some() {
        let mut hit = HitRegion::new(opts.id, x, y, w, 1, opts.z);
        if !opts.disabled {
            hit.on_click = opts.on_click;
        }
        hit.tooltip = opts.tooltip;
        screen.add_hit(hit);
    }
}

/// Authentic Cookie Clicker `.menuClose` curved dark corner `×` button (`style.css:1036-1049`).
pub fn menu_close_button(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    close_id: &str,
    close_action: HitAction,
    z: i32,
) {
    let bw = 4;
    let bh = 2;
    let hot = over(state, x, y, bw, bh);
    if screen.minimal || screen.pixels.is_none() {
        screen.draw_text(
            x,
            y,
            "[×]",
            if hot { 0xffffff } else { 0xcccccc },
            Some(if hot { 0x2a2a2a } else { 0x151515 }),
            ATTR_BOLD,
            3,
        );
    } else {
        let key = format!("menuClose/{hot}");
        screen.paint_rgba_surface(x, y, bw, bh, &key, &BlitOpts::default(), |i, j, ww, hh| {
            // Quarter-ellipse `border-bottom-left-radius: 36px` anchored at top-right corner
            let dx = (ww.saturating_sub(1) - i) as f64 / ww.max(1) as f64;
            let dy = j as f64 / hh.max(1) as f64;
            let r = dx.hypot(dy);
            if r > 1.02 {
                return [0, 0, 0, 0];
            }
            if r > 0.94 {
                return [255, 255, 255, if hot { 70 } else { 36 }];
            }
            if hot {
                [42, 42, 42, 210]
            } else {
                [14, 14, 14, 185]
            }
        });
        caption(
            screen,
            x as f64 + 0.5,
            y as f64 + 0.35,
            (bw - 1) as f64,
            "×",
            if hot { 0xffffff } else { 0xcccccc },
            1.15,
            1.0,
            false,
        );
    }
    let mut hit = HitRegion::new(close_id, x, y, bw, bh, z);
    hit.on_click = Some(close_action);
    screen.add_hit(hit);
}

/// Authentic Cookie Clicker `.section` heading (`style.css:140-164`):
/// centered white small-caps `Merriweather-Black` over subtle black center fade +
/// 1px fading white top & bottom hairlines (`rgba(255,255,255,0.25)`).
pub fn section(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, title: &str, fg_opt: Option<i32>) {
    let menu = palette(screen);
    let fg = fg_opt.unwrap_or(if screen.minimal { BRASS } else { 0xffffff });
    if screen.minimal || screen.pixels.is_none() {
        let bg = if screen.minimal { menu.base } else { 0x141414 };
        screen.fill_rect(x, y, w, 1, ' ', fg, Some(bg), 0);
        screen.draw_h_line(x + 1, y, (w - 2).max(0), menu.rule, Some(bg), '─');
        let padded = format!(" {title} ");
        screen.draw_centered(x + 1, y, (w - 2).max(1), &padded, fg, Some(bg), ATTR_BOLD);
        return;
    }
    screen.paint_rgba_surface(x, y, w, 1, "ccSection", &BlitOpts::default(), |i, j, ww, hh| {
        let u = (2.0 * (i as f64 + 0.5) / ww.max(1) as f64 - 1.0).abs();
        let center_fade = (1.0 - u).max(0.0).powi(2);
        if j == 0 || j + 1 == hh {
            // `.section:before` / `.section:after` 1px fading white hairline
            [255, 255, 255, (72.0 * center_fade).round() as u8]
        } else {
            // Subtle dark center glow `rgba(0,0,0,0.5)`
            [0, 0, 0, (128.0 * center_fade).round() as u8]
        }
    });
    let t = truncate_text(title, (w as f64 * 1.3).max(4.0) as usize);
    caption(screen, (x + 1) as f64, y as f64, (w - 2).max(1) as f64, &t, fg, 1.05, 1.0, true);
}

/// Large top menu `.section` title (2 rows tall, matching Options / Statistics / Info top heading)
/// plus the real top-right curved `.menuClose` `×` button (`style.css:140-164, 1036-1049`).
#[allow(clippy::too_many_arguments)]
pub fn banner(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    title: &str,
    close_id: &str,
    close_action: Option<HitAction>,
    z: i32,
) {
    let t = truncate_text(title, (w - 6).max(4) as usize);
    let menu = palette(screen);
    if screen.minimal || screen.pixels.is_none() {
        let bg = if screen.minimal { BAND } else { 0x161616 };
        screen.fill_rect(x, y, w, 2, ' ', menu.gold, Some(bg), 0);
        screen.draw_h_line(x, y + 1, w, menu.rule, Some(if screen.minimal { menu.base } else { bg }), '─');
        if screen.minimal {
            screen.set_cell(x, y, '▌', BRASS, Some(bg), 0);
            screen.draw_text(x + 2, y, title, BRASS, None, ATTR_BOLD, (w - 6).max(1) as usize);
        } else {
            screen.draw_centered(x + 4, y, (w - 8).max(1), &t, 0xffffff, Some(bg), ATTR_BOLD);
        }
        if let Some(act) = close_action {
            menu_close_button(screen, state, x + w - 4, y, close_id, act, z);
        }
        return;
    }
    // Real Cookie Clicker `.section` header: transparent over `darkNoise.jpg`, subtle dark center
    // fade + top/bottom fading white hairlines + large centered white Merriweather-Black title!
    screen.paint_rgba_surface(x, y, w, 2, "ccMenuTitle", &BlitOpts::default(), |i, j, ww, hh| {
        let u = (2.0 * (i as f64 + 0.5) / ww.max(1) as f64 - 1.0).abs();
        let fade = (1.0 - u).max(0.0).powi(2);
        if j == 2 || j + 3 == hh {
            [255, 255, 255, (76.0 * fade).round() as u8]
        } else if j > 2 && j + 3 < hh {
            [0, 0, 0, (128.0 * fade).round() as u8]
        } else {
            [0, 0, 0, 0]
        }
    });
    let scale = if (display_width(&t) as f64) * 1.25 <= (w - 8) as f64 {
        1.42
    } else {
        1.12
    };
    caption(
        screen,
        (x + 4) as f64,
        y as f64 + 0.48,
        (w - 8).max(1) as f64,
        &t,
        0xffffff,
        scale,
        1.0,
        true,
    );
    if let Some(act) = close_action {
        menu_close_button(screen, state, x + w - 4, y, close_id, act, z);
    }
}

/// Authentic Cookie Clicker `.subsection div.title` (`style.css:170-196, 207-216`):
/// left-aligned `Merriweather-Black` heading with left black fade and half-width white hairlines.
pub fn subsection_title(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, title: &str) {
    subsection_title_colored(screen, x, y, w, title, None);
}

pub fn subsection_title_colored(
    screen: &mut ScreenBuffer,
    x: i32,
    y: i32,
    w: i32,
    title: &str,
    fg_opt: Option<i32>,
) {
    if w < 2 {
        return;
    }
    if screen.minimal {
        heading(screen, x + 1, y, w - 2, title);
        return;
    }
    let fg = fg_opt.unwrap_or(0xffffff);
    if screen.pixels.is_none() {
        screen.draw_text(x + 1, y, title, fg, None, ATTR_BOLD, (w - 2).max(1) as usize);
        return;
    }
    screen.paint_rgba_surface(x, y, w, 1, "ccSubsec", &BlitOpts::default(), |i, j, ww, hh| {
        let frac = i as f64 / ww.max(1) as f64;
        if j == 0 || j + 1 == hh {
            if frac <= 0.52 {
                let a = (1.0 - frac / 0.52).max(0.0);
                [255, 255, 255, (64.0 * a).round() as u8]
            } else {
                [0, 0, 0, 0]
            }
        } else if frac <= 0.45 {
            let a = (1.0 - frac / 0.45).max(0.0);
            [0, 0, 0, (125.0 * a).round() as u8]
        } else {
            [0, 0, 0, 0]
        }
    });
    label_left(
        screen,
        x as f64 + 1.4,
        y as f64,
        (w - 2).max(1) as f64,
        title,
        fg,
        0.96,
        1.0,
        true,
        true,
    );
}

/// Authentic Cookie Clicker `#prompt.framed` modal dialog (`style.css:753-858, 2783-2831`):
/// real `darkNoise.jpg` + `shadedBordersSoft.png` + 9-slice `frameBorder.png` +
/// `#ece2b6` Georgia/Merriweather `<h3>` flanked by real `featherLeft.png` & `featherRight.png`!
#[allow(clippy::too_many_arguments)]
pub fn dialog_framed(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
    close_id: &str,
    close_action: Option<HitAction>,
    z: i32,
) {
    if w < 2 || h < 2 {
        return;
    }
    if screen.minimal || screen.pixels.is_none() {
        dialog(screen, state, x, y, w, h, title, close_id, close_action, z);
        return;
    }
    screen.draw_framed_box(sprites, x, y, w, h);
    let t = truncate_text(title, (w - 10).max(4) as usize);
    let cw = screen.pixels.as_ref().unwrap().cw as f64;
    let measured = screen.pixels.as_mut().unwrap().measure_label(&t, 1.08, ATTR_SERIF);
    let text_cells = if measured > 0 {
        measured as f64 / cw
    } else {
        display_width(&t) as f64
    };
    let cx = x as f64 + w as f64 * 0.5;
    // Preserve exact 39x23 aspect ratio of `featherLeft.png` / `featherRight.png` (`style.css:2813-2831`).
    let feather_h = 1.15;
    let feather_w = (feather_h * (39.0 / 23.0) / screen.cell_aspect())
        .min(((w as f64 - 6.0) * 0.25).max(1.8))
        .max(1.8);
    let left_fx = cx - text_cells * 0.5 - feather_w - 0.3;
    let right_fx = cx + text_cells * 0.5 + 0.3;
    if left_fx > x as f64 + 0.5 {
        screen.draw_stretched_tex(
            sprites,
            "featherLeft.png",
            left_fx,
            y as f64 + 0.72,
            feather_w,
            feather_h,
            &BlitOpts::default(),
        );
    }
    if right_fx + feather_w < (x + w) as f64 - 2.5 {
        screen.draw_stretched_tex(
            sprites,
            "featherRight.png",
            right_fx,
            y as f64 + 0.72,
            feather_w,
            feather_h,
            &BlitOpts::default(),
        );
    }
    caption(
        screen,
        (x + 2) as f64,
        y as f64 + 0.8,
        (w - 5).max(1) as f64,
        &t,
        0xece2b6,
        1.08,
        1.0,
        true,
    );
    if let Some(act) = close_action {
        let hot = over(state, x + w - 3, y, 3, 2);
        caption(
            screen,
            (x + w - 3) as f64,
            y as f64 + 0.3,
            2.0,
            "x",
            if hot { 0xffffff } else { 0xcccccc },
            1.0,
            1.0,
            false,
        );
        let mut hit = HitRegion::new(close_id, x + w - 3, y, 3, 2, z);
        hit.on_click = Some(act);
        screen.add_hit(hit);
    }
}

/// Compatibility dialog when `sprites` is not passed (used by custom modals/help).
#[allow(clippy::too_many_arguments)]
pub fn dialog(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
    close_id: &str,
    close_action: Option<HitAction>,
    z: i32,
) {
    let menu = palette(screen);
    let bg = if screen.minimal { menu.base } else { 0x101010 };
    if screen.minimal || screen.pixels.is_none() {
        screen.draw_box(x, y, w, h, menu.rule, bg, !screen.minimal, None, menu.gold);
        banner(screen, state, x, y, w, title, close_id, close_action, z);
        return;
    }
    screen.fill_rect(x, y, w, h, ' ', menu.ink, Some(bg), 0);
    panel(screen, x, y, w, h, bg, 0xece2b6);
    banner(screen, state, x, y, w, title, close_id, close_action, z);
}

pub struct TabChoice<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub short: &'a str,
    pub action: HitAction,
}

#[allow(clippy::too_many_arguments)]
pub fn tabs(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    choices: &[TabChoice<'_>],
    current: &str,
    prefix: &str,
    secondary: bool,
) {
    if choices.is_empty() || w < 1 {
        return;
    }
    let full_sum: usize = choices.iter().map(|c| display_width(c.label) + 1).sum();
    let compact = full_sum > w as usize;
    let labels: Vec<&str> = choices
        .iter()
        .map(|c| if compact && !c.short.is_empty() { c.short } else { c.label })
        .collect();
    let label_sum: i32 = labels.iter().map(|l| display_width(l) as i32).sum();
    let separators = choices.len() as i32 - 1;
    let gap = i32::from(screen.minimal && w >= label_sum + separators);
    let mut left = x;
    let mut spare = w - label_sum - gap * separators;
    for (i, c) in choices.iter().enumerate() {
        let rem = (choices.len() - i) as i32;
        let pad = spare.div_euclid(rem);
        let n = (display_width(labels[i]) as i32 + pad).max(1);
        let is_act = current == c.id;
        button(
            screen,
            state,
            left,
            y,
            n,
            labels[i],
            ButtonOpts {
                id: format!("{prefix}{}", c.id),
                active: is_act,
                bg: if secondary {
                    Some(if is_act { 0x26211c } else { 0x0d0d0d })
                } else {
                    None
                },
                fg: if secondary {
                    Some(if is_act { 0xffffff } else { MENU.muted })
                } else {
                    None
                },
                on_click: Some(c.action.clone()),
                ..Default::default()
            },
        );
        spare -= pad;
        left += n;
        if gap != 0 && rem > 1 {
            screen.set_cell(left, y, '│', RULE, Some(BAND), 0);
            left += 1;
        }
    }
}

/// Authentic Cookie Clicker `a.option.smallFancyButton.prefButton` + `.listing label` row
/// (`style.css:232-251, 795-810`)!
/// Left side: dark `#000`/`darkNoise` framed button with warm bevel & glowing cyan-blue LED dot
/// (dim gray when OFF). Right side: optional muted description label.
/// ZERO fake green iOS toggle switches!
#[allow(clippy::too_many_arguments)]
pub fn pref_row(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    desc: &str,
    on: bool,
    id: &str,
    on_click: HitAction,
) -> bool {
    if w < 4 {
        return false;
    }
    if let HitAction::TogglePref(key) = &on_click {
        if let Some(reason) = crate::ui::state::unavailable_pref(key, state.effective_display) {
            let menu = palette(screen);
            let bg = if y % 2 != 0 { menu.row } else { menu.base };
            screen.fill_rect(x, y, w, 1, ' ', menu.muted, Some(bg), 0);
            let status = if w >= 24 { "N/A" } else { "—" };
            let status_w = display_width(status) as i32;
            let label_w = (w - status_w - 3).clamp(1, 20);
            screen.draw_text(x + 1, y, label, menu.muted, None, 0, label_w as usize);
            screen.draw_text(x + 2 + label_w, y, status, menu.muted, None, 0, status_w as usize);
            let rest = w - label_w - status_w - 4;
            if rest > 0 {
                screen.draw_text(x + w - rest, y, reason, menu.muted, None, 0, rest as usize);
            }
            let mut hit = HitRegion::new(id, x, y, w, 1, 17);
            hit.tooltip = Some(TooltipSource::Static(reason.into()));
            screen.add_hit(hit);
            return false;
        }
    }
    let btn_w = if screen.minimal || screen.pixels.is_none() {
        if desc.is_empty() || w < 38 {
            w.min(28).min((w - 2).max(2))
        } else {
            (w / 2).clamp(20, 27).min((w - 2).max(2))
        }
    } else if desc.is_empty() || w < 36 {
        w.min(25).min((w - 2).max(2))
    } else {
        // Real `a.option.smallFancyButton` (`style.css:801-806`): compact left button fitting longest pref label
        (w * 2 / 5).clamp(18, 25).min((w - 2).max(2))
    };
    let hot = over(state, x + 1, y, btn_w, 1) || (screen.minimal && over(state, x, y, w, 1));
    if screen.minimal || screen.pixels.is_none() {
        let menu = palette(screen);
        let bg = if hot { menu.hover } else if y % 2 != 0 { menu.row } else { menu.base };
        screen.fill_rect(x, y, w, 1, ' ', menu.ink, Some(bg), 0);
        let status = if on { "ON" } else { "OFF" };
        if screen.minimal {
            let width = if desc.is_empty() || w < 38 { w - 1 } else { btn_w };
            screen.draw_text(x + 1, y, label, menu.ink, None, 0, (width - 6).max(0) as usize);
            let (ink, fill) = if on { (MINT, 0x1a433f) } else { (menu.muted, THEME.bg_deep) };
            screen.fill_rect(x + width - 4, y, 4, 1, ' ', ink, Some(fill), 0);
            screen.draw_centered(x + width - 4, y, 4, status, ink, None, ATTR_BOLD);
        } else {
            let btn_text = format!("[{label} {status}]");
            screen.draw_text(
                x + 1, y, &btn_text,
                if hot { 0xffffff } else if on { 0xece2b6 } else { menu.muted },
                Some(bg), if on || hot { ATTR_BOLD } else { 0 }, (btn_w - 1).max(1) as usize,
            );
        }
        if !desc.is_empty() && w > btn_w + 3 && (!screen.minimal || w >= 38) {
            screen.draw_text(
                x + btn_w + 1,
                y,
                desc,
                menu.muted,
                Some(bg),
                0,
                (w - btn_w - 2).max(1) as usize,
            );
        }
    } else {
        let bg = if hot { 0x1e1e1e } else if on { 0x0f0f0f } else { 0x0b0b0b };
        let (tc, rc, bc, lc) = if hot {
            (0xffffff, 0xc99c62, 0x995838, 0xf2dcb8)
        } else if on {
            (0xece2b6, 0x875526, 0x733726, 0xdfbc9a)
        } else {
            (0x76715b, 0x442a13, 0x391c13, 0x6f5e4d)
        };
        let key = format!("prefBtn/{bg}/{on}/{hot}");
        screen.paint_rgba_surface(x + 1, y, btn_w, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
            let mut px = css_option_bevel_px(i, j, ww, hh, bg, tc, rc, bc, lc);
            // `.prefButton:after` glowing blue-white LED dot on right edge (`right: 3px`)
            let cx = ww.saturating_sub(6) as f64;
            let cy = hh as f64 * 0.5;
            let d = (i as f64 - cx).hypot(j as f64 - cy);
            if on {
                if d < 1.9 {
                    px = [255, 255, 255, 255];
                } else if d < 5.5 {
                    let g = (1.0 - (d - 1.9) / 3.6).powi(2);
                    px[0] = (px[0] as f64 + 60.0 * g).min(255.0) as u8;
                    px[1] = (px[1] as f64 + 215.0 * g).min(255.0) as u8;
                    px[2] = (px[2] as f64 + 255.0 * g).min(255.0) as u8;
                    px[3] = 255;
                }
            } else if d < 2.0 {
                px = [72, 72, 72, 235];
            }
            px
        });
        let text = format!("{label} {}", if on { "ON" } else { "OFF" });
        let fg = if hot {
            0xffffff
        } else if on {
            0xdddddd
        } else {
            0x7a7a7a
        };
        label_right(
            screen,
            (x + 1) as f64,
            y as f64,
            (btn_w as f64 - 1.3).max(1.0),
            &text,
            fg,
            0.80,
            if on || hot { 1.0 } else { 0.72 },
            true,
            true,
        );
        if !desc.is_empty() && w > btn_w + 4 {
            let dx = x + btn_w + 2;
            let dw = (w - btn_w - 3).max(1);
            let label_txt = format!("({desc})");
            // `.listing label` (`style.css:247-250`): muted Tahoma + subtle dashed bottom underline
            let cw = screen.pixels.as_ref().map(|p| p.cw).unwrap_or(10);
            let measured = screen
                .pixels
                .as_mut()
                .map(|p| p.measure_label(&label_txt, 0.78, ATTR_SANS_REG))
                .unwrap_or(0);
            let ul_w = if measured > 0 {
                ((measured as f64 / cw as f64).ceil() as i32 + 1).min(dw).max(1)
            } else {
                dw
            };
            screen.paint_rgba_surface(dx, y, ul_w, 1, "ccLabelDash", &BlitOpts::default(), |i, j, _, hh| {
                if j + 1 == hh && (i / 3) % 2 == 0 {
                    [255, 255, 255, 48]
                } else {
                    [0, 0, 0, 0]
                }
            });
            label_left(
                screen,
                dx as f64,
                y as f64,
                dw as f64,
                &label_txt,
                0x8f8f8f,
                0.78,
                0.85,
                false,
                false,
            );
        }
    }
    let hit_w = if screen.minimal || screen.pixels.is_none() { w } else { btn_w + 1 };
    let mut hit = HitRegion::new(id, x, y, hit_w, 1, 17);
    hit.on_click = Some(on_click);
    screen.add_hit(hit);
    hot
}

/// Authentic Cookie Clicker `.sliderBox` (`style.css:860-912`):
/// 2-row compact dark framed box with label + `%` on row 0 and `#999` track + `#ccc` thumb on row 1.
#[allow(clippy::too_many_arguments)]
pub fn slider_box(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    x: i32,
    y: i32,
    w: i32,
    music: bool,
) {
    if w < 10 {
        return;
    }
    let value = (if music { g.volume_music } else { g.volume }).round() as i32;
    let id = if music { "volMusic" } else { "vol" };
    let label = if music { "Volume (music)" } else { "Volume" };
    let pct_str = format!("{value}%");
    let hot = over(state, x, y, w, 2);

    if screen.pixels.is_none() || screen.minimal {
        let bg = if hot { 0x1e1e1e } else { 0x101010 };
        screen.fill_rect(x, y, w, 2, ' ', MENU.ink, Some(bg), 0);
        screen.draw_text(x + 1, y, label, 0xcccccc, Some(bg), ATTR_BOLD, (w - 6).max(1) as usize);
        screen.draw_right(x + w - 5, y, 4, &pct_str, 0xcccccc, Some(bg), ATTR_BOLD);
        screen.draw_progress_bar(x + 1, y + 1, (w - 2).max(1), value as f64 / 100.0, 0xaaaaaa, 0x333333);
    } else {
        let key = format!("ccSliderBox/{value}/{hot}");
        screen.paint_rgba_surface(x, y, w, 2, &key, &BlitOpts::default(), |i, j, ww, hh| {
            let mut px = css_option_bevel_px(i, j, ww, hh, 0x0b0b0b, 0xece2b6, 0x875526, 0x733726, 0xdfbc9a);
            let pad_x = 8usize;
            let track_w = ww.saturating_sub(pad_x * 2).max(1);
            let cy = hh as f64 * 0.72;
            let track_r = (hh as f64 * 0.12).clamp(2.5, 5.0);
            let thumb_rx = (hh as f64 * 0.14).clamp(3.0, 6.0);
            let thumb_ry = (hh as f64 * 0.18).clamp(4.0, 7.0);
            let cx = pad_x as f64 + (track_w as f64) * (value as f64 / 100.0);
            let dy = (j as f64 - cy).abs();
            if i >= pad_x && i + pad_x < ww && dy <= track_r {
                let shade = if (j as f64) <= cy { 0x80 } else { 0xa2 };
                px = [shade, shade, shade, 255];
            }
            if (i as f64 - cx).abs() <= thumb_rx && dy <= thumb_ry {
                let top_h = (j as f64) < cy;
                let v = if hot {
                    if top_h { 255 } else { 235 }
                } else if top_h {
                    225
                } else {
                    188
                };
                px = [v, v, v, 255];
            }
            px
        });
        label_left(screen, x as f64 + 0.8, y as f64 + 0.08, (w - 6).max(2) as f64, label, 0xcccccc, 0.82, 1.0, false, true);
        label_right(screen, (x + w - 6) as f64, y as f64 + 0.08, 5.2, &pct_str, 0xcccccc, 0.82, 1.0, false, true);
    }

    let slide_x = x + 1;
    let slide_len = (w - 2).max(1);
    let mut hit = HitRegion::new(format!("{id}Track"), x, y, w, 2, 18);
    hit.on_click = Some(HitAction::SlideVolume {
        start_x: slide_x,
        len: slide_len,
        music,
    });
    hit.on_wheel = Some(WheelAction::Volume { music });
    screen.add_hit(hit);
}

/// Renders a single `RichLine` using proportional Tahoma in Full pixel mode,
/// falling back to `draw_rich_lines` in Minimal/Classic mode.
pub fn draw_menu_rich_line(
    screen: &mut ScreenBuffer,
    rl: &RichLine,
    x: i32,
    y: i32,
    max_w: i32,
    fallback_bg: Option<i32>,
) {
    if screen.minimal || screen.pixels.is_none() {
        draw_rich_lines(screen, std::slice::from_ref(rl), x, y, max_w, 1, fallback_bg, 0);
        return;
    }
    match rl {
        RichLine::Divider => hairline(screen, x, y, max_w),
        RichLine::Spans(spans) => {
            let cw = screen.pixels.as_ref().map(|p| p.cw as f64).unwrap_or(10.0);
            let mut cx = x as f64;
            let right_edge = (x + max_w) as f64;
            let scale = 0.82;
            for sp in spans {
                if sp.text.is_empty() || cx >= right_edge {
                    continue;
                }
                let attr = if (sp.attr & ATTR_BOLD) != 0 { ATTR_SANS } else { ATTR_SANS_REG };
                let rem_cells = (right_edge - cx).max(0.0);
                let px_w = screen
                    .pixels
                    .as_mut()
                    .map(|p| p.measure_label(&sp.text, scale, attr))
                    .unwrap_or(0);
                let col = if sp.fg == THEME.text { 0xcccccc } else { sp.fg };
                if px_w > 0 && (px_w as f64 / cw) <= rem_cells + 0.5 {
                    let top = y as f64 + 0.08;
                    if screen.draw_pixel_label(&sp.text, cx, top, col, 1.0, scale, attr) {
                        cx += px_w as f64 / cw;
                        continue;
                    }
                }
                let t = truncate_text(&sp.text, (rem_cells * 1.25).floor().max(1.0) as usize);
                if screen.draw_pixel_label(&t, cx, y as f64 + 0.08, col, 1.0, scale, attr) {
                    let tw = screen
                        .pixels
                        .as_mut()
                        .map(|p| p.measure_label(&t, scale, attr))
                        .unwrap_or(0);
                    cx += tw as f64 / cw;
                }
            }
        }
    }
}

/// Compatibility wrapper delegating straight to `pref_row`.
#[allow(clippy::too_many_arguments)]
pub fn switch_row(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    on: bool,
    id: &str,
    on_click: HitAction,
) -> bool {
    pref_row(screen, state, x, y, w, label, "", on, id, on_click)
}

/// Authentic Cookie Clicker `.sliderBox` + `input[type=range]` (`style.css:860-912`):
/// dark framed box with `#999` track & `#ccc`/`#fff` thumb.
pub fn volume_row(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    x: i32,
    y: i32,
    w: i32,
    music: bool,
) {
    if w < 14 {
        return;
    }
    let value = (if music { g.volume_music } else { g.volume }).round() as i32;
    let id = if music { "volMusic" } else { "vol" };
    let label = if music { "Volume (Music)" } else { "Volume" };
    let bg = palette(screen).base;
    let start = x + if screen.minimal { 10.min(w - 8) } else { 19.min((w / 3).max(8)) };
    let length = if screen.minimal { (w - (start - x) - 8).max(1) } else { (w - (start - x) - 9).max(3) };

    if screen.minimal || screen.pixels.is_none() {
        let label = if !screen.minimal { label } else if music { "Music" } else { "Sound" };
        screen.draw_text(x + 1, y, label, palette(screen).ink, Some(bg), ATTR_BOLD, (start - x - 4).max(4) as usize);
        screen.draw_right(x + w - 5, y, 4, &format!("{value}%"), palette(screen).gold, Some(bg), ATTR_BOLD);
        if screen.minimal {
            meter(screen, start, y, length, value as f64 / 100.0, SKY);
        } else {
            screen.draw_progress_bar(start, y, length, value as f64 / 100.0, 0xaaaaaa, 0x333333);
        }
    } else {
        label_left(
            screen,
            (x + 1) as f64,
            y as f64,
            (start - x - 4).max(4) as f64,
            label,
            0xcccccc,
            0.84,
            1.0,
            false,
            true,
        );
        label_right(
            screen,
            (x + w - 6) as f64,
            y as f64,
            5.0,
            &format!("{value}%"),
            0xcccccc,
            0.84,
            1.0,
            false,
            true,
        );
        let hot = over(state, start, y, length, 1);
        let key = format!("ccSlider/{value}/{hot}");
        screen.paint_rgba_surface(start, y, length, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
            let mut px = css_option_bevel_px(i, j, ww, hh, 0x0c0c0c, 0xece2b6, 0x875526, 0x733726, 0xdfbc9a);
            let pad_x = 6usize;
            let track_w = ww.saturating_sub(pad_x * 2).max(1);
            let thumb_r = (hh as f64 * 0.28).clamp(3.0, 6.0);
            let cx = pad_x as f64 + (track_w as f64) * (value as f64 / 100.0);
            let cy = hh as f64 * 0.5;
            let dy = (j as f64 - cy).abs();
            // Track (`#999` rounded bar, `height: 12px` scaled)
            if i >= pad_x && i + pad_x < ww && dy <= thumb_r * 0.72 {
                let shade = if j as f64 <= cy { 0x7a } else { 0x9c };
                px = [shade, shade, shade, 255];
            }
            // Thumb (`#ccc` -> `#fff` on hover, inset white shine)
            if (i as f64 - cx).abs() <= thumb_r && dy <= thumb_r {
                let top_h = (j as f64) < cy;
                let v = if hot {
                    if top_h { 255 } else { 235 }
                } else if top_h {
                    220
                } else {
                    185
                };
                px = [v, v, v, 255];
            }
            px
        });
    }

    button(
        screen,
        state,
        start - 3,
        y,
        3,
        "-",
        ButtonOpts {
            id: format!("{id}Down"),
            on_click: Some(if music {
                HitAction::AdjustVolumeMusic(-10)
            } else {
                HitAction::AdjustVolume(-10)
            }),
            ..Default::default()
        },
    );
    button(
        screen,
        state,
        start + length,
        y,
        3,
        "+",
        ButtonOpts {
            id: format!("{id}Up"),
            on_click: Some(if music {
                HitAction::AdjustVolumeMusic(10)
            } else {
                HitAction::AdjustVolume(10)
            }),
            ..Default::default()
        },
    );
    let mut hit = HitRegion::new(format!("{id}Slider"), start, y, length, 1, 18);
    let slide = HitAction::SlideVolume {
        start_x: start,
        len: length,
        music,
    };
    hit.on_click = Some(slide.clone());
    hit.on_slide = Some(slide);
    hit.on_wheel = Some(WheelAction::Volume { music });
    screen.add_hit(hit);
}
