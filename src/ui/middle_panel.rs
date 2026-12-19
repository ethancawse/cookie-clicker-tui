//! Center column: navigation, news, building rows, minigames and menus.

use cookie_engine::data::{
    AchievPool, Pool, ACHIEVEMENTS, BUILDINGS, DRAGON_AURAS, DRAGON_LEVELS, GARDEN_PLANTS, MILKS,
    PANTHEON_GODS, SANTA_LEVELS, SEASONS, UPDATE_LOG, UPGRADES,
};
use cookie_engine::state::upgrade_id_by_name;
use cookie_engine::loc::LANGS;
use cookie_engine::GameState;

use crate::tui::richtext::{parse_rich_html, strip_html};
use crate::tui::screen::{
    display_width, is_wide_codepoint, lerp_color, truncate_text, wrap_text_lines, BlitOpts,
    DisplayMode, FullStatus, GfxProtocol, HitAction, HitRegion, ScreenBuffer, TooltipSource,
    WheelAction, ATTR_BOLD, ATTR_ITALIC, ATTR_SANS, ATTR_SANS_REG, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{
    building_name, fmt, fmt_time, get_building_badge, get_milk_visual, get_pending_prestige, milk_color, ASCENSION_MODES,
};
use crate::ui::menu_style::{
    banner, button, caption, crate_box_real, crate_icon_size, crate_size, divider_real,
    draw_menu_rich_line, label_left, label_right, over, palette, pref_row, section, slider_box,
    subsection_title, subsection_title_colored, tabs, volume_row, ButtonOpts, TabChoice, CLASSIC, MENU,
};
use crate::ui::minimal::{amount, heading, meter, pair, BAND, BRASS, MINT, RULE, SKY};
use crate::ui::state::{DioramaPic, InfoCache, InfoRow, PanelRect, UiState};

pub struct LumpFrames {
    pub base: [u16; 2],
    pub next: [u16; 2],
    pub alpha: f64,
}

pub fn lump_frames(g: &GameState, now: f64) -> LumpFrames {
    let progress = (7.0 * (now - g.lump_t) / g.lump_overripe_age.max(1.0)).min(6.0);
    if progress < 0.0 {
        return LumpFrames {
            base: [17, 5],
            next: [17, 5],
            alpha: 0.0,
        };
    }
    let phase = progress.floor() as usize;
    let icon = |i: usize| -> [u16; 2] {
        let kind = g.lump_current_type as usize;
        let revealed = i >= if kind == 1 { 6 } else { 4 };
        const ROWS: [u16; 5] = [14, 15, 16, 17, 27];
        [
            (23 + i) as u16,
            if revealed { *ROWS.get(kind).unwrap_or(&14) } else { 14 },
        ]
    };
    LumpFrames {
        base: icon(phase.min(5)),
        next: icon((phase + 1).min(6)),
        alpha: if phase == 6 { 1.0 } else { progress - phase as f64 },
    }
}

pub(crate) fn romanize(mut n: usize) -> String {
    if n == 0 {
        return "0".to_string();
    }
    const TABLE: &[(usize, &str)] = &[
        (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"),
        (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
        (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"),
    ];
    let mut out = String::new();
    for &(val, sym) in TABLE {
        while n >= val {
            out.push_str(sym);
            n -= val;
        }
    }
    out
}

fn parse_quote_ticker(raw: &str) -> Option<(String, String)> {
    let q_start = raw.find("<q>")?;
    let q_end = raw[q_start + 3..].find("</q>")? + q_start + 3;
    let quote = strip_html(&raw[q_start + 3..q_end])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let sig = if let Some(s_start) = raw.find("<sig>") {
        let s_end = raw[s_start + 5..]
            .find("</sig>")
            .map(|p| s_start + 5 + p)
            .unwrap_or(raw.len());
        strip_html(&raw[s_start + 5..s_end])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        String::new()
    };
    Some((quote, sig))
}

#[allow(clippy::too_many_arguments)]
fn draw_panel_menu_button(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    col: usize,
    base_row: usize,
    label: &str,
    id: &str,
    hover: bool,
    active: bool,
    on_click: HitAction,
) {
    let lit = hover || active;
    if !screen.minimal && screen.pixels.is_some() {
        // Real `panelMenu3.png` (200x192): rows 0/1 normal, rows 2/3 lit (`style.css:1424-1456`)
        let row = if lit { base_row + 2 } else { base_row };
        screen.draw_panel_menu_plank(sprites, x, y, w, h, col, row);
        caption(
            screen,
            x as f64,
            y as f64 + 0.5,
            w as f64,
            label,
            if lit { 0xffffff } else { 0x999999 },
            if w >= 9 { 1.12 } else { 0.96 },
            1.0,
            true,
        );
    } else {
        let bg = if hover { CLASSIC.hover } else if active { 0x574128 } else { CLASSIC.row };
        let ink = if active { BRASS } else { CLASSIC.ink };
        screen.fill_rect(x, y, w, h, ' ', ink, Some(bg), 0);
        screen.draw_centered(x, y, w, label, ink, None, ATTR_BOLD);
        screen.draw_h_line(x + 1, y + 1, w - 2, if lit { BRASS } else { CLASSIC.rule }, None, '─');
    }
    let mut hit = HitRegion::new(id, x, y, w, h, 18);
    hit.on_click = Some(on_click);
    screen.add_hit(hit);
}

fn format_compact_prestige(n: f64) -> String {
    if n >= 1e15 {
        format!("{:.0e}", n).replace("e+", "e")
    } else if n >= 1e12 {
        format!("{:.0}T", n / 1e12)
    } else if n >= 1e9 {
        format!("{:.0}B", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.0}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0}K", n / 1e3)
    } else {
        format!("{:.0}", n)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_navigation(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    side_w: i32,
    pending: f64,
    progress: f64,
) {
    let (x, cur_y, w) = (rect.x, rect.y, rect.w);
    if screen.minimal || side_w == 0 {
        let legacy = if w >= 35 { format!("Legacy {:.0}%", progress * 100.0) } else { "Legacy".into() };
        let labels = if w >= 25 { ["Options", "Stats", "Info", legacy.as_str()] }
            else if w >= 22 { ["Opts", "Stats", "Info", "Legacy"] }
            else if w >= 17 { ["Opt", "Stat", "Info", "Asc"] }
            else if w >= 15 { ["Opt", "Stat", "Info", "A"] }
            else { ["O", "T", "I", "A"] };
        let actions = [("navPrefs", "prefs"), ("navStats", "stats"), ("navLog", "log"), ("navLegacy", "")];
        let label_w = labels.iter().map(|s| s.len() as i32).sum::<i32>();
        let gap = i32::from(w >= label_w + 3);
        let mut spare = (w - 3 * gap - label_w).max(0);
        screen.draw_h_line(x, cur_y, w, RULE, Some(BAND), '│');
        let mut left = x;
        for (i, (id, menu)) in actions.into_iter().enumerate() {
            let label = labels[i];
            let rem_w = (x + w - left).max(1);
            let pad = spare / (4 - i as i32);
            let width = (label.len() as i32 + pad).min(rem_w).max(1);
            let ascend = menu.is_empty();
            button(screen, state, left, cur_y, width, label, ButtonOpts {
                id: id.into(),
                active: !ascend && g.on_menu == menu,
                fg: ascend.then_some(if pending > 0.0 { MINT } else { SKY }),
                on_click: Some(if ascend { HitAction::OpenAscendPrompt } else { HitAction::ShowMenu(menu.into()) }),
                tooltip: ascend.then_some(TooltipSource::Ascend),
                ..Default::default()
            });
            left += width + gap;
            spare -= pad;
        }
        return;
    }

    let mouse = state.mouse;
    let header_h = 4;
    let right_x = x + w - side_w;

    // REAL `#comments` header backdrop: `darkNoise.jpg` + `shadedBorders.png` (`style.css:1726-1737`)
    let hdr_bg = 0x0f0f0f;
    screen.fill_rect(x, cur_y, w, header_h, ' ', THEME.text, Some(hdr_bg), 0);
    if screen.pixels.is_some() {
        screen.draw_tiled_bg(
            sprites,
            "darkNoise.jpg",
            x,
            cur_y,
            w,
            header_h,
            0,
            0,
            0.05,
            Some("shadedBorders.png"),
        );
    }

    // REAL `panelMenu3.png` carved wooden corner planks (`style.css:1424-1456`)
    draw_panel_menu_button(
        screen,
        sprites,
        x,
        cur_y,
        side_w,
        2,
        0,
        0,
        "Options",
        "navPrefs",
        mouse.x >= x && mouse.x < x + side_w && mouse.y >= cur_y && mouse.y < cur_y + 2,
        g.on_menu == "prefs",
        HitAction::ShowMenu("prefs".to_string()),
    );
    draw_panel_menu_button(
        screen,
        sprites,
        x,
        cur_y + 2,
        side_w,
        2,
        0,
        1,
        "Stats",
        "navStats",
        mouse.x >= x && mouse.x < x + side_w && mouse.y >= cur_y + 2 && mouse.y < cur_y + 4,
        g.on_menu == "stats",
        HitAction::ShowMenu("stats".to_string()),
    );
    draw_panel_menu_button(
        screen,
        sprites,
        right_x,
        cur_y,
        side_w,
        2,
        1,
        0,
        "Info",
        "navLog",
        mouse.x >= right_x && mouse.x < right_x + side_w && mouse.y >= cur_y && mouse.y < cur_y + 2,
        g.on_menu == "log",
        HitAction::ShowMenu("log".to_string()),
    );

    // Legacy plank (`panelMenu3.png` col 1, row 1/3) + REAL `prestigeBar.jpg` + `prestigeBarCap.png`
    let leg_hover =
        mouse.x >= right_x && mouse.x < right_x + side_w && mouse.y >= cur_y + 2 && mouse.y < cur_y + 4;
    if screen.pixels.is_some() {
        screen.draw_panel_menu_plank(
            sprites,
            right_x,
            cur_y + 2,
            side_w,
            2,
            1,
            if leg_hover { 3 } else { 1 },
        );
        caption(
            screen,
            right_x as f64,
            cur_y as f64 + 2.15,
            side_w as f64,
            "Legacy",
            if leg_hover { 0xffffff } else if pending > 0.0 { 0xd8f4ff } else { 0xb5b5b5 },
            if side_w >= 9 { 1.10 } else { 0.96 },
            1.0,
            true,
        );
        screen.draw_real_prestige_bar(
            sprites,
            right_x as f64 + 0.4,
            (cur_y + 3) as f64,
            (side_w as f64 - 0.8).max(2.0),
            progress,
        );
    } else {
        let leg_bg = if leg_hover { CLASSIC.hover } else { CLASSIC.row };
        screen.fill_rect(right_x, cur_y + 2, side_w, 2, ' ', THEME.text_bright, Some(leg_bg), 0);
        screen.draw_centered(
            right_x,
            cur_y + 2,
            side_w,
            "Legacy",
            if pending > 0.0 { THEME.heavenly } else if leg_hover { THEME.text_bright } else { 0xd9ccb8 },
            None,
            ATTR_BOLD,
        );
        let meter_filled = (progress * side_w as f64).round() as i32;
        for i in 0..side_w {
            screen.set_cell(
                right_x + i,
                cur_y + 3,
                '▄',
                if i < meter_filled { 0x5cd6ff } else { 0x132233 },
                Some(leg_bg),
                0,
            );
        }
        screen.draw_v_line(x + side_w, cur_y, header_h, 0x4f351e, Some(hdr_bg), '│');
        screen.draw_v_line(right_x - 1, cur_y, header_h, 0x4f351e, Some(hdr_bg), '│');
    }
    let mut leg_hit = HitRegion::new("navLegacy", right_x, cur_y + 2, side_w, 2, 18);
    leg_hit.on_click = Some(HitAction::OpenAscendPrompt);
    leg_hit.tooltip = Some(TooltipSource::Ascend);
    screen.add_hit(leg_hit);
}

pub fn render_middle_panel<F>(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    render_minigame: F,
) where
    F: FnMut(&mut ScreenBuffer, &mut UiState, &GameState, &mut SpriteAtlas, usize, PanelRect),
{
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let mouse = state.mouse;
    let has_px = screen.pixels.is_some();
    let classic = !screen.minimal && !has_px;
    let bg = if classic { CLASSIC.base } else { THEME.bg_panel };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    screen.push_clip(x, y, w, h);

    // Move the tabs above the news before the side buttons squeeze it to a few words.
    let side_w = if classic && w < 46 { 0 } else {
        (w / 5).clamp(if has_px { 5 } else { 6 }, 12).min(((w - 2).max(2)) / 2)
    };
    let (pending, progress, _) = get_pending_prestige(g);
    render_navigation(screen, state, g, sprites, rect, side_w, pending, progress);
    let (mut cur_y, header_h, inset) = if screen.minimal {
        (y + 1, if h >= 23 { 3 } else { 2 }, 1)
    } else if side_w == 0 {
        (y + 1, 3, 1)
    } else { (y, 4, side_w + 1) };
    let tick_x = x + inset;
    let tick_w = (w - 2 * inset).max(1);
    let right_x = tick_x + tick_w + 1;

    // Center News Ticker (`#commentsText` sits cleanly over `darkNoise.jpg` + `shadedBorders.png`,
    // in `Merriweather-Black` white or `#ade000` Fortune green + inline `[29, 8]` sparkle — `style.css:118, 1738-1795`)
    let is_fortune = g
        .ticker_effect
        .as_ref()
        .map(|(t, _)| t == "fortune" || t == "fortuneGC" || t == "fortuneCPS")
        .unwrap_or(false);
    let raw_ticker = if g.ticker.is_empty() {
        "You feel like making cookies. But nobody wants to eat your cookies."
    } else {
        g.ticker.as_str()
    };
    let ticker_text: String = if let Some((quote, sig)) = parse_quote_ticker(raw_ticker) {
        if sig.is_empty() {
            format!("\"{quote}\"")
        } else {
            format!("\"{quote}\" — {sig}")
        }
    } else {
        strip_html(raw_ticker)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let ticker_hover = mouse.x >= tick_x && mouse.x < tick_x + tick_w && mouse.y >= cur_y && mouse.y < cur_y + header_h;
    let tick_bg = if is_fortune {
        if ticker_hover { 0x1c5927 } else { 0x103818 }
    } else if ticker_hover {
        THEME.bg_hover
    } else if screen.minimal {
        THEME.bg_panel
    } else if classic {
        CLASSIC.base
    } else {
        THEME.bg_header
    };
    let tick_fg = if is_fortune {
        if ticker_hover { 0xd2ff00 } else { 0xade000 }
    } else if ticker_hover {
        0xffffff
    } else if screen.minimal {
        0xc4d7e9
    } else {
        0xeaeaea
    };

    if screen.minimal || !has_px {
        screen.fill_rect(tick_x, cur_y, tick_w, header_h, ' ', tick_fg, Some(tick_bg), 0);
    }

    let disp_text = if is_fortune && (screen.minimal || !has_px) {
        format!("* FORTUNE: {ticker_text} *")
    } else {
        ticker_text.clone()
    };
    let fortune_icon_cells = if is_fortune && has_px && !screen.minimal && tick_w >= 8 { 2 } else { 0 };
    let text_x = tick_x + fortune_icon_cells;
    let text_w = (tick_w - fortune_icon_cells).max(1);
    let has_heralds = g.has("Heralds");
    let has_ticker_footer = pending > 0.0 || has_heralds;
    let max_tick_lines = if has_ticker_footer { header_h - 1 } else { header_h } as usize;
    if state.last_ticker != disp_text {
        state.old_ticker = std::mem::replace(&mut state.last_ticker, disp_text.clone());
        state.ticker_start_t = g.t;
    }
    let anim = if !screen.minimal && g.prefs.fancy && !state.old_ticker.is_empty() {
        (g.t.saturating_sub(state.ticker_start_t) as f64 / 12.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let shown = if anim < 0.5 {
        state.old_ticker.as_str()
    } else {
        disp_text.as_str()
    };
    let scale = if text_w < 16 { 0.72 } else if text_w < 28 { 0.80 } else { 1.0 };
    let serif_scale = scale * 0.94;
    // Wrap proportional Merriweather-Black text by actual measured pixel width so portrait mode never clips!
    let all_lines = if let Some(ref mut p) = screen.pixels {
        let max_px = ((text_w as f64 - 0.5) * p.cw as f64).max(p.cw as f64 * 4.0) as usize;
        let mut out: Vec<String> = Vec::new();
        let mut cur = String::new();
        for word in shown.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            let w_px = p.measure_label(&cand, serif_scale, crate::tui::screen::ATTR_SERIF);
            if !cur.is_empty() && w_px > max_px {
                out.push(std::mem::take(&mut cur));
                cur.push_str(word);
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        if out.is_empty() {
            wrap_text_lines(shown, (text_w as usize).max(4), 64)
        } else {
            out
        }
    } else {
        wrap_text_lines(shown, (text_w as usize).max(4), 64)
    };
    let pages = all_lines.len().div_ceil(max_tick_lines.max(1)).max(1);
    let page = ((g.t.saturating_sub(state.ticker_start_t) as f64 / (3.0 * g.fps)).floor() as usize) % pages;
    let slice_start = page * max_tick_lines;
    let slice_end = (slice_start + max_tick_lines).min(all_lines.len());
    let wrapped = &all_lines[slice_start..slice_end];
    let start_row = cur_y as f64 + (max_tick_lines as f64 - wrapped.len() as f64) / 2.0;
    let fade = (anim * 2.0 - 1.0).abs();
    screen.push_clip(tick_x, cur_y, tick_w, max_tick_lines as i32);
    if fortune_icon_cells > 0 {
        let icon_h = 1.0;
        let icon_w = (icon_h / screen.cell_aspect().max(0.25)).clamp(1.2, 2.2);
        if let Some(sp) = sprites.get_icon([29, 8], icon_w, icon_h) {
            let iy = cur_y as f64 + (max_tick_lines as f64 - icon_h) * 0.5;
            screen.blit_sprite(
                &sp,
                tick_x as f64,
                iy,
                &BlitOpts {
                    brightness: if ticker_hover { 1.25 } else { 1.0 },
                    alpha_scale: fade,
                    ..Default::default()
                },
            );
        }
    }
    for (i, line) in wrapped.iter().enumerate() {
        let shift = if anim < 0.5 { -anim } else { 1.0 - anim };
        if has_px {
            caption(
                screen,
                text_x as f64,
                start_row + i as f64 + shift,
                text_w as f64,
                line,
                tick_fg,
                scale * 0.94,
                fade,
                true,
            );
        } else {
            screen.draw_centered(
                text_x,
                start_row.floor() as i32 + i as i32,
                text_w,
                line,
                lerp_color(tick_bg, tick_fg, fade),
                Some(tick_bg),
                if is_fortune { ATTR_BOLD } else { 0 },
            );
        }
    }

    screen.pop_clip();

    let footer_y = cur_y + header_h - 1;
    let mut footer_x = tick_x;
    if has_heralds {
        let h_val = g.heralds.floor() as i64;
        let h_lbl = h_val.to_string();
        let flag_w = if screen.minimal && tick_w >= 26 { 8 } else if pending > 0.0 && tick_w < 13 { 1 } else { 3 };
        let hw = (flag_w + h_lbl.len() as i32)
            .min(tick_w - if pending > 0.0 { 3 } else { 0 })
            .max(1);
        if screen.minimal {
            let label = if flag_w == 8 { "Heralds " } else if flag_w == 1 { "H" } else { "H: " };
            screen.draw_text(footer_x, footer_y, label, SKY, None, 0, flag_w as usize);
        } else if let Some(flag) = sprites.get_full_sprite("heraldFlag.png", flag_w as f64, 1.0) {
            screen.blit_sprite(&flag, footer_x as f64, footer_y as f64, &BlitOpts::default());
        }
        if hw > flag_w {
            if has_px {
                // REAL `#heraldsAmount` (`index.html:46`): `#fff` text with `#ff00e4` glow!
                screen.draw_pixel_label_styled(
                    &h_lbl,
                    (footer_x + flag_w) as f64,
                    footer_y as f64 + 0.05,
                    0xffffff,
                    Some(0xff00e4),
                    1.0,
                    0.88,
                    crate::tui::screen::ATTR_SANS,
                    0,
                );
            } else {
                screen.draw_overlay_text((footer_x + flag_w) as f64, footer_y as f64, &h_lbl, THEME.pink, (hw - flag_w) as usize, 1.0);
            }
        }
        let mut hhit = HitRegion::new("navHeralds", footer_x, footer_y, hw, 1, 19);
        let born_note = if g.ascension_mode == 1 {
            "<br><span class=\"warning\">You are in a <b>Born again</b> run, and are not currently benefiting from heralds.</span>"
        } else {
            ""
        };
        let eff_pct = if g.ascension_mode == 1 { 0 } else { h_val };
        hhit.tooltip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">Heralds ({h_val})</div><div class=\"line\"></div><b>{h_val} herald{}</b> selflessly inspiring a boost in production for everyone: <b>+{eff_pct}% cookies per second</b>.{born_note}<div class=\"line\"></div><small>Every 100 current players on Steam generates <b>1 herald</b>, up to 100 heralds.</small>",
            if h_val == 1 { "" } else { "s" }
        )));
        screen.add_hit(hhit);
        footer_x += hw;
    }
    if pending > 0.0 {
        let space = right_x - 1 - footer_x;
        if space >= 3 {
            let full = fmt(g, pending, 0);
            let number = if display_width(&full) as i32 + 1 <= space { full } else { format_compact_prestige(pending) };
            let num_txt = if screen.minimal && space >= number.len() as i32 + 13 {
                format!("Legacy +{number}")
            } else { format!("+{number}") };
            let nw = (display_width(&num_txt) as i32 + 3).min(space).max(3);
            let nx = right_x - 1 - nw;
            if has_px {
                // REAL `.roundedPanel` (`bracketPanelLeftS.png` + `roundedPanelBGS.png` + `bracketPanelRightS.png`)
                screen.draw_real_rounded_panel(sprites, nx as f64, footer_y as f64 - 0.1, nw as f64, 1.15);
                caption(screen, (nx + 1) as f64, footer_y as f64, (nw - 2).max(1) as f64, &num_txt, 0xffffff, 0.88, 1.0, true);
            } else {
                screen.draw_centered(nx, footer_y, nw, &num_txt, THEME.text_bright, Some(0x163854), ATTR_BOLD);
            }
            let mut ahit = HitRegion::new("ascendNumberBadge", nx, footer_y, nw, 1, 19);
            ahit.on_click = Some(HitAction::OpenAscendPrompt);
            ahit.tooltip = Some(TooltipSource::Ascend);
            screen.add_hit(ahit);
        }
    }

    let mut thit = HitRegion::new("newsTicker", tick_x, cur_y, tick_w, max_tick_lines as i32, 18);
    thit.on_click = Some(HitAction::ClickTicker);
    thit.tooltip = Some(TooltipSource::Static(if is_fortune {
        format!("<div class=\"name\">Fortune News!</div><div class=\"line\"></div><span class=\"green\">Click right now to claim this fortune!</span><br>{ticker_text}")
    } else {
        format!("<div class=\"name\">News Ticker</div><div class=\"line\"></div>{ticker_text}<br><small>Click to cycle news (clicked {} times).</small>", g.ticker_clicks)
    }));
    screen.add_hit(thit);

    cur_y += header_h;

    // REAL `separatorBottom`: `panelHorizontal.png` + `panelGradientLeft.png` + `panelGradientRight.png`
    let show_lumps = g.can_lumps() && g.ascension_mode != 1;
    if screen.minimal {
        screen.draw_h_line(x, cur_y, w, RULE, Some(THEME.bg_deep), '─');
        if g.on_menu.is_empty() && !state.minigame_expanded && w >= 14 && (!show_lumps || w >= 40) {
            let ix = if show_lumps { x + w - 14 } else { x + 1 };
            screen.draw_text(ix, cur_y, " Production ", BRASS, Some(THEME.bg_deep), ATTR_BOLD, (w - 1).max(0) as usize);
        }
    } else {
        divider_real(screen, sprites, x, cur_y, w);
        if classic && side_w == 0 && w < 35 {
            let bar_w = (w / 3).min(10);
            meter(screen, x + w - bar_w, cur_y, bar_w, progress, SKY);
        }
    }
    if show_lumps {
        // REAL `#lumps` hangs right over the left end of the horizontal wood beam (`style.css:1589-1624`)
        let now = g.current_time_ms();
        let age = now - g.lump_t;
        let is_ripe = age >= g.lump_ripe_age;
        let is_mature = age >= g.lump_mature_age;
        let lump_fg = if is_ripe {
            THEME.gold
        } else if is_mature {
            THEME.green
        } else {
            0x66ccff
        };
        let lump_num = fmt(g, g.lumps, 0);
        let label = if screen.minimal {
            format!(" Lumps: {lump_num}{} ", if is_ripe { " RIPE!" } else { "" })
        } else {
            lump_num
        };
        let pad = if screen.minimal { 0 } else { 5 };
        let lw = (display_width(&label) as i32 + pad)
            .max(side_w)
            .min((w - 2).max(1))
            .max(1);
        let l_hover = over(state, x, cur_y, lw, 1);
        if screen.minimal {
            let bg = if l_hover { THEME.bg_hover } else { THEME.bg_deep };
            screen.draw_text(x, cur_y, &label, if is_mature { lump_fg } else { SKY }, Some(bg), ATTR_BOLD, lw as usize);
        } else if has_px {
            // Subtle dark translucent backing just under the lump text so `#6cf` reads crisply over wood
            screen.paint_rgba_surface(
                x,
                cur_y,
                lw,
                1,
                if l_hover { "lumpBackingHot" } else { "lumpBacking" },
                &BlitOpts::default(),
                |i, _, ww, _| {
                    let fade = (1.0 - (i as f64 / ww.max(1) as f64).powi(3)).max(0.0);
                    let a = ((if l_hover { 190.0 } else { 145.0 }) * fade) as u8;
                    [0, 0, 0, a]
                },
            );
            label_left(
                screen,
                (x + 3) as f64 + 0.3,
                cur_y as f64,
                (lw - 4).max(1) as f64,
                &label,
                if is_ripe { THEME.gold } else { 0x66ccff },
                0.92,
                1.0,
                true,
                true,
            );
        } else {
            let bg_use = if l_hover { 0x3b2c1d } else { 0x18130f };
            screen.fill_rect(x, cur_y, lw, 1, ' ', lump_fg, Some(bg_use), 0);
            screen.draw_text(x + 4, cur_y, &label, lump_fg, Some(bg_use), ATTR_BOLD, (lw - 4).max(1) as usize);
        }
        if !screen.minimal {
            let frames = lump_frames(g, now);
            let pulse = if is_ripe && g.prefs.fancy {
                1.18 + 0.12 * (g.t as f64 * 0.2).sin()
            } else if is_ripe || l_hover {
                1.25
            } else {
                1.0
            };
            let lump_ih = 1.1;
            let lump_iw = (lump_ih / screen.cell_aspect().max(0.25)).clamp(1.4, 2.8);
            let hover_shift = if l_hover { -0.10 } else { -0.05 };
            for (icon, alpha_scale) in [(frames.base, 1.0), (frames.next, frames.alpha)] {
                if let Some(sp) = sprites.get_icon(icon, lump_iw, lump_ih) {
                    screen.blit_sprite(&sp, (x + 1) as f64 - 0.2, cur_y as f64 + hover_shift, &BlitOpts {
                        brightness: pulse,
                        alpha_scale,
                        ..Default::default()
                    });
                }
            }
        }

        let mut bar_hit = HitRegion::new("sugarLump", x, cur_y, lw, 1, 20);
        bar_hit.on_click = Some(HitAction::ClickLump);
        bar_hit.tooltip = Some(TooltipSource::Lump);
        screen.add_hit(bar_hit);
    }
    cur_y += 1;

    let body = PanelRect {
        x,
        y: cur_y,
        w,
        h: y + h - cur_y,
    };

    if g.on_menu.is_empty() {
        render_buildings_and_minigames(screen, state, g, sprites, body, render_minigame);
    } else {
        render_menu_body(screen, state, g, sprites, body);
    }

    screen.pop_clip();
}

/// The open menu (`prefs`, `stats` or `log`) in cells.
pub(crate) fn render_menu_body(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    body: PanelRect,
) {
    match g.on_menu.as_str() {
        "prefs" => render_options_menu(screen, state, g, sprites, body),
        "stats" => render_stats_menu(screen, state, g, sprites, body),
        "log" => render_info_menu(screen, state, g, sprites, body),
        _ => {}
    }
}

pub(crate) struct BuildingArtSpec {
    pub(crate) bg: &'static str,
    pub(crate) pic: &'static str,
    pub(crate) w: f64,
    pub(crate) rows: usize,
    pub(crate) xv: f64,
    pub(crate) yv: f64,
    pub(crate) ox: f64,
    pub(crate) oy: f64,
    pub(crate) frames: usize,
    pub(crate) grandma: bool,
}

pub(crate) const BUILDING_ART: [BuildingArtSpec; 20] = [
    BuildingArtSpec { bg: "", pic: "", w: 64.0, rows: 1, xv: 0.0, yv: 0.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "grandmaBackground.png", pic: "grandma.png", w: 32.0, rows: 3, xv: 8.0, yv: 8.0, ox: 0.0, oy: 16.0, frames: 1, grandma: true },
    BuildingArtSpec { bg: "farmBackground.png", pic: "farm.png", w: 64.0, rows: 2, xv: 8.0, yv: 8.0, ox: 0.0, oy: 16.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "mineBackground.png", pic: "mine.png", w: 64.0, rows: 2, xv: 16.0, yv: 16.0, ox: 0.0, oy: 24.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "factoryBackground.png", pic: "factory.png", w: 64.0, rows: 1, xv: 8.0, yv: 0.0, ox: 0.0, oy: -22.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "bankBackground.png", pic: "bank.png", w: 56.0, rows: 1, xv: 8.0, yv: 4.0, ox: 0.0, oy: 13.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "templeBackground.png", pic: "temple.png", w: 72.0, rows: 2, xv: 8.0, yv: 4.0, ox: 0.0, oy: -5.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "wizardtowerBackground.png", pic: "wizardtower.png", w: 48.0, rows: 2, xv: 16.0, yv: 16.0, ox: 0.0, oy: 20.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "shipmentBackground.png", pic: "shipment.png", w: 64.0, rows: 1, xv: 16.0, yv: 16.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "alchemylabBackground.png", pic: "alchemylab.png", w: 64.0, rows: 2, xv: 16.0, yv: 16.0, ox: 0.0, oy: 16.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "portalBackground.png", pic: "portal.png", w: 64.0, rows: 2, xv: 32.0, yv: 32.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "timemachineBackground.png", pic: "timemachine.png", w: 64.0, rows: 1, xv: 32.0, yv: 32.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "antimattercondenserBackground.png", pic: "antimattercondenser.png", w: 64.0, rows: 1, xv: 0.0, yv: 64.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "prismBackground.png", pic: "prism.png", w: 64.0, rows: 1, xv: 16.0, yv: 4.0, ox: 0.0, oy: 20.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "chancemakerBackground.png", pic: "chancemaker.png", w: 64.0, rows: 2, xv: 8.0, yv: 64.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "fractalEngineBackground.png", pic: "fractalEngine.png", w: 64.0, rows: 1, xv: 8.0, yv: 64.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
    BuildingArtSpec { bg: "javascriptconsoleBackground.png", pic: "javascriptconsole.png", w: 14.0, rows: 1, xv: 8.0, yv: 64.0, ox: 8.0, oy: -32.0, frames: 2, grandma: false },
    BuildingArtSpec { bg: "idleverseBackground.png", pic: "idleverse.png", w: 48.0, rows: 2, xv: 8.0, yv: 96.0, ox: 0.0, oy: 0.0, frames: 4, grandma: false },
    BuildingArtSpec { bg: "cortexBackground.png", pic: "cortex.png", w: 48.0, rows: 1, xv: 8.0, yv: 96.0, ox: 0.0, oy: 0.0, frames: 4, grandma: false },
    BuildingArtSpec { bg: "youBackground.png", pic: "you.png", w: 64.0, rows: 2, xv: 0.0, yv: 0.0, ox: 0.0, oy: 0.0, frames: 1, grandma: false },
];

pub(crate) const GRANDMA_TYPES: &[(&str, &str)] = &[
    ("Farmer grandmas", "farmerGrandma"),
    ("Worker grandmas", "workerGrandma"),
    ("Miner grandmas", "minerGrandma"),
    ("Cosmic grandmas", "cosmicGrandma"),
    ("Transmuted grandmas", "transmutedGrandma"),
    ("Altered grandmas", "alteredGrandma"),
    ("Grandmas' grandmas", "grandmasGrandma"),
    ("Antigrandmas", "antiGrandma"),
    ("Rainbow grandmas", "rainbowGrandma"),
    ("Banker grandmas", "bankGrandma"),
    ("Priestess grandmas", "templeGrandma"),
    ("Witch grandmas", "witchGrandma"),
    ("Lucky grandmas", "luckyGrandma"),
    ("Metagrandmas", "metaGrandma"),
    ("Script grannies", "scriptGrandma"),
    ("Alternate grandmas", "alternateGrandma"),
    ("Brainy grandmas", "brainyGrandma"),
    ("Clone grandmas", "cloneGrandma"),
];

pub(crate) fn seeded_next(h: &mut u32) -> f64 {
    *h = (*h ^ (*h >> 15)).wrapping_mul(2246822507).wrapping_add(3266489909);
    ((*h ^ (*h >> 13)) as f64) / 4294967296.0
}

pub(crate) fn seeded_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn ensure_diorama_pics(state: &mut UiState, g: &GameState, bid: usize, canvas_w: f64) {
    let spec = &BUILDING_ART[bid];
    let amount = g.buildings[bid].amount as usize;
    let max_i = ((canvas_w / (spec.w / spec.rows as f64) + 1.0).floor() as usize).min(amount);

    let mut variant_mask: u64 = 0;
    if spec.grandma {
        for (idx, &(upg, _)) in GRANDMA_TYPES.iter().enumerate() {
            if g.has(upg) {
                variant_mask |= 1u64 << idx;
            }
        }
        if g.season == "christmas" {
            variant_mask |= 1u64 << 30;
        }
        if g.season == "easter" {
            variant_mask |= 1u64 << 31;
        }
    }

    let (seed, count, mask) = &state.diorama_key[bid];
    if *seed == g.seed && *count == max_i && *mask == variant_mask {
        return;
    }

    let mut grandma_list: Vec<&'static str> = Vec::new();
    if spec.grandma {
        grandma_list.push("grandma");
        for &(upg, pic) in GRANDMA_TYPES {
            if g.has(upg) {
                grandma_list.push(pic);
            }
        }
        if g.season == "christmas" {
            grandma_list.push("elfGrandma");
        }
        if g.season == "easter" {
            grandma_list.push("bunnyGrandma");
        }
    }

    let seed_base = if g.seed.is_empty() { "bakery" } else { g.seed.as_str() };
    let mut pics = Vec::with_capacity(max_i);
    let mut prev_frame = 0usize;
    for i in 0..max_i {
        let mut h = seeded_hash(&format!("{seed_base} {bid} {i}"));
        let r1 = seeded_next(&mut h);
        let r2 = seeded_next(&mut h);
        let r3 = seeded_next(&mut h);
        let r4 = seeded_next(&mut h);
        let (px, py) = if spec.rows != 1 {
            let row_i = (i % spec.rows) as f64;
            let col_i = (i / spec.rows) as f64;
            (
                col_i * spec.w + (row_i / spec.rows as f64) * spec.w + ((r1 - 0.5) * spec.xv).floor() + spec.ox,
                32.0 + ((r2 - 0.5) * spec.yv).floor() + (-(spec.rows as f64) / 2.0 * 16.0 + row_i * 16.0) + spec.oy,
            )
        } else {
            (
                i as f64 * spec.w + ((r1 - 0.5) * spec.xv).floor() + spec.ox,
                32.0 + ((r2 - 0.5) * spec.yv).floor() + spec.oy,
            )
        };
        let used_pic = if spec.grandma {
            let pick = grandma_list[(r3 * grandma_list.len() as f64).floor() as usize % grandma_list.len()];
            format!("{pick}.png")
        } else {
            spec.pic.to_string()
        };
        let frame = if spec.frames > 1 {
            let f = (prev_frame + (r4 * (spec.frames - 1) as f64 + 1.0).floor() as usize) % spec.frames;
            prev_frame = f;
            f as i32
        } else {
            -1
        };
        pics.push(DioramaPic {
            x: px.floor(),
            y: py.floor(),
            z: py,
            pic: used_pic,
            id: i,
            frame,
        });
    }
    pics.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));
    state.diorama_pics[bid] = pics;
    state.diorama_key[bid] = (g.seed.clone(), max_i, variant_mask);
}

pub(crate) const GRANDMA_NAMES: &[&str] = &[
    "Granny", "Gusher", "Ethel", "Edna", "Doris", "Maud", "Hilda", "Gladys", "Michelle", "Michele",
    "Phyllis", "Millicent", "Muriel", "Myrtle", "Mildred", "Mavis", "Helen", "Gloria", "Sheila",
    "Betty", "Gertrude", "Agatha", "Beryl", "Agnes", "Pearl", "Precious", "Ruby", "Vera", "Bonnie",
    "Ada", "Bunny", "Cookie", "Darling", "Gaga", "GamGam", "Memaw", "Mimsy", "Peanut", "Nana",
    "Nan", "Tootsie", "Warty", "Stinky", "Heinous",
];

const CLONE_TITLES: &[&str] = &[
    "Lil' $", "Mini-$", "$ the sequel", "Also $", "The Other $", "Revenge of $",
    "The Return of $", "$ reborn", "$ in the flesh", "Attempt", "Experiment",
];

fn clone_label(g: &GameState, pic_id: usize) -> String {
    let seed_base = if g.seed.is_empty() { "bakery" } else { g.seed.as_str() };
    let mut th = seeded_hash(&format!("{seed_base} cloneTitle"));
    let mode = (seeded_next(&mut th) * 3.0).floor() as usize % 3;
    let mut ph = seeded_hash(&format!("{seed_base} clone {pic_id}"));
    let r1 = seeded_next(&mut ph);
    let r2 = seeded_next(&mut ph);
    match mode {
        0 => format!("Clone #{}", (r1 * 500.0).floor() as usize + pic_id * 500 + 1),
        1 => format!("{} {}", g.bakery_name, romanize(pic_id + 2)),
        _ => {
            let tpl = CLONE_TITLES[(r2 * CLONE_TITLES.len() as f64).floor() as usize % CLONE_TITLES.len()];
            if tpl.contains('$') {
                tpl.replace('$', &g.bakery_name)
            } else {
                format!("{tpl} {}", pic_id + 1)
            }
        }
    }
}

fn grandma_label(g: &GameState, obj_level: u32, pic_id: usize) -> String {
    let seed_base = if g.seed.is_empty() { "bakery" } else { g.seed.as_str() };
    let mut gh = seeded_hash(&format!("{seed_base} {pic_id}"));
    let years = ((g.current_time_ms() - 1_375_920_000_000.0) / (1000.0 * 60.0 * 60.0 * 24.0 * 365.0)).max(0.0);
    let r_age = seeded_next(&mut gh);
    let r_name = seeded_next(&mut gh);
    seeded_next(&mut gh); // Preserve the subsequent age roll without a supporter list.
    let r_num = seeded_next(&mut gh);
    let name = GRANDMA_NAMES[(r_name * GRANDMA_NAMES.len() as f64).floor() as usize % GRANDMA_NAMES.len()];
    let age = (70.0 + (r_num * 30.0).floor() + years + r_age + obj_level as f64).floor() as u32;
    format!("{name}, age {age}")
}

fn render_building_diorama(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    bid: usize,
    rect: PanelRect,
) {
    let (x, y, w, diorama_h) = (rect.x, rect.y, rect.w, rect.h);
    let mouse = state.mouse;
    let obj = &g.buildings[bid];
    let spec = &BUILDING_ART[bid];
    let inv_aspect = 1.0 / screen.cell_aspect().max(0.25);

    let tile_w = (diorama_h as f64 * inv_aspect).round().max(1.0) as i32;
    if !spec.bg.is_empty() {
        if let Some(bg_sp) = sprites.get_full_sprite(spec.bg, tile_w as f64, diorama_h as f64) {
            let opts = BlitOpts {
                brightness: 0.85,
                ..Default::default()
            };
            let mut tx = x;
            while tx < x + w {
                screen.blit_sprite(&bg_sp, tx as f64, y as f64, &opts);
                tx += tile_w;
            }
        } else {
            screen.fill_rect(x, y, w, diorama_h, ' ', THEME.text, Some(0x1d1712), 0);
        }
    } else {
        screen.fill_rect(x, y, w, diorama_h, ' ', THEME.text, Some(0x1d1712), 0);
    }

    if obj.amount > 0 {
        let scale = diorama_h as f64 / 128.0;
        let canvas_w = (w as f64 / (inv_aspect * scale)).round();
        ensure_diorama_pics(state, g, bid, canvas_w);
        let clone_sp = if bid == 19 {
            sprites.get_clone(g, (64.0 * scale * inv_aspect).round().max(2.0), (64.0 * scale).round().max(1.0))
        } else {
            None
        };
        let mut hovered_info: Option<(usize, f64, f64, f64, usize)> = None;
        for pic in &state.diorama_pics[bid] {
            let (art_opt, sw, sh) = if let Some(ref csp) = clone_sp {
                let sw = (64.0 * scale * inv_aspect).round().max(2.0);
                let sh = (64.0 * scale).round().max(1.0);
                (Some(csp.clone()), sw, sh)
            } else if let Some(img) = sprites.load_image(&pic.pic) {
                let fw = img.width / spec.frames.max(1);
                let ih = img.height;
                let sw = (fw as f64 * scale * inv_aspect).round().max(2.0);
                let sh = (ih as f64 * scale).round().max(1.0);
                let sp = sprites.get_sprite(
                    &pic.pic,
                    pic.frame.max(0) as usize * fw,
                    0,
                    fw,
                    ih,
                    sw,
                    sh,
                );
                (sp, sw, sh)
            } else {
                (None, 2.0, 1.0)
            };
            let Some(art) = art_opt else { continue };
            let dx = x as f64 + pic.x * scale * inv_aspect;
            let dy = y as f64 + pic.y * scale;
            let hover = (mouse.x as f64) >= dx
                && (mouse.x as f64) < dx + sw
                && (mouse.y as f64) >= dy
                && (mouse.y as f64) < dy + sh;
            if hover && (bid == 1 || bid == 19) {
                hovered_info = Some((pic.id, pic.x, dx, sw, state.diorama_pics[bid].len()));
            }
            let (jx, jy) = if hover && g.prefs.fancy && bid == 1 {
                let ph = g.t as f64 * 1.7 + pic.id as f64;
                (ph.sin() * 0.14, (ph * 1.3).cos() * 0.10)
            } else if hover && g.prefs.fancy && bid == 19 {
                (0.0, (g.t as f64 * 0.5).sin() * 0.15)
            } else {
                (0.0, 0.0)
            };
            screen.blit_sprite(
                &art,
                dx + jx,
                dy + jy,
                &BlitOpts {
                    brightness: if hover { 1.22 } else { 1.0 },
                    ..Default::default()
                },
            );
            if pic.pic == "elfGrandma.png" {
                let mut ehit = HitRegion::new(
                    format!("elf-{}", pic.id),
                    dx.round() as i32,
                    dy.round() as i32,
                    (sw as i32).max(1),
                    (sh as i32).max(1),
                    13,
                );
                ehit.on_click = Some(HitAction::WinElfGrandma);
                screen.add_hit(ehit);
            }
        }
        if let Some((pic_id, raw_px, dx, sw, _)) = hovered_info {
            if bid == 19 {
                // REAL `youLight.png` (42x128) spotlight beam on hovered clone (`main.js:8419`)
                let light_w = (42.0 * scale * inv_aspect).round().max(2.0);
                let lx = x as f64 + (raw_px + 11.0) * scale * inv_aspect;
                if let Some(lsp) = sprites.get_full_sprite("youLight.png", light_w, diorama_h as f64) {
                    screen.blit_sprite(&lsp, lx, y as f64, &BlitOpts::default());
                }
                if screen.pixels.is_some() {
                    let lbl = clone_label(g, pic_id);
                    let lw = (display_width(&lbl) as f64 + 2.0).clamp(10.0, w as f64);
                    let tx = (dx + sw * 0.5 - lw * 0.5).clamp(x as f64, (x + w) as f64 - lw);
                    caption(screen, tx, y as f64 + 0.05, lw, &lbl, 0xffffff, 0.78, 1.0, true);
                }
            } else if bid == 1 && screen.pixels.is_some() {
                let lbl = grandma_label(g, obj.level, pic_id);
                let lw = (display_width(&lbl) as i32 + 2).clamp(10, w.max(10));
                let tx = (dx + sw * 0.5 - lw as f64 * 0.5)
                    .round()
                    .clamp(x as f64, (x + w - lw).max(x) as f64) as i32;
                screen.paint_rgba_surface(tx, y, lw.min(w), 1, "grandmaTag", &BlitOpts::default(), |_, _, _, _| [0, 0, 0, 175]);
                caption(
                    screen,
                    tx as f64,
                    y as f64,
                    lw.min(w) as f64,
                    &lbl,
                    0xcfcfcf,
                    0.78,
                    1.0,
                    true,
                );
            }
        }
    }
}

// Two-row type ornaments share their building colour with the store badges.
const WORKSHOPS: [[&str; 2]; 20] = [
    ["", ""], ["  (o)  ", " (o-o) "], [" \\|/ | ", "──┴──┴─"], ["  /\\ ^ ", " /▓▓\\/\\"],
    [" ▌▌▄▟▟ ", " ▙▟▙▟▙ "], [" ▄▄◆▄▄ ", " ║║║║║ "], ["  /▲\\  ", " ║ ╬ ║ "], ["  /\\ + ", "  ║╫║  "],
    ["  /▲\\  ", " /▐█▌\\ "], ["  ║ ║  ", " /▄▄▄\\ "], [" ╭─○─╮ ", " ╰─○─╯ "], [" ╭─┬─╮ ", " ╰─┴─╯ "],
    ["  )●(  ", "  )●(  "], ["  /\\── ", " /__\\─ "], [" ◆ ○ ◆ ", " ○ ◆ ○ "], ["  /△\\  ", " △ ▴ △ "],
    [" ┌───┐ ", " │>_ │ "], ["  ·○·  ", " ─╱○╲─ "], [" ╭╮╭╮  ", " ╰╯╰╯  "], ["  (•)  ", "  /|\\  "],
];

fn render_building_summary(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, bid: usize, rect: PanelRect) {
    let PanelRect { x, y, w, h } = rect;
    let obj = &g.buildings[bid];
    let hover = over(state, x, y, w, h);
    let bg = if hover { THEME.bg_hover } else if bid % 2 == 1 { THEME.bg_panel_alt } else { THEME.bg_panel };
    let badge = get_building_badge(bid);
    let accent = lerp_color(badge.color, THEME.text, 0.18);
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    if w >= 16 { screen.draw_v_line(x, y, h, accent, None, '▌'); }
    let mut left = x + i32::from(w >= 16);
    if h >= 3 && w >= 39 {
        for (i, line) in WORKSHOPS[bid].iter().enumerate() {
            screen.draw_text(left, y + i as i32, line, accent, None, 0, 7);
        }
        left += 8;
    } else if w >= 29 {
        screen.draw_text(left + 1, y, badge.glyph, accent, None, ATTR_BOLD, 1);
        left += 3;
    } else if w >= 16 {
        left += 1;
    }
    let mut right = x + w - i32::from(w >= 16);
    // Keep the seasonal clickable variant available without decoding the scene.
    if bid == 1 && g.season == "christmas" {
        ensure_diorama_pics(state, g, bid, w as f64 * 16.0);
        if let Some(elf) = state.diorama_pics[bid].iter().find(|p| p.pic == "elfGrandma.png") {
            right -= 5;
            button(screen, state, right, y, 5, "Elf", ButtonOpts {
                id: format!("elf-{}", elf.id), z: 18, fg: Some(MINT),
                on_click: Some(HitAction::WinElfGrandma), ..Default::default()
            });
        }
    }
    let output = obj.stored_total_cps * g.global_cps_mult;
    let qty = format!("×{}", obj.amount);
    let rate = format!("{}/s", amount(g, output, 1, (right - left - 16).clamp(5, 16)));
    let rate_w = rate.len() as i32;
    let qty_w = display_width(&qty) as i32;
    let room = (right - left - qty_w - 1).max(0);
    let name = building_name(g, bid);
    let show_rate = room >= rate_w + 4;
    let available = if show_rate { room - rate_w - 1 } else { room };
    let name_w = screen.draw_text(left, y, &name, THEME.text_bright, None, ATTR_BOLD, available.max(1) as usize);
    if room > 0 {
        screen.draw_text(left + name_w as i32 + 1, y, &qty, BRASS, None, 0, qty_w as usize);
    }
    if show_rate {
        screen.draw_right(left, y, right - left, &rate, SKY, None, 0);
    }
    if h >= 3 {
        let fraction = if g.cookies_ps > 0.0 { (output / g.cookies_ps).clamp(0.0, 1.0) } else { 0.0 };
        let share = if fraction > 0.0 && fraction < 0.001 { "<0.1%".to_string() } else { format!("{:.1}%", fraction * 100.0) };
        let room = x + w - left - 1;
        meter(screen, left, y + 1, room - 7, fraction, accent);
        screen.draw_right(left, y + 1, room, &share, THEME.text_muted, None, 0);
    }
}

fn render_building_row(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    bid: usize,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    screen.push_clip(x, y, w, h);
    if screen.minimal {
        render_building_summary(screen, state, g, bid, rect);
    } else {
        // The caption is outside the artwork, including the seasonal sprite hit boxes.
        let art = PanelRect { h: h - 1, ..rect };
        screen.push_clip(x, y, w, art.h);
        render_building_diorama(screen, state, g, sprites, bid, art);
        screen.pop_clip();
    }
    let mouse = state.mouse;
    let obj = &g.buildings[bid];
    let def = &BUILDINGS[bid];
    let controls_y = y + h - 1;
    let classic = !screen.minimal && screen.pixels.is_none();
    let bar_bg = if classic { CLASSIC.row } else { 0x101010 };
    if classic {
        screen.fill_rect(x, controls_y, w, 1, ' ', CLASSIC.ink, Some(CLASSIC.well), 0);
    }
    let tight = w < if classic { 32 } else { 22 };
    let edge = i32::from(!tight);
    let mut rbx = x + w - edge;
    let customize = bid == 19 && obj.amount > 0 && (!screen.minimal || h >= 2);
    let custom_w = if tight { 3 } else { 11.min((w - 2).max(1)) };
    let controls_x = x + edge + if customize { custom_w + 1 } else { 0 };
    let mute_space = if !g.prefs.extra_buttons { 0 } else if tight { 2 } else { 4 };

    if g.can_lumps() && g.ascension_mode != 1 {
        let cost = (obj.level + 1) as f64;
        let can_lv = g.lumps >= cost;
        let space = rbx - controls_x - mute_space;
        if space >= 3 {
            let has_px_arrow = !screen.minimal && screen.pixels.is_some() && space >= 9;
            let lv_label = if tight {
                format!("L{}", obj.level)
            } else if space < 7 {
                format!("Lv{}", obj.level)
            } else if has_px_arrow {
                format!("lvl {}   ", obj.level)
            } else {
                format!("lvl {}", obj.level)
            };
            let lw = (lv_label.len() as i32 + if tight { 0 } else { 2 }).min(space).max(3);
            rbx -= lw;
            let lv_hover = mouse.y == controls_y && mouse.x >= rbx && mouse.x < rbx + lw;
            screen.draw_overlay_button(
                rbx,
                controls_y,
                lw,
                &lv_label,
                if screen.minimal { if can_lv { THEME.lump } else { 0xc5bdb6 } } else { 0xcccccc },
                bar_bg,
                lv_hover,
                !can_lv,
                format!("lvlBld-{bid}"),
                18,
                Some(HitAction::LevelUpBuilding(bid)),
                Some(TooltipSource::BuildingLevel(bid)),
            );
            // REAL `levelUp.png` (33x19) arrow icon on the right side of `.productLevel` (`style.css:2609-2624`)
            if has_px_arrow {
                screen.draw_stretched_tex(
                    sprites,
                    "levelUp.png",
                    (rbx + lw - 4) as f64 + 0.5,
                    controls_y as f64 + 0.08,
                    3.2,
                    0.92,
                    &BlitOpts {
                        alpha_scale: if lv_hover { 1.0 } else if can_lv { 0.85 } else { 0.45 },
                        ..Default::default()
                    },
                );
            }
            rbx -= 1;
        }
    }

    if !def.minigame_name.is_empty() && g.is_minigame_ready(bid) && g.ascension_mode != 1 {
        let is_open = state.open_minigame.as_deref() == Some(def.name);
        let short_mg = if def.name == "Bank" && w < 48 {
            "Market"
        } else {
            def.minigame_name
        };
        let m_label = if tight && w < 15 {
            if is_open { "X".into() } else { short_mg.chars().take(3).collect() }
        } else if w < 44 {
            if is_open { "Close".to_string() } else { short_mg.to_string() }
        } else if is_open {
            format!("Close {short_mg}")
        } else {
            format!("View {short_mg}")
        };
        let space = rbx - controls_x - mute_space;
        if space >= 3 {
            let mw = (display_width(&m_label) as i32 + if tight { 0 } else { 2 }).min(space).max(3);
            rbx -= mw;
            screen.draw_overlay_button(
                rbx,
                controls_y,
                mw,
                &m_label,
                if screen.minimal { THEME.cyan } else if is_open { 0xffffff } else { SKY },
                if is_open { 0x1e3d52 } else { bar_bg },
                mouse.y == controls_y && mouse.x >= rbx && mouse.x < rbx + mw,
                false,
                format!("openMg-{bid}"),
                18,
                Some(HitAction::ToggleMinigame(def.name.to_string())),
                None,
            );
            rbx -= 1;
        }
    }

    if g.prefs.extra_buttons && rbx - controls_x >= if tight { 1 } else { 3 } {
        let mw = if classic && tight && rbx - controls_x >= 12 { 4 }
            else if tight { 1 } else if rbx - controls_x < 6 { 3 } else { 6 };
        rbx -= mw;
        screen.draw_overlay_button(
            rbx,
            controls_y,
            mw,
            if mw < 4 { "-" } else { "Mute" },
            0xd8cdc0,
            bar_bg,
            mouse.y == controls_y && mouse.x >= rbx && mouse.x < rbx + mw,
            false,
            format!("muteBld-{bid}"),
            18,
            Some(HitAction::MuteBuilding(bid, true)),
            Some(TooltipSource::Static("<b>Mute</b><br>(Minimize this building)".to_string())),
        );
        rbx -= 1;
    }

    // REAL `productDragonBoost` (`[30, 12]` icon) when `Supreme Intellect` dragon aura is active (`main.js:8189-8212`)
    if !def.minigame_name.is_empty()
        && g.is_minigame_ready(bid)
        && g.ascension_mode != 1
        && g.has_aura("Supreme Intellect")
        && rbx - controls_x >= 3
    {
        let dw = 3;
        rbx -= dw;
        let d_hover = mouse.y == controls_y && mouse.x >= rbx && mouse.x < rbx + dw;
        let si_mult = g.aura_mult("Supreme Intellect");
        let boost_desc = match bid {
            2 => format!("Garden plants age and mutate <b>{}%</b> faster.", (5.0 * si_mult).round() as i32),
            5 => "The stock market is more chaotic.".to_string(),
            6 => "The jade slot behaves as a ruby slot and the ruby slot behaves as a diamond slot.".to_string(),
            7 => {
                let p = (10.0 * si_mult).round() as i32;
                format!("Grimoire spells are <b>{p}%</b> cheaper but fail <b>{p}%</b> more.")
            }
            _ => String::new(),
        };
        if !boost_desc.is_empty() {
            screen.draw_overlay_button(
                rbx,
                controls_y,
                dw,
                if screen.minimal { "D" } else { " " },
                THEME.amber,
                bar_bg,
                d_hover,
                false,
                format!("dragonBoost-{bid}"),
                18,
                None,
                Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Supreme Intellect</div><div class=\"line\"></div>{boost_desc}"
                ))),
            );
            if !screen.minimal {
                let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                if let Some(sp) = sprites.get_icon([30, 12], iw, 1.0) {
                    screen.blit_sprite(
                        &sp,
                        rbx as f64 + (dw as f64 - iw) * 0.5,
                        controls_y as f64,
                        &BlitOpts {
                            brightness: if d_hover { 1.25 } else { 1.0 },
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    if customize {
        let cw = custom_w;
        screen.draw_overlay_button(
            x + edge,
            controls_y,
            cw,
            if tight { "You" } else { "Customize" },
            THEME.pink,
            bar_bg,
            mouse.y == controls_y && mouse.x >= x + edge && mouse.x < x + edge + cw,
            false,
            "customizeYou",
            18,
            Some(HitAction::OpenCustomizeYou),
            None,
        );
    }

    if classic && !customize && rbx - controls_x >= 4 {
        let room = rbx - controls_x;
        let name = building_name(g, bid);
        let color = if over(state, x, y, w, h) { BRASS } else { CLASSIC.ink };
        let used = screen.draw_text(controls_x, controls_y, &name, color, None, ATTR_BOLD, room as usize) as i32;
        if room - used >= 3 {
            let qty = format!("×{}", obj.amount);
            if (display_width(&qty) as i32) < room - used {
                screen.draw_text(controls_x + used + 1, controls_y, &qty, BRASS, None, 0, (room - used - 1) as usize);
            }
        }
    }

    let mut rhit = HitRegion::new(format!("centerBldRow-{bid}"), x, y, w, h, 12);
    rhit.tooltip = Some(TooltipSource::Building(bid));
    screen.add_hit(rhit);
    screen.pop_clip();
}

fn bakery_ledger(screen: &mut ScreenBuffer, g: &GameState, rect: PanelRect) {
    let PanelRect { x, y, w, h } = rect;
    if w < 18 || h < 5 { return; }
    let start = y + h - 4;
    heading(screen, x + 1, start, w - 2, "This run");
    for (i, (label, value)) in [("Baked", g.cookies_earned), ("By hand", g.handmade_cookies), ("Clicks", g.cookie_clicks as f64)].into_iter().enumerate() {
        pair(screen, x + 1, start + 1 + i as i32, w - 2, label, &amount(g, value, 0, w - 11), SKY);
    }
}

fn empty_bakery(screen: &mut ScreenBuffer, g: &GameState, rect: PanelRect, muted: bool) {
    let PanelRect { x, y, w, h } = rect;
    let ledger = h >= 17 && w >= 18;
    let room = h - if ledger { 5 } else { 0 };
    let art = w >= 21 && room >= 11;
    let mut row = y + ((room - if art { 11 } else { 4 }) / 2).max(0);
    if art {
        let shop = [
            ("       (   )      ", THEME.text_muted),
            ("    ___ ) ( _╥_   ", SKY),
            ("   /___________\\  ", SKY),
            ("  ▐██░██░██░██░█▌ ", BRASS),
            ("   │ ┌─┐  ┌───┐│  ", SKY),
            ("   │ │·│  │○ ○││  ", SKY),
            (" ──┴─┴─┴──┴───┴┴──", RULE),
        ];
        for (line, color) in shop {
            screen.draw_centered(x, row, w, line, color, None, ATTR_BOLD);
            row += 1;
        }
        row += 1;
    }
    let cursor = g.buildings[0].amount == 0 && g.cookies_earned < BUILDINGS[1].base_price;
    let bid = usize::from(!cursor);
    let price = g.get_building_price(bid);
    let title = if muted { "Buildings muted" } else if cursor { "First purchase" } else { "First workshop" };
    screen.draw_centered(x, row, w, title, BRASS, None, ATTR_BOLD);
    let hint = if muted {
        "Select a badge above to restore its row.".to_string()
    } else {
        let name = building_name(g, bid);
        let cost = fmt(g, price, 0);
        if g.cookies >= price { format!("Buy {name} for {cost}") } else { format!("{name} · {cost} cookies") }
    };
    for line in wrap_text_lines(&hint, (w - 2).max(1) as usize, 2) {
        row += 1;
        screen.draw_centered(x, row, w, &line, THEME.text, None, 0);
    }
    if !muted && w >= 12 && row + 1 < y + room {
        let bar = (w - 6).min(24);
        meter(screen, x + (w - bar) / 2, row + 1, bar, g.cookies / price.max(1.0), MINT);
    }
    if ledger { bakery_ledger(screen, g, rect); }
}

fn render_buildings_and_minigames<F>(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    mut render_minigame: F,
) where
    F: FnMut(&mut ScreenBuffer, &mut UiState, &GameState, &mut SpriteAtlas, usize, PanelRect),
{
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let mut cur_y = y;

    let open_bid = state
        .open_minigame
        .as_deref()
        .and_then(|name| BUILDINGS.iter().position(|b| b.name == name))
        .filter(|&bid| g.ascension_mode != 1 && g.is_minigame_ready(bid));
    if let Some(bid) = open_bid.filter(|_| state.minigame_expanded) {
        render_minigame(screen, state, g, sprites, bid, rect);
        return;
    }

    let (muted, unmuted): (Vec<_>, Vec<_>) = (1..BUILDINGS.len())
        .filter(|&id| g.buildings[id].amount > 0)
        .partition(|&id| g.buildings[id].muted);

    if !screen.minimal && screen.pixels.is_some() {
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, y, w, h, 0, 0, 0.25, None);
    }

    // Never let a large muted collection push the active controls off screen.
    const MIN_GAME_H: i32 = 9;
    let room = h - if open_bid.is_some() { MIN_GAME_H } else { 3 };
    if !muted.is_empty() && h >= 6 && room > 0 {
        let m_bg = if screen.minimal { THEME.bg_deep } else { 0x121212 };
        let inset = if w >= 14 { 7 } else { 0 };
        let cols = ((w - inset - 1) / 3).max(1) as usize;
        let total_rows = muted.len().div_ceil(cols);
        let rows_needed = (total_rows as i32).min(room).min(2);
        let max = total_rows - rows_needed as usize;
        let start = state.scroll_get("mutedBuildings").min(max);
        if start != state.scroll_get("mutedBuildings") {
            state.scroll_set("mutedBuildings", start);
        }
        screen.fill_rect(x, cur_y, w, rows_needed, ' ', THEME.text_muted, Some(m_bg), 0);
        if !screen.minimal && screen.pixels.is_some() {
            screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, cur_y, w, rows_needed, 0, 0, 0.0, None);
            if inset > 0 {
                label_left(screen, (x + 1) as f64, cur_y as f64, 6.0, "Muted:", 0xaaaaaa, 0.82, 1.0, false, true);
            }
        } else if inset > 0 {
            screen.draw_text(x + 1, cur_y, "Muted:", THEME.text_muted, Some(m_bg), 0, 6);
        }
        if max > 0 {
            let mut scroll = HitRegion::new("mutedScroll", x, cur_y, w, rows_needed, 17);
            scroll.on_wheel = Some(WheelAction::Scroll { key: "mutedBuildings".into(), step: 1, max });
            screen.add_hit(scroll);
            screen.draw_scrollbar(x + w - 1, cur_y, rows_needed, start, total_rows, rows_needed as usize);
        }
        let mouse = state.mouse;
        let business = g.season == "fools";
        let mute_iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.4, 2.6);
        for (i, &bid) in muted.iter().skip(start * cols).take(rows_needed as usize * cols).enumerate() {
            let mx = x + inset + (i % cols) as i32 * 3;
            let my = cur_y + (i / cols) as i32;
            let hover = mouse.y == my && mouse.x >= mx && mouse.x < mx + 3;
            let def = &BUILDINGS[bid];
            let icon_row = def.icon;
            if screen.minimal {
                let name = building_name(g, bid);
                let short: String = name.chars().take(2).collect();
                let bg = if hover { THEME.bg_hover } else { m_bg };
                screen.draw_text(mx, my, &short, THEME.cyan, Some(bg), ATTR_BOLD, 2);
            } else if let Some(icon) = sprites.get_building_icon(icon_row, false, mute_iw, 1.0, business) {
                screen.blit_sprite(
                    &icon,
                    mx as f64 + (3.0 - mute_iw) * 0.5,
                    my as f64,
                    &BlitOpts {
                        brightness: if hover { 1.6 } else { 1.0 },
                        ..Default::default()
                    },
                );
            }
            let mut mhit = HitRegion::new(format!("muteBld-{bid}"), mx, my, 3, 1, 18);
            mhit.on_click = Some(HitAction::MuteBuilding(bid, false));
            mhit.tooltip = Some(TooltipSource::MutedBuilding(bid));
            screen.add_hit(mhit);
        }
        cur_y += rows_needed;
        if !screen.minimal && room > rows_needed && y + h - cur_y >= 5 {
            divider_real(screen, sprites, x, cur_y, w);
            cur_y += 1;
        }
    }

    let avail_h = y + h - cur_y;
    let open_idx = open_bid.and_then(|bid| unmuted.iter().position(|&id| id == bid));
    if let Some(index) = open_idx {
        let name = BUILDINGS[unmuted[index]].name;
        if state.last_opened_mg.as_deref() != Some(name) {
            state.last_opened_mg = Some(name.to_string());
            state.scroll_set("centerBuildings", index);
        }
    } else {
        state.last_opened_mg = None;
    }
    if unmuted.is_empty() {
        state.scroll_set("centerBuildings", 0);
    }

    // The garden needs three tool rows and all six plot rows. Reserve the
    // minigame before computing how many complete building rows can scroll.
    let min_row_h = if screen.minimal { 2 } else { 3 };
    if let Some(bid) = open_bid {
        if unmuted.is_empty() || avail_h < MIN_GAME_H + min_row_h {
            render_minigame(screen, state, g, sprites, bid, PanelRect { x, y: cur_y, w, h: avail_h });
            return;
        }
    }
    if unmuted.is_empty() {
        empty_bakery(screen, g, PanelRect { x, y: cur_y, w, h: avail_h }, !muted.is_empty());
        return;
    }

    let game_h = if open_bid.is_some() {
        // Leave the remaining rows for the building list on tall screens.
        let useful_height = match open_bid {
            Some(2) if w < 39 => 29, // tools, six plot rows and a stacked seed list
            Some(2) => 22,
            Some(6) => 24,
            Some(7) if w < 33 => 2 + 5 * (crate_size(screen).1 + 1),
            Some(7) => 29,
            _ => 36,
        };
        (avail_h * 2 / 3).clamp(MIN_GAME_H.min(avail_h), (avail_h - min_row_h).max(1).min(useful_height))
    } else {
        0
    };
    let rows_h = (avail_h - game_h).max(0);
    let spacious = screen.minimal && w >= 24 && rows_h >= 3 * unmuted.len() as i32;
    let row_h = if spacious { 3 } else if screen.minimal || rows_h < 15 { min_row_h } else if h >= 48 { 5 } else { 4 };
    let gap = i32::from(!screen.minimal || (spacious && rows_h >= 4 * unmuted.len() as i32));
    let visible = ((rows_h + gap) / (row_h + gap).max(1)).max(0) as usize;
    let max_scroll = unmuted.len().saturating_sub(visible);
    let start = state.scroll_get("centerBuildings").min(max_scroll);
    state.scroll_set("centerBuildings", start);
    let list_w = w - i32::from(max_scroll > 0);
    let mut scroll_hit = HitRegion::new("centerBuildingsScroll", x, cur_y, w, avail_h, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "centerBuildings".to_string(),
        step: 1,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    // Keep the game under its building, or dock it above the rows when
    // the building is muted or scrolled out of view.
    let inline = open_idx.filter(|&i| (start..start + visible).contains(&i));
    let mut game_y = cur_y;
    let mut ry = cur_y + if inline.is_none() { game_h } else { 0 };
    for (i, &bid) in unmuted.iter().enumerate().skip(start).take(visible) {
        // Classic uses the inter-row separator as a caption. Only the final
        // visible row may lack that extra cell when the viewport is an exact fit.
        let remaining = rows_h - (i - start) as i32 * (row_h + gap);
        let height = if screen.minimal { row_h } else { (row_h + gap).min(remaining) };
        render_building_row(screen, state, g, sprites, bid, PanelRect { x, y: ry, w: list_w, h: height });
        ry += height;
        if Some(i) == inline {
            game_y = ry;
            ry += game_h;
        }
        if screen.minimal && gap > 0 && ry < y + h {
            screen.draw_h_line(x, ry, list_w, RULE, Some(THEME.bg_deep), '─');
            ry += 1;
        }
    }
    if open_bid.is_none() && max_scroll == 0 {
        bakery_ledger(screen, g, PanelRect { x, y: ry, w, h: y + h - ry });
    }
    if let Some(bid) = open_bid {
        render_minigame(screen, state, g, sprites, bid, PanelRect { x, y: game_y, w: list_w, h: game_h });
    }
    if max_scroll > 0 {
        screen.draw_scrollbar(x + w - 1, cur_y, avail_h, start, unmuted.len(), visible);
    }
}

/* ============================================================================
   OPTIONS MENU
   ============================================================================ */

struct OptBtn {
    label: String,
    fg: i32,
    disabled: bool,
    primary: bool,
    danger: bool,
    action: HitAction,
    tooltip: Option<TooltipSource>,
}

enum OptRow {
    Header { text: String, anchor: Option<&'static str> },
    Buttons(Vec<OptBtn>),
    Info(String),
    Volume,
    VolumeMusic,
    DisplayMode,
    Eco,
    AutoUpdate,
    Toggle {
        pref_key: &'static str,
        label: &'static str,
        desc: &'static str,
        invert: bool,
        on: bool,
    },
}

fn render_display_mode_selector(
    screen: &mut ScreenBuffer,
    state: &UiState,
    x: i32,
    ry: i32,
    avail_w: i32,
    compact_steam: bool,
) -> String {
    let menu = palette(screen);
    let mut hint = String::new();
    let row_x = x + 1;
    let row_w = (avail_w - 2).max(3);
    let (btns_x, btns_w, desc_x, desc_w) = if compact_steam && row_w >= 46 {
        // Real Steam style: compact 3-button selector on left + muted `(F7 cycles modes)` on right
        let bw_total = 29.min(row_w - 14);
        (row_x, bw_total, row_x + bw_total + 1, (row_w - bw_total - 1).max(0))
    } else if !compact_steam && row_w >= 42 {
        screen.draw_text(row_x, ry, "F7 Display", menu.muted, Some(menu.base), ATTR_BOLD, 11);
        (row_x + 12, row_w - 12, 0, 0)
    } else {
        (row_x, row_w, 0, 0)
    };

    let gap = if btns_w >= 26 || (btns_w >= 14 && btns_w < 24) { 1 } else { 0 };
    let usable = (btns_w - gap * 2).max(3);
    let active_mode = active_display_mode(state);

    let mut bx = btns_x;
    let mut rem_w = usable;
    for (j, mode) in DisplayMode::ALL.into_iter().enumerate() {
        let rem_cnt = (3 - j) as i32;
        let bw = (rem_w / rem_cnt).max(1).min((btns_x + btns_w - bx).max(1));
        rem_w = (rem_w - bw).max(0);

        let label = if btns_w >= 24 {
            mode.label()
        } else if btns_w >= 11 {
            mode.short_label()
        } else {
            mode.tiny_label()
        };
        let disabled = mode == DisplayMode::Full && state.full_status.is_disabled();
        let is_active = mode == active_mode;
        let (tip_html, mode_hint) = display_mode_tip(state, mode);

        button(
            screen,
            state,
            bx,
            ry,
            bw,
            label,
            ButtonOpts {
                id: format!("displayMode-{}", mode.as_str()),
                active: is_active,
                primary: !compact_steam && is_active,
                disabled,
                fg: if disabled {
                    None
                } else if is_active {
                    Some(0xffffff)
                } else {
                    Some(menu.ink)
                },
                on_click: Some(HitAction::SetDisplayMode(mode)),
                tooltip: Some(TooltipSource::Static(tip_html)),
                ..Default::default()
            },
        );
        if over(state, bx, ry, bw, 1) {
            hint = mode_hint;
        }
        bx += bw + gap;
    }

    if desc_w >= 10 {
        let lbl = "(display mode; F7 cycles)";
        if screen.pixels.is_some() {
            label_left(screen, desc_x as f64, ry as f64, desc_w as f64, lbl, 0x8f8f8f, 0.78, 0.85, false, false);
        } else {
            screen.draw_text(desc_x, ry, lbl, menu.muted, None, 0, desc_w as usize);
        }
    }
    hint
}

/// The display mode the selector shows as current.
pub(crate) fn active_display_mode(state: &UiState) -> DisplayMode {
    if state.preferred_display == DisplayMode::Full && state.full_status == FullStatus::Probing {
        DisplayMode::Full
    } else {
        state.effective_display
    }
}

/// Tooltip HTML and one-line hint for a display mode button.
pub(crate) fn display_mode_tip(state: &UiState, mode: DisplayMode) -> (String, String) {
        match mode {
            DisplayMode::Minimal => (
                "<div class=\"name\">Minimal</div><div class=\"line\"></div>Text-only terminal layout with native borders and labels. No sprite rendering.<br><small>Press F7 to cycle available modes.</small>".to_string(),
                "Minimal: text-only layout, no sprite rendering (F7 cycles).".to_string(),
            ),
            DisplayMode::Classic => (
                "<div class=\"name\">Classic</div><div class=\"line\"></div>Graphical layout rendered with TrueColor Unicode half-blocks. Works in any TrueColor terminal.<br><small>Press F7 to cycle available modes.</small>".to_string(),
                "Classic: graphical layout using TrueColor half-blocks (F7 cycles).".to_string(),
            ),
            DisplayMode::Full => match state.full_status {
                FullStatus::Available(proto) => {
                    let pname = match proto {
                        GfxProtocol::Sixel => "Sixel",
                        GfxProtocol::Kitty => "Kitty",
                        GfxProtocol::Text => "Pixels",
                    };
                    (
                        format!(
                            "<div class=\"name\">Full ({pname})</div><div class=\"line\"></div>High-resolution pixel graphics, real textures, custom fonts and sprites via {pname}.<br><small>Press F7 to cycle available modes.</small>"
                        ),
                        format!("Full: pixel graphics via {pname} (F7 cycles)."),
                    )
                }
                FullStatus::Probing => (
                    "<div class=\"name\">Full</div><div class=\"line\"></div>High-resolution pixel graphics using Sixel or Kitty.<br><small>Detecting terminal graphics support...</small>".to_string(),
                    "Full: detecting Sixel/Kitty terminal graphics support...".to_string(),
                ),
                FullStatus::UnsupportedProtocol => {
                    let saved_note = if state.preferred_display == DisplayMode::Full {
                        " Your saved Full preference is kept for compatible terminals."
                    } else {
                        ""
                    };
                    (
                        format!(
                            "<div class=\"name\">Full (Unavailable)</div><div class=\"line\"></div>This terminal did not report Sixel or Kitty graphics support.{saved_note}<br><small>Supported terminals: Windows Terminal, Ghostty, Kitty, WezTerm, iTerm2.</small>"
                        ),
                        "Full unavailable: terminal does not support Sixel or Kitty graphics.".to_string(),
                    )
                }
                FullStatus::InvalidCellSize { cw, ch } => (
                    format!(
                        "<div class=\"name\">Full (Temporarily unavailable)</div><div class=\"line\"></div>Reported terminal cell size ({cw}×{ch} px) is outside the supported pixel range. Falling back to Classic until cell dimensions change."
                    ),
                    format!("Full temporarily unavailable: unsupported cell size ({cw}×{ch} px)."),
                ),
                FullStatus::SixelBandMismatch { rows, ch } => (
                    format!(
                        "<div class=\"name\">Full (Temporarily unavailable)</div><div class=\"line\"></div>Current terminal height ({rows} rows at {ch}px/cell) cannot align to 6px Sixel bands. Resize the window taller to resume Full mode."
                    ),
                    format!("Full temporarily unavailable: resize taller for Sixel alignment ({rows} rows)."),
                ),
                FullStatus::ViewportTooLarge { width_px, height_px } => (
                    format!(
                        "<div class=\"name\">Full (Temporarily unavailable)</div><div class=\"line\"></div>Current viewport ({width_px}×{height_px} px) exceeds the 12 MP pixel buffer limit. Shrink the window or reduce font size to resume Full mode."
                    ),
                    format!("Full temporarily unavailable: viewport {width_px}×{height_px} px exceeds 12 MP limit."),
                ),
                FullStatus::ViewportTooSmall { width_css, height_css } => (
                    format!(
                        "<div class=\"name\">Full (Temporarily unavailable)</div><div class=\"line\"></div>Current viewport ({width_css}×{height_css} px) is smaller than the game's minimum window (300×200 px). Enlarge the window or reduce font size to resume Full mode."
                    ),
                    format!("Full temporarily unavailable: viewport {width_css}×{height_css} px is below 300×200."),
                ),
            },
        }
}

fn render_options_menu_authentic(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let menu = palette(screen);
    let list_y = y + 2;
    let list_h = (h - 2).max(1) as usize;

    enum SteamOptRow {
        Blank,
        Header(&'static str),
        Language,
        Listing {
            btns: Vec<OptBtn>,
            desc: String,
            right_align: bool,
        },
        SliderPair { top_row: bool },
        SliderSingle { music: bool, top_row: bool },
        DisplayMode,
        Eco,
        AutoUpdate,
        Toggle {
            pref_key: &'static str,
            label: &'static str,
            desc: &'static str,
            on: bool,
        },
    }

    let mut rows: Vec<SteamOptRow> = Vec::new();
    let cur_lang_name = LANGS
        .iter()
        .find(|lang| lang.code == state.lang_code)
        .map(|lang| lang.name_native)
        .unwrap_or("English");

    // 1. General (`main.js:6610-6626`)
    rows.push(SteamOptRow::Header("General"));
    rows.push(SteamOptRow::Language);
    rows.push(SteamOptRow::Listing {
        btns: vec![OptBtn {
            label: "Save & Quit".into(),
            fg: 0xcccccc,
            disabled: false,
            primary: false,
            danger: false,
            action: HitAction::SaveAndQuit,
            tooltip: None,
        }],
        desc: String::new(),
        right_align: false,
    });
    rows.push(SteamOptRow::Listing {
        btns: vec![OptBtn {
            label: "Save".into(),
            fg: 0xcccccc,
            disabled: false,
            primary: false,
            danger: false,
            action: HitAction::SaveNow,
            tooltip: Some(TooltipSource::Static(format!(
                "<b>Save file</b><br><small>{}</small>",
                state.save_path_display
            ))),
        }],
        desc: "Save manually (autosaves every 60s; shortcut: Ctrl+S)".into(),
        right_align: false,
    });
    rows.push(SteamOptRow::Listing {
        btns: vec![
            OptBtn { label: "Export save".into(), fg: 0xcccccc, disabled: false, primary: false, danger: false, action: HitAction::ExportSave, tooltip: None },
            OptBtn { label: "Import save".into(), fg: 0xcccccc, disabled: false, primary: false, danger: false, action: HitAction::ImportSave, tooltip: None },
        ],
        desc: "Backup or transfer your save (shortcut: Ctrl+O)".into(),
        right_align: false,
    });
    let mut file_btns = vec![
        OptBtn { label: "Save to file".into(), fg: 0xcccccc, disabled: false, primary: false, danger: false, action: HitAction::OpenSaveFileModal, tooltip: None },
        OptBtn { label: "Load from file".into(), fg: 0xcccccc, disabled: false, primary: false, danger: false, action: HitAction::OpenLoadFileModal, tooltip: None },
    ];
    if state.has_steam_save {
        file_btns.push(OptBtn {
            label: "Import Steam".into(),
            fg: 0xece2b6,
            disabled: false,
            primary: false,
            danger: false,
            action: HitAction::ImportSteamSave,
            tooltip: Some(TooltipSource::Static(format!(
                "<div class=\"name\">Import Steam save.cki</div><div class=\"line\"></div>Reads your Steam save (read-only) into this TUI.<br><small>{}</small>",
                state.steam_save_display
            ))),
        });
    }
    rows.push(SteamOptRow::Listing {
        btns: file_btns,
        desc: "Use this to keep backups on your computer".into(),
        right_align: false,
    });
    if g.has("Wrapping paper") && g.ascension_mode == 0 {
        let gifted_out = g.has_buff("Gifted out").is_some();
        let can_gift = g.cookies >= 1e9 && !gifted_out;
        let gift_tip = |title: &str| {
            let mut s = format!("<b>{title}</b>");
            if gifted_out {
                s.push_str("<br>You've already sent or redeemed a gift recently.");
            }
            if g.cookies < 1e9 {
                s.push_str(&format!(
                    "<br>You need at least {} cookies in bank to send and receive gifts.",
                    fmt(g, 1e9, 0)
                ));
            }
            Some(TooltipSource::Static(s))
        };
        rows.push(SteamOptRow::Listing {
            btns: vec![
                OptBtn { label: "Send gift".into(), fg: 0xcccccc, disabled: !can_gift, primary: false, danger: false, action: HitAction::OpenGiftSend, tooltip: gift_tip("Send a gift") },
                OptBtn { label: "Redeem gift".into(), fg: 0xcccccc, disabled: !can_gift, primary: false, danger: false, action: HitAction::OpenGiftRedeem, tooltip: gift_tip("Redeem a gift") },
            ],
            desc: "Send or redeem cookie gifts".into(),
            right_align: false,
        });
    }
    rows.push(SteamOptRow::Listing {
        btns: vec![
            OptBtn {
                label: match &state.available_update {
                    Some(v) => format!("Update v{v}"),
                    None => "Check updates".into(),
                },
                fg: if state.available_update.is_some() { 0xece2b6 } else { 0xcccccc },
                disabled: state.update_in_progress,
                primary: false,
                danger: false,
                action: HitAction::CheckForUpdates,
                tooltip: Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Cookie Clicker TUI v{}</div><div class=\"line\"></div>Check GitHub Releases for a newer version and update in-place.",
                    crate::updater::CURRENT_VERSION
                ))),
            },
            OptBtn { label: "Hotkeys (?)".into(), fg: 0xcccccc, disabled: false, primary: false, danger: false, action: HitAction::ToggleHelp, tooltip: None },
        ],
        desc: state.save_path_display.clone(),
        right_align: false,
    });
    rows.push(SteamOptRow::Listing {
        btns: vec![OptBtn {
            label: "Wipe save".into(),
            fg: 0xcc2222,
            disabled: false,
            primary: false,
            danger: true,
            action: HitAction::TriggerHardReset,
            tooltip: None,
        }],
        desc: "Delete all your progress, including your achievements".into(),
        right_align: true,
    });

    // 2. Settings (`main.js:6628-6666`)
    rows.push(SteamOptRow::Blank);
    rows.push(SteamOptRow::Header("Settings"));
    let side_by_side_sliders = w >= 48;
    if side_by_side_sliders {
        rows.push(SteamOptRow::SliderPair { top_row: true });
        rows.push(SteamOptRow::SliderPair { top_row: false });
    } else {
        rows.push(SteamOptRow::SliderSingle { music: false, top_row: true });
        rows.push(SteamOptRow::SliderSingle { music: false, top_row: false });
        rows.push(SteamOptRow::SliderSingle { music: true, top_row: true });
        rows.push(SteamOptRow::SliderSingle { music: true, top_row: false });
    }
    rows.push(SteamOptRow::DisplayMode);
    rows.push(SteamOptRow::Eco);
    rows.push(SteamOptRow::Toggle { pref_key: "bgMusic", label: "Music in background", desc: "music will keep playing when unfocused", on: g.prefs.bg_music });
    rows.push(SteamOptRow::Toggle { pref_key: "fancy", label: "Fancy graphics", desc: "visual improvements; disabling may improve performance", on: g.prefs.fancy });
    rows.push(SteamOptRow::Toggle { pref_key: "particles", label: "Particles", desc: "cookies falling down, etc; disabling may improve performance", on: g.prefs.particles });
    rows.push(SteamOptRow::Toggle { pref_key: "numbers", label: "Numbers", desc: "numbers that pop up when clicking the cookie", on: g.prefs.numbers });
    rows.push(SteamOptRow::Toggle { pref_key: "milk", label: "Milk", desc: "only appears with enough achievements", on: g.prefs.milk });
    rows.push(SteamOptRow::Toggle { pref_key: "cursors", label: "Cursors", desc: "visual display of your cursors", on: g.prefs.cursors });
    rows.push(SteamOptRow::Toggle { pref_key: "wobbly", label: "Wobbly cookie", desc: "your cookie will react when you click it", on: g.prefs.wobbly });
    rows.push(SteamOptRow::Toggle { pref_key: "cookiesound", label: "Alt cookie sound", desc: "how your cookie sounds when you click on it", on: g.prefs.cookiesound });
    rows.push(SteamOptRow::Toggle { pref_key: "crates", label: "Icon crates", desc: "display boxes around upgrades and achievements in Stats", on: g.prefs.crates });
    rows.push(SteamOptRow::Toggle { pref_key: "monospace", label: "Alt font", desc: "your cookies are displayed using a monospace font", on: g.prefs.monospace });
    rows.push(SteamOptRow::Toggle { pref_key: "format", label: "Short numbers", desc: "shorten big numbers", on: !g.prefs.format });
    rows.push(SteamOptRow::Toggle { pref_key: "notifs", label: "Fast notes", desc: "notifications disappear much faster", on: g.prefs.notifs });
    rows.push(SteamOptRow::Toggle { pref_key: "warn", label: "Closing warning", desc: "ask to confirm when quitting", on: g.prefs.warn });
    rows.push(SteamOptRow::Toggle { pref_key: "extraButtons", label: "Extra buttons", desc: "add options on buildings like Mute", on: g.prefs.extra_buttons });
    rows.push(SteamOptRow::Toggle { pref_key: "askLumps", label: "Lump confirmation", desc: "confirm before spending sugar lumps", on: g.prefs.ask_lumps });
    rows.push(SteamOptRow::Toggle { pref_key: "customGrandmas", label: "Custom grandmas", desc: "some grandmas named after Patreon supporters", on: g.prefs.custom_grandmas });
    rows.push(SteamOptRow::Toggle { pref_key: "notScary", label: "Scary stuff", desc: "grandmapocalypse visuals", on: !g.prefs.not_scary });
    rows.push(SteamOptRow::Toggle { pref_key: "timeout", label: "Sleep mode timeout", desc: "offline CpS kicks in when inactive", on: g.prefs.timeout });
    rows.push(SteamOptRow::Toggle { pref_key: "autosave", label: "Autosave", desc: "save automatically every 60 seconds", on: g.prefs.autosave });
    rows.push(SteamOptRow::Toggle { pref_key: "showBackupWarning", label: "Backup reminders", desc: "weekly reminder when loading your save", on: g.prefs.show_backup_warning });
    rows.push(SteamOptRow::AutoUpdate);
    rows.push(SteamOptRow::Listing {
        btns: vec![OptBtn {
            label: "Check mod data".into(),
            fg: 0xcccccc,
            disabled: false,
            primary: false,
            danger: false,
            action: HitAction::CheckModData,
            tooltip: None,
        }],
        desc: "(view and delete save data created by mods)".into(),
        right_align: false,
    });

    // Owned Heavenly Selectors
    let sel_names = [
        ("Milk selector", "Milk selector"),
        ("Background selector", "Background selector"),
        ("Golden cookie sound selector", "GC Chime"),
        ("Jukebox", "Jukebox"),
    ];
    let mut owned_sels = Vec::new();
    for (uname, lbl) in sel_names {
        if let Some(uid) = upgrade_id_by_name(uname) {
            if g.upgrades[uid].unlocked {
                owned_sels.push(OptBtn {
                    label: lbl.to_string(),
                    fg: 0xece2b6,
                    disabled: false,
                    primary: false,
                    danger: false,
                    action: HitAction::ClickUpgradeStore(uid),
                    tooltip: None,
                });
            }
        }
    }
    if !owned_sels.is_empty() {
        rows.push(SteamOptRow::Blank);
        rows.push(SteamOptRow::Header("Selectors & Jukebox"));
        rows.push(SteamOptRow::Listing { btns: owned_sels, desc: String::new(), right_align: false });
    }
    if g.sesame {
        rows.push(SteamOptRow::Blank);
        rows.push(SteamOptRow::Header("Debug (Open Sesame)"));
        rows.push(SteamOptRow::Listing {
            btns: vec![
                OptBtn { label: "Debug Panel".into(), fg: THEME.pink, disabled: false, primary: false, danger: false, action: HitAction::ToggleSesamePanel, tooltip: None },
                OptBtn { label: "x1000".into(), fg: MENU.gold, disabled: false, primary: false, danger: false, action: HitAction::SesameAction("x1000".into()), tooltip: None },
                OptBtn { label: "Golden".into(), fg: MENU.gold, disabled: false, primary: false, danger: false, action: HitAction::SpawnSesameGolden, tooltip: None },
                OptBtn { label: "Ruin The Fun".into(), fg: MENU.red, disabled: false, primary: false, danger: true, action: HitAction::SesameAction("ruin".into()), tooltip: None },
            ],
            desc: String::new(),
            right_align: false,
        });
    }

    let max_scroll = rows.len().saturating_sub(list_h);
    let start = state.scroll_get("options").min(max_scroll);
    state.scroll_set("options", start);
    state.options_anchors.clear();

    let mut scroll_hit = HitRegion::new("optionsScrollArea", x, list_y, w, list_h as i32, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "options".to_string(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    let avail_w = if max_scroll > 0 { w - 1 } else { w };
    let px_mode = screen.pixels.is_some();
    screen.push_clip(x, list_y, avail_w, list_h as i32);

    for i in 0..list_h {
        let idx = start + i;
        if idx >= rows.len() {
            break;
        }
        let ry = list_y + i as i32;
        match &rows[idx] {
            SteamOptRow::Blank => {}
            SteamOptRow::Header(text) => subsection_title(screen, x, ry, avail_w, text),
            SteamOptRow::Language => {
                // Centered `Language: English  [globe]  [Change language]` (`main.js:6619`)
                let lbl = format!("Language: {cur_lang_name}");
                let lbl_w = (display_width(&lbl) as i32 + 1).min(avail_w / 2);
                let btn_w = 17.min((avail_w - 4).max(8));
                let has_icon = avail_w >= lbl_w + btn_w + 5;
                let total_w = lbl_w + if has_icon { 3 } else { 1 } + btn_w;
                let lx = x + ((avail_w - total_w) / 2).max(1);
                if px_mode {
                    label_left(screen, lx as f64, ry as f64, lbl_w as f64, &lbl, 0xcccccc, 0.84, 0.85, false, true);
                } else {
                    screen.draw_text(lx, ry, &lbl, menu.muted, None, ATTR_BOLD, lbl_w as usize);
                }
                let mut cx = lx + lbl_w;
                if has_icon {
                    let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.2);
                    if let Some(sp) = sprites.get_icon([30, 29], iw, 1.0) {
                        screen.blit_sprite(&sp, cx as f64 + 0.3, ry as f64, &BlitOpts::default());
                    }
                    cx += 3;
                } else {
                    cx += 1;
                }
                button(
                    screen,
                    state,
                    cx,
                    ry,
                    btn_w.min((x + avail_w - cx - 1).max(4)),
                    "Change language",
                    ButtonOpts {
                        id: "changeLanguageOption".into(),
                        fg: Some(0xcccccc),
                        on_click: Some(HitAction::ShowLangSelection),
                        tooltip: Some(TooltipSource::Static(format!(
                            "<div class=\"name\">Change language</div><div class=\"line\"></div>Current: <b>{cur_lang_name}</b>"
                        ))),
                        ..Default::default()
                    },
                );
            }
            SteamOptRow::Listing { btns, desc, right_align } => {
                if *right_align && !btns.is_empty() {
                    let b = &btns[0];
                    let bw = (display_width(&b.label) as i32 + 4).clamp(11, 16).min((avail_w - 2).max(4));
                    let bx = (x + avail_w - 1 - bw).max(x + 1);
                    if !desc.is_empty() && bx > x + 6 {
                        let dw = bx - (x + 2);
                        if px_mode {
                            label_right(screen, (x + 1) as f64, ry as f64, dw as f64, desc, 0x8f8f8f, 0.78, 0.85, false, false);
                        } else {
                            screen.draw_right(x + 1, ry, dw, desc, menu.muted, None, 0);
                        }
                    }
                    button(
                        screen,
                        state,
                        bx,
                        ry,
                        bw,
                        &b.label,
                        ButtonOpts {
                            id: format!("optBtn-{idx}-0"),
                            disabled: b.disabled,
                            fg: Some(b.fg),
                            primary: b.primary,
                            danger: b.danger,
                            on_click: Some(b.action.clone()),
                            tooltip: b.tooltip.clone(),
                            ..Default::default()
                        },
                    );
                } else {
                    let mut bx = x + 1;
                    let right_lim = x + avail_w - 1;
                    for (j, b) in btns.iter().enumerate() {
                        let natural = (display_width(&b.label) as i32 + 4).clamp(10, 18);
                        let rem = (right_lim - bx).max(1);
                        if j > 0 && rem < 6 {
                            break;
                        }
                        let bw = natural.min(rem);
                        button(
                            screen,
                            state,
                            bx,
                            ry,
                            bw,
                            &b.label,
                            ButtonOpts {
                                id: format!("optBtn-{idx}-{j}"),
                                disabled: b.disabled,
                                fg: Some(b.fg),
                                primary: b.primary,
                                danger: b.danger,
                                on_click: Some(b.action.clone()),
                                tooltip: b.tooltip.clone(),
                                ..Default::default()
                            },
                        );
                        bx += bw + 1;
                    }
                    if !desc.is_empty() && bx + 4 < right_lim {
                        let dw = right_lim - bx;
                        if px_mode {
                            let cw = screen.pixels.as_ref().map(|p| p.cw).unwrap_or(10);
                            let measured = screen
                                .pixels
                                .as_mut()
                                .map(|p| p.measure_label(desc, 0.78, ATTR_SANS_REG))
                                .unwrap_or(0);
                            let ul_w = if measured > 0 {
                                ((measured as f64 / cw as f64).ceil() as i32 + 1).min(dw).max(1)
                            } else {
                                dw
                            };
                            screen.paint_rgba_surface(bx, ry, ul_w, 1, "ccLabelDash", &BlitOpts::default(), |i, j, _, hh| {
                                if j + 1 == hh && (i / 3) % 2 == 0 {
                                    [255, 255, 255, 48]
                                } else {
                                    [0, 0, 0, 0]
                                }
                            });
                            label_left(screen, bx as f64, ry as f64, dw as f64, desc, 0x8f8f8f, 0.78, 0.85, false, false);
                        } else {
                            screen.draw_text(bx, ry, desc, menu.muted, None, 0, dw as usize);
                        }
                    }
                }
            }
            SteamOptRow::SliderPair { top_row } => {
                if *top_row && i + 1 < list_h {
                    let sw = ((avail_w - 4) / 2).clamp(16, 26);
                    slider_box(screen, state, g, x + 1, ry, sw, false);
                    slider_box(screen, state, g, x + 2 + sw, ry, sw, true);
                }
            }
            SteamOptRow::SliderSingle { music, top_row } => {
                if *top_row && i + 1 < list_h {
                    let sw = (avail_w - 2).clamp(12, 28);
                    slider_box(screen, state, g, x + 1, ry, sw, *music);
                }
            }
            SteamOptRow::DisplayMode => {
                let _ = render_display_mode_selector(screen, state, x, ry, avail_w, true);
            }
            SteamOptRow::Eco => {
                pref_row(screen, state, x, ry, avail_w, "Eco mode", "8 FPS cap with normal game speed", state.eco, "optToggle-eco", HitAction::ToggleEco);
            }
            SteamOptRow::AutoUpdate => {
                pref_row(screen, state, x, ry, avail_w, "Auto-check updates", "check GitHub Releases on startup", state.update_check_enabled, "optToggle-updateCheck", HitAction::ToggleUpdateCheck);
            }
            SteamOptRow::Toggle { pref_key, label, desc, on } => {
                pref_row(screen, state, x, ry, avail_w, label, desc, *on, &format!("optToggle-{pref_key}"), HitAction::TogglePref((*pref_key).to_string()));
            }
        }
    }
    screen.pop_clip();

    if max_scroll > 0 {
        screen.draw_scrollbar(x + w - 1, list_y, list_h as i32, start, rows.len(), list_h);
    }
}

fn render_options_menu(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let menu = palette(screen);
    screen.fill_rect(x, y, w, h, ' ', menu.ink, Some(menu.base), 0);
    if !screen.minimal && screen.pixels.is_some() {
        // Exact `#game.onMenu #centerArea` (`style.css:673-679`): `shadedBorders.png` over `darkNoise.jpg`
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, y, w, h, 0, 0, 0.0, Some("shadedBorders.png"));
    }
    banner(
        screen,
        state,
        x,
        y,
        w,
        "Options",
        "closePrefsMenu",
        Some(HitAction::ShowMenu(String::new())),
        18,
    );
    if !screen.minimal {
        render_options_menu_authentic(screen, state, g, sprites, rect);
        return;
    }

    let mut rows: Vec<OptRow> = Vec::new();
    let add_buttons = |rows: &mut Vec<OptRow>, btns: Vec<OptBtn>| {
        let mut line: Vec<OptBtn> = Vec::new();
        let mut used = 0i32;
        for b in btns {
            let bw = display_width(&b.label) as i32 + 3;
            if !line.is_empty() && used + bw > w - 4 {
                rows.push(OptRow::Buttons(std::mem::take(&mut line)));
                used = 0;
            }
            used += bw;
            line.push(b);
        }
        if !line.is_empty() {
            rows.push(OptRow::Buttons(line));
        }
    };

    rows.push(OptRow::Header { text: "Save management".into(), anchor: Some("save") });
    add_buttons(
        &mut rows,
        vec![
            OptBtn { label: "Save".into(), fg: MENU.green, disabled: false, primary: true, danger: false, action: HitAction::SaveNow, tooltip: None },
            OptBtn { label: "Save & Quit".into(), fg: MENU.gold, disabled: false, primary: false, danger: false, action: HitAction::SaveAndQuit, tooltip: None },
            OptBtn { label: "Export save".into(), fg: MENU.ink, disabled: false, primary: false, danger: false, action: HitAction::ExportSave, tooltip: None },
            OptBtn { label: "Import save".into(), fg: MENU.ink, disabled: false, primary: false, danger: false, action: HitAction::ImportSave, tooltip: None },
        ],
    );

    let mut file_btns = vec![
        OptBtn { label: "Save to file".into(), fg: MENU.green, disabled: false, primary: false, danger: false, action: HitAction::OpenSaveFileModal, tooltip: None },
        OptBtn { label: "Load from file".into(), fg: MENU.ink, disabled: false, primary: false, danger: false, action: HitAction::OpenLoadFileModal, tooltip: None },
    ];
    if state.has_steam_save {
        file_btns.push(OptBtn {
            label: "Import Steam save".into(),
            fg: MENU.gold,
            disabled: false,
            primary: false,
            danger: false,
            action: HitAction::ImportSteamSave,
            tooltip: Some(TooltipSource::Static(format!(
                "<div class=\"name\">Import Steam save.cki</div><div class=\"line\"></div>Reads your Steam save file (read-only) into this TUI.<br><small>{}</small>",
                state.steam_save_display
            ))),
        });
    }
    add_buttons(&mut rows, file_btns);

    let cur_lang_name = LANGS
        .iter()
        .find(|lang| lang.code == state.lang_code)
        .map(|lang| lang.name_native)
        .unwrap_or("English");
    add_buttons(
        &mut rows,
        vec![
            OptBtn {
                label: format!("Language: {cur_lang_name}"),
                fg: MENU.ink,
                disabled: false,
                primary: false,
                danger: false,
                action: HitAction::ShowLangSelection,
                tooltip: Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Change language</div><div class=\"line\"></div>Current: <b>{cur_lang_name}</b>"
                ))),
            },
            OptBtn { label: "Check mod data".into(), fg: MENU.ink, disabled: false, primary: false, danger: false, action: HitAction::CheckModData, tooltip: None },
            OptBtn {
                label: match &state.available_update {
                    Some(v) => format!("Update v{v}"),
                    None => "Check updates".into(),
                },
                fg: if state.available_update.is_some() { MENU.gold } else { MENU.ink },
                disabled: state.update_in_progress,
                primary: state.available_update.is_some(),
                danger: false,
                action: HitAction::CheckForUpdates,
                tooltip: Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Cookie Clicker TUI v{}</div><div class=\"line\"></div>Check GitHub Releases for a newer version and update in-place.",
                    crate::updater::CURRENT_VERSION
                ))),
            },
            OptBtn { label: "Hotkeys (?)".into(), fg: MENU.ink, disabled: false, primary: false, danger: false, action: HitAction::ToggleHelp, tooltip: None },
        ],
    );
    rows.push(OptRow::Info(state.save_path_display.clone()));

    rows.push(OptRow::Header { text: "Audio".into(), anchor: Some("audio") });
    rows.push(OptRow::Volume);
    rows.push(OptRow::VolumeMusic);
    rows.push(OptRow::Toggle { pref_key: "bgMusic", label: "Music in background", desc: "Music keeps playing when unfocused", invert: false, on: g.prefs.bg_music });
    rows.push(OptRow::Toggle { pref_key: "cookiesound", label: "Alt cookie sound", desc: "How your cookie sounds when clicked", invert: false, on: g.prefs.cookiesound });

    rows.push(OptRow::Header { text: "Display".into(), anchor: Some("view") });
    rows.push(OptRow::DisplayMode);
    rows.push(OptRow::Eco);
    rows.push(OptRow::Toggle { pref_key: "fancy", label: "Fancy graphics", desc: "Visual improvements; disable for speed", invert: false, on: g.prefs.fancy });
    rows.push(OptRow::Toggle { pref_key: "particles", label: "Particles", desc: "Cookies falling down, click crumbs", invert: false, on: g.prefs.particles });
    rows.push(OptRow::Toggle { pref_key: "numbers", label: "Numbers", desc: "Numbers that pop up on cookie clicks", invert: false, on: g.prefs.numbers });
    rows.push(OptRow::Toggle { pref_key: "milk", label: "Milk", desc: "Only appears with enough achievements", invert: false, on: g.prefs.milk });
    rows.push(OptRow::Toggle { pref_key: "cursors", label: "Cursors", desc: "Visual display of your cursors", invert: false, on: g.prefs.cursors });
    rows.push(OptRow::Toggle { pref_key: "wobbly", label: "Wobbly cookie", desc: "Your cookie reacts when you click it", invert: false, on: g.prefs.wobbly });
    rows.push(OptRow::Toggle { pref_key: "crates", label: "Icon crates", desc: "Boxes around icons in Stats", invert: false, on: g.prefs.crates });
    rows.push(OptRow::Toggle { pref_key: "monospace", label: "Alt font", desc: "Display cookies in monospace/alt font", invert: false, on: g.prefs.monospace });
    rows.push(OptRow::Toggle { pref_key: "format", label: "Short numbers", desc: "Shorten big numbers (million, billion...)", invert: true, on: !g.prefs.format });

    rows.push(OptRow::Header { text: "Gameplay".into(), anchor: Some("play") });
    rows.push(OptRow::Toggle { pref_key: "notifs", label: "Fast notes", desc: "Notifications disappear much faster", invert: false, on: g.prefs.notifs });
    rows.push(OptRow::Toggle { pref_key: "warn", label: "Closing warning", desc: "Ask to confirm before quitting", invert: false, on: g.prefs.warn });
    rows.push(OptRow::Toggle { pref_key: "extraButtons", label: "Extra buttons", desc: "Add options on buildings like Mute", invert: false, on: g.prefs.extra_buttons });
    rows.push(OptRow::Toggle { pref_key: "askLumps", label: "Lump confirmation", desc: "Confirm before spending sugar lumps", invert: false, on: g.prefs.ask_lumps });
    rows.push(OptRow::Toggle { pref_key: "customGrandmas", label: "Custom grandmas", desc: "Patreon supporter grandma names", invert: false, on: g.prefs.custom_grandmas });
    rows.push(OptRow::Toggle { pref_key: "notScary", label: "Scary stuff", desc: "Toggle scary grandmapocalypse visuals", invert: true, on: !g.prefs.not_scary });
    rows.push(OptRow::Toggle { pref_key: "timeout", label: "Sleep mode timeout", desc: "Offline CpS kicks in when inactive", invert: false, on: g.prefs.timeout });
    rows.push(OptRow::Toggle { pref_key: "autosave", label: "Autosave", desc: "Save automatically every 60 seconds", invert: false, on: g.prefs.autosave });
    rows.push(OptRow::Toggle { pref_key: "showBackupWarning", label: "Backup reminders", desc: "Weekly reminder when loading your save", invert: false, on: g.prefs.show_backup_warning });
    rows.push(OptRow::AutoUpdate);

    // Owned Heavenly Selectors
    let sel_names = [
        ("Milk selector", "Milk selector"),
        ("Background selector", "Background selector"),
        ("Golden cookie sound selector", "GC Chime"),
        ("Jukebox", "Jukebox"),
    ];
    let mut owned_sels = Vec::new();
    for (uname, lbl) in sel_names {
        if let Some(uid) = upgrade_id_by_name(uname) {
            if g.upgrades[uid].unlocked {
                owned_sels.push(OptBtn {
                    label: lbl.to_string(),
                    fg: MENU.gold,
                    disabled: false,
                    primary: false,
                    danger: false,
                    action: HitAction::ClickUpgradeStore(uid),
                    tooltip: None,
                });
            }
        }
    }
    if !owned_sels.is_empty() {
        rows.push(OptRow::Header { text: "Selectors & Jukebox".into(), anchor: None });
        add_buttons(&mut rows, owned_sels);
    }

    if g.has("Wrapping paper") && g.ascension_mode == 0 {
        rows.push(OptRow::Header { text: "Gifts".into(), anchor: None });
        let gifted_out = g.has_buff("Gifted out").is_some();
        let can_gift = g.cookies >= 1e9 && !gifted_out;
        let gift_tip = |title: &str| {
            let mut s = format!("<b>{title}</b>");
            if gifted_out {
                s.push_str("<br>You've already sent or redeemed a gift recently.");
            }
            if g.cookies < 1e9 {
                s.push_str(&format!(
                    "<br>You need at least {} cookies in bank to send and receive gifts.",
                    fmt(g, 1e9, 0)
                ));
            }
            Some(TooltipSource::Static(s))
        };
        add_buttons(
            &mut rows,
            vec![
                OptBtn { label: "Send a gift".into(), fg: if can_gift { THEME.pink } else { THEME.text_dim }, disabled: !can_gift, primary: false, danger: false, action: HitAction::OpenGiftSend, tooltip: gift_tip("Send a gift") },
                OptBtn { label: "Redeem a gift".into(), fg: if can_gift { MENU.green } else { THEME.text_dim }, disabled: !can_gift, primary: false, danger: false, action: HitAction::OpenGiftRedeem, tooltip: gift_tip("Redeem a gift") },
            ],
        );
    }

    if g.sesame {
        rows.push(OptRow::Header { text: "Debug (Open Sesame)".into(), anchor: None });
        add_buttons(
            &mut rows,
            vec![
                OptBtn { label: "Toggle Debug Panel".into(), fg: THEME.pink, disabled: false, primary: false, danger: false, action: HitAction::ToggleSesamePanel, tooltip: None },
                OptBtn { label: "x1000 Cookies".into(), fg: MENU.gold, disabled: false, primary: false, danger: false, action: HitAction::SesameAction("x1000".into()), tooltip: None },
                OptBtn { label: "Spawn Golden Cookie".into(), fg: MENU.gold, disabled: false, primary: false, danger: false, action: HitAction::SpawnSesameGolden, tooltip: None },
                OptBtn { label: "Ruin The Fun".into(), fg: MENU.red, disabled: false, primary: false, danger: true, action: HitAction::SesameAction("ruin".into()), tooltip: None },
            ],
        );
    }

    rows.push(OptRow::Header { text: "Reset".into(), anchor: None });
    add_buttons(
        &mut rows,
        vec![OptBtn {
            label: "Wipe save".into(),
            fg: MENU.red,
            disabled: false,
            primary: false,
            danger: true,
            action: HitAction::TriggerHardReset,
            tooltip: None,
        }],
    );

    // On short screens put the tabs on the banner rule. Keep the section
    // heading and its first control visible together when jumping with Tab.
    let tight = screen.minimal && h < 8;
    let tabs_y = y + if tight { 1 } else { 2 };
    let list_y = tabs_y + 1;
    let hint_h = if tight { (h - 4).clamp(0, 1) } else { 2 };
    let list_h = (y + h - list_y - hint_h).max(1) as usize;
    let max_scroll = rows.len().saturating_sub(list_h);
    let start = state.scroll_get("options").min(max_scroll);
    state.scroll_set("options", start);

    let anchors: Vec<(String, usize)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match r {
            OptRow::Header { anchor: Some(a), .. } => Some((a.to_string(), i)),
            _ => None,
        })
        .collect();

    let active_jump = anchors
        .iter()
        .find(|(id, idx)| *id == state.options_jump && (*idx).min(max_scroll) == start)
        .map(|(id, _)| id.clone());
    let current = active_jump.unwrap_or_else(|| {
        anchors
            .iter()
            .rev()
            .find(|(_, idx)| *idx <= start)
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| "save".to_string())
    });
    state.options_jump = current.clone();
    state.options_anchors = anchors;

    let tab_choices = [
        TabChoice { id: "save", label: "Save", short: "Save", action: HitAction::OptionsJump("save".into()) },
        TabChoice { id: "audio", label: "Audio", short: "Audio", action: HitAction::OptionsJump("audio".into()) },
        TabChoice { id: "view", label: "Display", short: "View", action: HitAction::OptionsJump("view".into()) },
        TabChoice { id: "play", label: "Gameplay", short: "Play", action: HitAction::OptionsJump("play".into()) },
    ];
    tabs(screen, state, x, tabs_y, w, &tab_choices, &current, "optionsSection-", false);

    let mut scroll_hit = HitRegion::new("optionsScrollArea", x, list_y, w, list_h as i32, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "options".to_string(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    let avail_w = if max_scroll > 0 { w - 1 } else { w };
    let mut hint = String::new();
    screen.push_clip(x, list_y, avail_w, list_h as i32);

    for i in 0..list_h {
        let idx = i + start;
        if idx >= rows.len() {
            break;
        }
        let ry = list_y + i as i32;
        match &rows[idx] {
            OptRow::Header { text, .. } => subsection_title(screen, x, ry, avail_w, text),
            OptRow::DisplayMode => {
                let mode_hint = render_display_mode_selector(screen, state, x, ry, avail_w, false);
                if !mode_hint.is_empty() {
                    hint = mode_hint;
                }
            }
            OptRow::Eco => {
                let desc = "8 FPS cap with normal game speed";
                let hot = pref_row(
                    screen,
                    state,
                    x,
                    ry,
                    avail_w,
                    "Eco mode",
                    desc,
                    state.eco,
                    "optToggle-eco",
                    HitAction::ToggleEco,
                );
                if hot {
                    hint = desc.to_string();
                }
            }
            OptRow::AutoUpdate => {
                let desc = "Check GitHub Releases on startup";
                let hot = pref_row(
                    screen,
                    state,
                    x,
                    ry,
                    avail_w,
                    "Auto-check updates",
                    desc,
                    state.update_check_enabled,
                    "optToggle-updateCheck",
                    HitAction::ToggleUpdateCheck,
                );
                if hot {
                    hint = desc.to_string();
                }
            }
            OptRow::Info(path) => {
                let max_p = (avail_w - 4).max(4) as usize;
                let mut suffix = path.as_str();
                let mut width = display_width(path);
                let text_bg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(menu.base) };
                if width > max_p {
                    for (i, ch) in path.char_indices() {
                        width -= if is_wide_codepoint(ch as u32) { 2 } else { 1 };
                        if width < max_p {
                            suffix = &path[i + ch.len_utf8()..];
                            break;
                        }
                    }
                    screen.set_cell(x + 2, ry, '…', menu.muted, text_bg, 0);
                }
                let offset = i32::from(suffix.len() < path.len());
                screen.draw_text(x + 2 + offset, ry, suffix, menu.muted, text_bg, 0, max_p - offset as usize);
                let mut phit = HitRegion::new("profilePath", x + 1, ry, avail_w - 2, 1, 16);
                phit.tooltip = Some(TooltipSource::Static(format!("<b>TUI save</b><br>{path}")));
                screen.add_hit(phit);
            }
            OptRow::Volume => {
                volume_row(screen, state, g, x, ry, avail_w, false);
                if over(state, x, ry, avail_w, 1) {
                    hint = "Click, drag or scroll on the volume bar.".to_string();
                }
            }
            OptRow::VolumeMusic => {
                volume_row(screen, state, g, x, ry, avail_w, true);
                if over(state, x, ry, avail_w, 1) {
                    hint = "Click, drag or scroll on the volume bar.".to_string();
                }
            }
            OptRow::Buttons(btns) => {
                let mut bx = x + 1;
                let gap = if btns.len() > 1 && avail_w >= 32 { 1 } else { 0 };
                let total_gap = gap * (btns.len() as i32 - 1);
                let sizes: Vec<i32> = btns
                    .iter()
                    .map(|b| (display_width(&b.label) as i32 + 2).min(avail_w - 2))
                    .collect();
                let sum_sizes: i32 = sizes.iter().sum();
                let mut spare = (avail_w - 2 - total_gap - sum_sizes).max(0);
                for (j, b) in btns.iter().enumerate() {
                    let rem = (btns.len() - j) as i32;
                    let pad = spare / rem;
                    let bw = (sizes[j] + pad).min(avail_w - 1 - (bx - x)).max(1);
                    button(
                        screen,
                        state,
                        bx,
                        ry,
                        bw,
                        &b.label,
                        ButtonOpts {
                            id: format!("optBtn-{idx}-{j}"),
                            disabled: b.disabled,
                            fg: Some(b.fg),
                            primary: b.primary,
                            danger: b.danger,
                            on_click: Some(b.action.clone()),
                            tooltip: b.tooltip.clone(),
                            ..Default::default()
                        },
                    );
                    bx += bw + gap;
                    spare -= pad;
                }
            }
            OptRow::Toggle { pref_key, label, desc, on, .. } => {
                let hot = pref_row(
                    screen,
                    state,
                    x,
                    ry,
                    avail_w,
                    label,
                    desc,
                    *on,
                    &format!("optToggle-{pref_key}"),
                    HitAction::TogglePref((*pref_key).to_string()),
                );
                if hot {
                    hint = (*desc).to_string();
                }
            }
        }
    }
    screen.pop_clip();

    if max_scroll > 0 {
        screen.draw_scrollbar(x + w - 1, list_y, list_h as i32, start, rows.len(), list_h);
    }
    if hint_h == 0 { return; }
    if hint.is_empty() {
        hint = if tight { "Tab: next section" } else { "Hover for details. Tab jumps between sections." }.into();
    }
    if screen.minimal || screen.pixels.is_none() {
        let hint_y = y + h - hint_h;
        screen.fill_rect(x, hint_y, w, hint_h, ' ', menu.muted, Some(menu.well), 0);
        for (i, t) in wrap_text_lines(&hint, (w - 2).max(4) as usize, hint_h as usize).iter().enumerate() {
            screen.draw_centered(x + 1, hint_y + i as i32, w - 2, t, menu.muted, Some(menu.well), ATTR_ITALIC);
        }
    } else {
        screen.paint_rgba_surface(x, y + h - 2, w, 2, "optHintBar", &BlitOpts::default(), |_, j, _, _| {
            if j == 0 { [255, 255, 255, 36] } else { [0, 0, 0, 140] }
        });
        for (i, t) in wrap_text_lines(&hint, (w - 2).max(4) as usize, 2).iter().enumerate() {
            caption(screen, (x + 1) as f64, (y + h - 2 + i as i32) as f64, (w - 2) as f64, t, 0x999999, 0.80, 1.0, false);
        }
    }
}

/* ============================================================================
   STATS MENU
   ============================================================================ */

struct StatsTotals {
    normal_achievs: usize,
    shadow_owned: usize,
    normal_upgrades: usize,
    prestige_total: usize,
    prestige_owned: usize,
}

fn get_stats_totals(g: &GameState) -> StatsTotals {
    let mut normal_achievs = 0;
    let mut shadow_owned = 0;
    for (id, a) in ACHIEVEMENTS.iter().enumerate() {
        match a.pool {
            AchievPool::Shadow => {
                if g.achievements[id].won {
                    shadow_owned += 1;
                }
            }
            AchievPool::Dungeon => {}
            AchievPool::Normal => normal_achievs += 1,
        }
    }
    let mut normal_upgrades = 0;
    let mut prestige_total = 0;
    let mut prestige_owned = 0;
    for (id, u) in UPGRADES.iter().enumerate() {
        match u.pool {
            Pool::Prestige => {
                prestige_total += 1;
                if g.upgrades[id].bought {
                    prestige_owned += 1;
                }
            }
            Pool::Debug | Pool::Toggle => {}
            _ => normal_upgrades += 1,
        }
    }
    StatsTotals {
        normal_achievs,
        shadow_owned,
        normal_upgrades,
        prestige_total,
        prestige_owned,
    }
}

fn draw_inline_stat_listing(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    value: &str,
    suffix: &str,
    suffix_fg: i32,
    icon_kind: Option<&'static str>,
    tiny_cookie_clickable: bool,
    mouse_x: i32,
    mouse_y: i32,
) {
    let px_mode = screen.pixels.is_some();
    if !px_mode {
        let mut cx = x + 2;
        let lim = x + w - 1;
        if !label.is_empty() {
            let n = screen.draw_text(cx, y, label, 0x999999, None, ATTR_BOLD, (lim - cx).max(1) as usize) as i32;
            cx += n + 1;
        }
        if icon_kind == Some("cookie") && cx + 2 < lim {
            let hot = mouse_y == y && mouse_x >= cx && mouse_x < cx + 2;
            if let Some(sp) = sprites.get_full_sprite("perfectCookie.png", 1.5, 1.0) {
                screen.blit_sprite(&sp, cx as f64, y as f64, &BlitOpts { brightness: if hot { 1.3 } else { 1.0 }, ..Default::default() });
            }
            if tiny_cookie_clickable {
                let mut tch = HitRegion::new("tinyCookieEasterEgg", cx, y, 2, 1, 18);
                tch.on_click = Some(HitAction::ClickTinyCookie);
                screen.add_hit(tch);
            }
            cx += 2;
        }
        if !value.is_empty() && cx < lim {
            let n = screen.draw_text(cx, y, value, 0xffffff, None, ATTR_BOLD, (lim - cx).max(1) as usize) as i32;
            cx += n + 1;
        }
        if !suffix.is_empty() && cx < lim {
            if let Some((pre, warn)) = suffix.split_once("|WARN|") {
                let n = screen.draw_text(cx, y, pre, 0xaaaaaa, None, 0, (lim - cx).max(1) as usize) as i32;
                cx += n + 1;
                if cx < lim {
                    screen.draw_text(cx, y, warn, suffix_fg, None, 0, (lim - cx).max(1) as usize);
                }
            } else {
                screen.draw_text(cx, y, suffix, suffix_fg, None, 0, (lim - cx).max(1) as usize);
            }
        }
        return;
    }

    let cw = screen.pixels.as_ref().map(|p| p.cw as f64).unwrap_or(10.0);
    let mut cx = (x + 2) as f64;
    let right_lim = (x + w - 1) as f64;
    let scale = 0.82;
    let top = y as f64 + 0.08;

    if !label.is_empty() {
        let lbl = format!("{label} ");
        let px_w = screen.pixels.as_mut().map(|p| p.measure_label(&lbl, scale, ATTR_SANS)).unwrap_or(0);
        // Real `.listing b` (`style.css:222-226`): bold muted white (`opacity: 0.6`)
        let _ = screen.draw_pixel_label(&lbl, cx, top, 0x999999, 1.0, scale, ATTR_SANS);
        cx += px_w as f64 / cw;
    }

    if let Some(kind) = icon_kind {
        let iw = (0.85 / screen.cell_aspect().max(0.25)).clamp(1.1, 1.9);
        let ix = cx.floor() as i32;
        let hot = mouse_y == y && mouse_x >= ix && mouse_x < ix + 2;
        if kind == "cookie" {
            if let Some(sp) = sprites.get_full_sprite("perfectCookie.png", iw, 0.85) {
                screen.blit_sprite(
                    &sp,
                    cx,
                    y as f64 + 0.07,
                    &BlitOpts {
                        brightness: if hot && tiny_cookie_clickable { 1.35 } else { 1.0 },
                        ..Default::default()
                    },
                );
            }
            if tiny_cookie_clickable {
                let mut tch = HitRegion::new("tinyCookieEasterEgg", ix, y, 2, 1, 18);
                tch.on_click = Some(HitAction::ClickTinyCookie);
                tch.tooltip = Some(TooltipSource::Static(
                    "<div class=\"name\">Tiny Cookie</div><div class=\"line\"></div>Wait... is that a tiny clickable cookie?".to_string(),
                ));
                screen.add_hit(tch);
            }
            cx += iw + 0.25;
        } else if kind == "lump" {
            if let Some(sp) = sprites.get_icon([29, 14], iw, 0.90) {
                screen.blit_sprite(&sp, cx, y as f64 + 0.05, &BlitOpts::default());
            }
            cx += iw + 0.25;
        } else if kind == "hc" {
            if let Some(sp) = sprites.get_icon([19, 7], iw, 0.90) {
                screen.blit_sprite(&sp, cx, y as f64 + 0.05, &BlitOpts::default());
            }
            cx += iw + 0.25;
        }
    }

    if !value.is_empty() && cx < right_lim {
        let rem = (right_lim - cx).max(1.0);
        let t = truncate_text(value, (rem * 1.45).ceil() as usize);
        let px_w = screen.pixels.as_mut().map(|p| p.measure_label(&t, scale, ATTR_SANS)).unwrap_or(0);
        let _ = screen.draw_pixel_label(&t, cx, top, 0xffffff, 1.0, scale, ATTR_SANS);
        cx += px_w as f64 / cw + 0.30;
    }

    if !suffix.is_empty() && cx < right_lim {
        let rem = (right_lim - cx).max(1.0);
        // Support `main.js:6871-6874`: split `|WARN|` marker so `(multiplier: ...)` renders
        // in muted `<small>` and ONLY `(withered: N%)` renders in red `.warning`.
        if let Some((pre, warn)) = suffix.split_once("|WARN|") {
            let pre_t = truncate_text(pre, (rem * 1.6).ceil() as usize);
            let pre_px = screen.pixels.as_mut().map(|p| p.measure_label(&pre_t, 0.74, ATTR_SANS_REG)).unwrap_or(0);
            let _ = screen.draw_pixel_label(&pre_t, cx, top + 0.03, 0xaaaaaa, 0.95, 0.74, ATTR_SANS_REG);
            cx += pre_px as f64 / cw + 0.25;
            if cx < right_lim {
                let wrem = (right_lim - cx).max(1.0);
                let wt = truncate_text(warn, (wrem * 1.6).ceil() as usize);
                let _ = screen.draw_pixel_label(&wt, cx, top + 0.03, suffix_fg, 1.0, 0.74, ATTR_SANS_REG);
            }
        } else {
            let t = truncate_text(suffix, (rem * 1.6).ceil() as usize);
            let _ = screen.draw_pixel_label(&t, cx, top + 0.03, suffix_fg, 0.95, 0.74, ATTR_SANS_REG);
        }
    }
}

fn render_stats_unified(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let bg = palette(screen).base;
    let totals = get_stats_totals(g);
    let (crate_w, crate_h) = crate_size(screen);
    let (icon_w, icon_h) = crate_icon_size(screen, crate_w, crate_h);
    let avail_w = (w - 1).max(8);
    let crate_cols = ((avail_w - 3) / crate_w).max(1) as usize;
    let trophy_w = (1.5 / screen.cell_aspect().max(0.25)).clamp(2.0, 3.4);
    let trophy_step = trophy_w.ceil() as i32;
    let per_strip = ((avail_w - 4) / trophy_step.max(2)).max(1) as usize;

    enum UniStatRow {
        Blank,
        Sec(&'static str),
        SubLabel(String, i32),
        Listing {
            label: String,
            value: String,
            suffix: String,
            suffix_fg: i32,
            icon: Option<&'static str>,
            tiny_cookie: bool,
        },
        MilkStrip { offset: usize, max_rank: usize },
        SantaStrip { offset: usize, level: usize },
        DragonStrip { offset: usize, level: usize },
        CrateRow { is_upg: bool, mode: &'static str, ids: Vec<usize>, sub_row: usize },
    }

    let mut rows: Vec<UniStatRow> = Vec::new();
    let push_crates = |rows: &mut Vec<UniStatRow>, is_upg: bool, mode: &'static str, items: &[usize]| {
        if items.is_empty() {
            return;
        }
        for chunk in items.chunks(crate_cols) {
            for sr in 0..(crate_h as usize) {
                rows.push(UniStatRow::CrateRow {
                    is_upg,
                    mode,
                    ids: if sr == 0 { chunk.to_vec() } else { Vec::new() },
                    sub_row: sr,
                });
            }
        }
    };

    let now = g.current_time_ms();
    let time_in_secs = ((now - g.start_date) / 1000.0).max(0.0);
    let full_secs = ((now - g.full_date) / 1000.0).max(0.0);
    let drop_mult = g.drop_rate_mult();
    let heavenly_mult = g.get_heavenly_multiplier();

    // 1. General (`main.js:6860-6886`)
    rows.push(UniStatRow::Sec("General"));
    let can_tiny = !g.has_achiev("Tiny cookie");
    rows.push(UniStatRow::Listing {
        label: "Cookies in bank:".into(),
        value: fmt(g, g.cookies, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: Some("cookie"),
        tiny_cookie: can_tiny,
    });
    rows.push(UniStatRow::Listing {
        label: "Cookies baked (this ascension):".into(),
        value: fmt(g, g.cookies_earned, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: Some("cookie"),
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Cookies baked (all time):".into(),
        value: fmt(g, g.cookies_earned + g.cookies_reset, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: Some("cookie"),
        tiny_cookie: false,
    });
    if g.cookies_reset > 0.0 {
        rows.push(UniStatRow::Listing {
            label: "Cookies forfeited by ascending:".into(),
            value: fmt(g, g.cookies_reset, 0),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: Some("cookie"),
            tiny_cookie: false,
        });
    }
    if g.resets > 0 {
        let full_str = if g.full_date == 0.0 {
            "a long while ago".to_string()
        } else if full_secs < 1.0 {
            "just now".to_string()
        } else {
            format!("{} ago", fmt_time(g, full_secs * g.fps))
        };
        rows.push(UniStatRow::Listing {
            label: "Legacy started:".into(),
            value: format!(
                "{full_str}, with {} ascension{}",
                fmt(g, g.resets as f64, 0),
                if g.resets == 1 { "" } else { "s" }
            ),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
    }
    let start_str = if time_in_secs < 1.0 {
        "just now".to_string()
    } else {
        format!("{} ago", fmt_time(g, time_in_secs * g.fps))
    };
    rows.push(UniStatRow::Listing {
        label: "Run started:".into(),
        value: start_str,
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Buildings owned:".into(),
        value: fmt(g, g.buildings_owned as f64, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    let mult_str = format!("(multiplier: {}%)", fmt(g, (g.global_cps_mult * 100.0).round(), 0));
    if g.cps_sucked > 0.0 {
        let wpct = (g.cps_sucked * 100.0).round();
        rows.push(UniStatRow::Listing {
            label: "Cookies per second:".into(),
            value: fmt(g, g.cookies_ps, 1),
            suffix: format!("{mult_str}|WARN|(withered: {}%)", fmt(g, wpct, 0)),
            suffix_fg: 0xcc3333,
            icon: None,
            tiny_cookie: false,
        });
    } else {
        rows.push(UniStatRow::Listing {
            label: "Cookies per second:".into(),
            value: fmt(g, g.cookies_ps, 1),
            suffix: mult_str,
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
    }
    rows.push(UniStatRow::Listing {
        label: "Raw cookies per second:".into(),
        value: fmt(g, g.cookies_ps_raw, 1),
        suffix: format!("(highest this ascension: {})", fmt(g, g.cookies_ps_raw_highest, 1)),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Cookies per click:".into(),
        value: fmt(g, g.computed_mouse_cps, 1),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Cookie clicks:".into(),
        value: fmt(g, g.cookie_clicks as f64, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Hand-made cookies:".into(),
        value: fmt(g, g.handmade_cookies, 0),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::Listing {
        label: "Golden cookie clicks:".into(),
        value: fmt(g, g.golden_clicks_local as f64, 0),
        suffix: format!("(all time: {})", fmt(g, g.golden_clicks as f64, 0)),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    if (drop_mult - 1.0).abs() > 1e-6 {
        rows.push(UniStatRow::Listing {
            label: "Random drop multiplier:".into(),
            value: format!("x{}", fmt(g, drop_mult, 2)),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
    }
    if g.cookies_sent > 0 || g.cookies_received > 0 {
        rows.push(UniStatRow::Listing {
            label: "Cookies gifted / received:".into(),
            value: format!(
                "{} / {}",
                fmt(g, g.cookies_sent as f64, 0),
                fmt(g, g.cookies_received as f64, 0)
            ),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
    }
    rows.push(UniStatRow::Listing {
        label: "Running version:".into(),
        value: g.version.to_string(),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });

    // 2. Special (`main.js:6887-6909`)
    let wrath_label = match g.elder_wrath {
        1 => "awoken",
        2 => "displeased",
        3 => "angered",
        _ if g.pledges > 0 => "appeased",
        _ => "",
    };
    let has_special = g.resets > 0
        || !g.season.is_empty()
        || g.research_t > 0.0
        || !wrath_label.is_empty()
        || g.pledge_t > 0.0
        || g.wrinklers_popped > 0
        || g.reindeer_clicked > 0
        || (g.can_lumps() && g.lumps_total > -1.0)
        || g.has("A festive hat")
        || g.has("A crumbly egg");
    if has_special {
        rows.push(UniStatRow::Blank);
        rows.push(UniStatRow::Sec("Special"));
        if g.resets > 0 {
            if let Some((mname, _)) = ASCENSION_MODES.get(g.ascension_mode as usize) {
                rows.push(UniStatRow::Listing {
                    label: "Challenge mode:".into(),
                    value: (*mname).to_string(),
                    suffix: String::new(),
                    suffix_fg: 0xaaaaaa,
                    icon: None,
                    tiny_cookie: false,
                });
            }
        }
        if !g.season.is_empty() {
            let s_name = SEASONS.iter().find(|s| s.key == g.season).map(|s| s.name).unwrap_or(g.season.as_str());
            let s_rem = if g.season_t > 0.0 { format!("({} remaining)", fmt_time(g, g.season_t)) } else { String::new() };
            rows.push(UniStatRow::Listing {
                label: "Seasonal event:".into(),
                value: s_name.to_string(),
                suffix: s_rem,
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
            if g.season == "fools" {
                rows.push(UniStatRow::Listing {
                    label: "Money made from selling cookies:".into(),
                    value: format!("{} cookie dollars", fmt(g, g.cookies_earned * 0.08, 2)),
                    suffix: String::new(),
                    suffix_fg: 0xaaaaaa,
                    icon: None,
                    tiny_cookie: false,
                });
            }
        }
        if g.research_t > 0.0 {
            rows.push(UniStatRow::Listing {
                label: "Research:".into(),
                value: format!("{} remaining", fmt_time(g, g.research_t)),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
        }
        if !wrath_label.is_empty() {
            rows.push(UniStatRow::Listing {
                label: "Grandmatriarchs status:".into(),
                value: wrath_label.to_string(),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
        }
        if g.pledge_t > 0.0 {
            rows.push(UniStatRow::Listing {
                label: "Pledge:".into(),
                value: format!("{} remaining", fmt_time(g, g.pledge_t)),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
        }
        if g.wrinklers_popped > 0 {
            rows.push(UniStatRow::Listing {
                label: "Wrinklers popped:".into(),
                value: fmt(g, g.wrinklers_popped as f64, 0),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
        }
        if g.can_lumps() && g.lumps_total > -1.0 {
            rows.push(UniStatRow::Listing {
                label: "Sugar lumps harvested:".into(),
                value: fmt(g, g.lumps_total, 0),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: Some("lump"),
                tiny_cookie: false,
            });
        }
        if g.reindeer_clicked > 0 {
            rows.push(UniStatRow::Listing {
                label: "Reindeer found:".into(),
                value: fmt(g, g.reindeer_clicked as f64, 0),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
        }
        if g.has("A festive hat") {
            let slv = g.santa_level.min(14);
            rows.push(UniStatRow::SubLabel("Santa stages unlocked:".into(), 0x999999));
            let mut off = 0;
            while off <= slv {
                rows.push(UniStatRow::SantaStrip { offset: off, level: slv });
                off += per_strip;
            }
        }
        if g.has("A crumbly egg") {
            rows.push(UniStatRow::SubLabel("Dragon training:".into(), 0x999999));
            let main_levels = [0usize, 4, 8, DRAGON_LEVELS.len() - 3, DRAGON_LEVELS.len() - 2, DRAGON_LEVELS.len() - 1];
            let shown_n = main_levels.iter().filter(|&&lv| g.dragon_level >= lv).count();
            let mut off = 0;
            while off < shown_n {
                rows.push(UniStatRow::DragonStrip { offset: off, level: g.dragon_level });
                off += per_strip;
            }
        }
    }

    // Partition upgrades identically to `main.js:6702-6730`
    let mut all_upgs: Vec<usize> = (0..UPGRADES.len()).collect();
    all_upgs.sort_by(|&a, &b| {
        UPGRADES[a].order.partial_cmp(&UPGRADES[b].order).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut prestige_upgs = Vec::new();
    let mut normal_upgs = Vec::new();
    let mut cookie_upgs = Vec::new();
    let mut debug_upgs = Vec::new();
    for id in all_upgs {
        if !g.upgrades[id].bought {
            continue;
        }
        match UPGRADES[id].pool {
            Pool::Prestige => prestige_upgs.push(id),
            Pool::Cookie => cookie_upgs.push(id),
            Pool::Debug => debug_upgs.push(id),
            Pool::Toggle => {}
            _ => normal_upgs.push(id),
        }
    }

    // 3. Prestige (`main.js:6910-6921`)
    if g.prestige > 0.0 || !prestige_upgs.is_empty() {
        rows.push(UniStatRow::Blank);
        rows.push(UniStatRow::Sec("Prestige"));
        rows.push(UniStatRow::Listing {
            label: "Prestige level:".into(),
            value: fmt(g, g.prestige, 0),
            suffix: format!(
                "at {}% of its potential (+{}% CpS)",
                fmt(g, heavenly_mult * 100.0, 1),
                fmt(g, g.prestige * g.heavenly_power * heavenly_mult, 1)
            ),
            suffix_fg: 0xcccccc,
            icon: Some("hc"),
            tiny_cookie: false,
        });
        rows.push(UniStatRow::Listing {
            label: "Heavenly chips:".into(),
            value: fmt(g, g.heavenly_chips, 0),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
        if !prestige_upgs.is_empty() {
            let pct = (totals.prestige_owned * 100) / totals.prestige_total.max(1);
            rows.push(UniStatRow::Listing {
                label: "Prestige upgrades unlocked:".into(),
                value: format!("{}/{} ({pct}%)", totals.prestige_owned, totals.prestige_total),
                suffix: String::new(),
                suffix_fg: 0xaaaaaa,
                icon: None,
                tiny_cookie: false,
            });
            push_crates(&mut rows, true, "prestige", &prestige_upgs);
        }
    }

    // 4. Upgrades (`main.js:6923-6932`)
    rows.push(UniStatRow::Blank);
    let upgrades_anchor = rows.len();
    rows.push(UniStatRow::Sec("Upgrades"));
    if !debug_upgs.is_empty() {
        rows.push(UniStatRow::SubLabel("Debug".into(), 0x999999));
        push_crates(&mut rows, true, "debug", &debug_upgs);
    }
    let upg_pct = (g.upgrades_owned as usize * 100) / totals.normal_upgrades.max(1);
    rows.push(UniStatRow::Listing {
        label: "Upgrades unlocked:".into(),
        value: format!("{}/{} ({upg_pct}%)", g.upgrades_owned, totals.normal_upgrades),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    push_crates(&mut rows, true, "upgrades", &normal_upgs);
    if !cookie_upgs.is_empty() {
        rows.push(UniStatRow::SubLabel("Cookies".into(), 0x999999));
        push_crates(&mut rows, true, "cookie", &cookie_upgs);
    }

    // 5. Achievements (`main.js:6933-6943`)
    rows.push(UniStatRow::Blank);
    let achievs_anchor = rows.len();
    rows.push(UniStatRow::Sec("Achievements"));
    let ach_pct = (g.achievements_owned as usize * 100) / totals.normal_achievs.max(1);
    rows.push(UniStatRow::Listing {
        label: "Achievements unlocked:".into(),
        value: format!("{}/{} ({ach_pct}%)", g.achievements_owned, totals.normal_achievs),
        suffix: if totals.shadow_owned > 0 {
            format!("(+{})", totals.shadow_owned)
        } else {
            String::new()
        },
        suffix_fg: 0x9944cc,
        icon: None,
        tiny_cookie: false,
    });
    if g.kitten_mult > 1.0001 {
        rows.push(UniStatRow::Listing {
            label: "Kitten multiplier:".into(),
            value: format!("{}%", fmt(g, (g.kitten_mult * 100.0).round(), 0)),
            suffix: String::new(),
            suffix_fg: 0xaaaaaa,
            icon: None,
            tiny_cookie: false,
        });
    }
    let milk_vis = get_milk_visual(g);
    let max_milk_rank = (g.milk_progress.floor() as usize).min(MILKS.len() - 1);
    rows.push(UniStatRow::Listing {
        label: "Milk:".into(),
        value: milk_vis.name.to_string(),
        suffix: String::new(),
        suffix_fg: 0xaaaaaa,
        icon: None,
        tiny_cookie: false,
    });
    rows.push(UniStatRow::SubLabel("Milk flavors unlocked:".into(), 0x999999));
    let mut moff = 0;
    while moff <= max_milk_rank {
        rows.push(UniStatRow::MilkStrip { offset: moff, max_rank: max_milk_rank });
        moff += per_strip;
    }
    rows.push(UniStatRow::SubLabel(
        "(Milk is gained with each achievement. It can unlock unique upgrades over time.)".into(),
        0x777777,
    ));

    let mut normal_ach: Vec<usize> = (0..ACHIEVEMENTS.len())
        .filter(|&id| ACHIEVEMENTS[id].pool == AchievPool::Normal)
        .collect();
    normal_ach.sort_unstable_by(|&a, &b| {
        ACHIEVEMENTS[a]
            .order
            .partial_cmp(&ACHIEVEMENTS[b].order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(&b))
    });
    push_crates(&mut rows, false, "achievs", &normal_ach);

    let mut shadow_ach: Vec<usize> = (0..ACHIEVEMENTS.len())
        .filter(|&id| ACHIEVEMENTS[id].pool == AchievPool::Shadow && (g.achievements[id].won || g.sesame))
        .collect();
    shadow_ach.sort_unstable_by(|&a, &b| {
        ACHIEVEMENTS[a]
            .order
            .partial_cmp(&ACHIEVEMENTS[b].order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(&b))
    });
    if !shadow_ach.is_empty() {
        rows.push(UniStatRow::Blank);
        rows.push(UniStatRow::SubLabel(
            "Shadow achievements (These do not give milk.)".into(),
            0x999999,
        ));
        push_crates(&mut rows, false, "shadow", &shadow_ach);
    }

    // Honor programmatic/Tab section jumps (e.g. `awards.png` preview & crate tests)
    if state.stats_tab != state.stats_tab_synced {
        let jump_to = match state.stats_tab.as_str() {
            "upgrades" => upgrades_anchor,
            "achievs" => achievs_anchor,
            _ => 0,
        };
        state.scroll_set("stats", jump_to);
        state.stats_tab_synced = state.stats_tab.clone();
    }

    let vis_h = h.max(1) as usize;
    let max_scroll = rows.len().saturating_sub(vis_h);
    let cur_scroll = state.scroll_get("stats").min(max_scroll);
    state.scroll_set("stats", cur_scroll);

    let mut scroll_hit = HitRegion::new("statsScrollArea", x, y, w, h, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "stats".to_string(),
        step: 3,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    let mouse = state.mouse;
    let pixel_mode = screen.pixels.is_some();
    screen.push_clip(x, y, avail_w, h);

    for i in 0..vis_h {
        let idx = cur_scroll + i;
        if idx >= rows.len() {
            break;
        }
        let ry = y + i as i32;
        match &rows[idx] {
            UniStatRow::Blank => {}
            UniStatRow::Sec(title) => subsection_title(screen, x, ry, avail_w, title),
            UniStatRow::SubLabel(txt, fg) => {
                if pixel_mode {
                    label_left(screen, (x + 2) as f64, ry as f64, (avail_w - 3).max(1) as f64, txt, *fg, 0.80, 0.92, false, *fg == 0x999999);
                } else {
                    screen.draw_text(x + 2, ry, txt, *fg, None, 0, (avail_w - 3).max(1) as usize);
                }
            }
            UniStatRow::Listing { label, value, suffix, suffix_fg, icon, tiny_cookie } => {
                draw_inline_stat_listing(
                    screen, sprites, x, ry, avail_w, label, value, suffix, *suffix_fg, *icon, *tiny_cookie, mouse.x, mouse.y,
                );
            }
            UniStatRow::MilkStrip { offset, max_rank } => {
                let mut mx = x + 2;
                let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                for rank in *offset..=(*max_rank).min(*offset + per_strip - 1) {
                    if mx + trophy_step > x + avail_w {
                        break;
                    }
                    let m = &MILKS[rank];
                    if let Some(sp) = sprites.get_icon(m.icon, iw, 1.0) {
                        screen.blit_sprite(&sp, mx as f64, ry as f64, &BlitOpts { fallback_bg: Some(bg), ..Default::default() });
                    }
                    let mut mhit = HitRegion::new(format!("milkRank-{rank}"), mx, ry, trophy_step.max(2), 1, 18);
                    let req = if rank == 0 { "starter milk".to_string() } else { format!("for {} achievements", fmt(g, (rank * 25) as f64, 0)) };
                    mhit.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">Rank {} - {}</div><div class=\"line\"></div><small>({req})</small>",
                        rank + 1, m.name
                    )));
                    screen.add_hit(mhit);
                    mx += trophy_step;
                }
            }
            UniStatRow::SantaStrip { offset, level } => {
                let mut sx = x + 2;
                let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                for lv in *offset..=(*level).min(*offset + per_strip - 1) {
                    if sx + trophy_step > x + avail_w {
                        break;
                    }
                    if let Some(sp) = sprites.get_santa_frame(lv, iw, 1.0) {
                        screen.blit_sprite(&sp, sx as f64, ry as f64, &BlitOpts { fallback_bg: Some(bg), ..Default::default() });
                    }
                    let mut sh = HitRegion::new(format!("santaStage-{lv}"), sx, ry, trophy_step.max(2), 1, 18);
                    sh.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">{}</div><div class=\"line\"></div>Santa stage {lv}/14.",
                        SANTA_LEVELS[lv]
                    )));
                    screen.add_hit(sh);
                    sx += trophy_step;
                }
            }
            UniStatRow::DragonStrip { offset, level } => {
                let mut dx = x + 2;
                let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                let main_levels = [0usize, 4, 8, DRAGON_LEVELS.len() - 3, DRAGON_LEVELS.len() - 2, DRAGON_LEVELS.len() - 1];
                let unlocked: Vec<usize> = main_levels.into_iter().filter(|&lv| lv <= *level).collect();
                for &lv in unlocked.iter().skip(*offset).take(per_strip) {
                    if dx + trophy_step > x + avail_w {
                        break;
                    }
                    let dl = &DRAGON_LEVELS[lv];
                    if let Some(sp) = sprites.get_dragon_frame(dl.pic as usize, iw, 1.0) {
                        screen.blit_sprite(&sp, dx as f64, ry as f64, &BlitOpts { fallback_bg: Some(bg), ..Default::default() });
                    }
                    let mut dh = HitRegion::new(format!("dragonStage-{lv}"), dx, ry, trophy_step.max(2), 1, 18);
                    dh.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">{}</div><div class=\"line\"></div>Dragon training stage {lv}.",
                        dl.name
                    )));
                    screen.add_hit(dh);
                    dx += trophy_step;
                }
            }
            UniStatRow::CrateRow { is_upg, mode, ids, sub_row } => {
                // Only draw a crate row when its full `crate_h` fits cleanly inside the viewport!
                if *sub_row != 0 || ry + crate_h > y + h {
                    continue;
                }
                for (c, &id) in ids.iter().enumerate() {
                    let cx = x + 2 + c as i32 * crate_w;
                    if cx + crate_w > x + avail_w {
                        break;
                    }
                    let hover = mouse.y >= ry && mouse.y < ry + crate_h && mouse.x >= cx && mouse.x < cx + crate_w;
                    let owned = if *is_upg { g.upgrades[id].bought } else { g.achievements[id].won };
                    let is_shadow = !*is_upg && ACHIEVEMENTS[id].pool == AchievPool::Shadow;
                    let revealed = owned || *is_upg || ACHIEVEMENTS[id].name == "Here you go";

                    if g.prefs.crates {
                        crate_box_real(screen, sprites, cx, ry, crate_w, crate_h, owned, hover, is_shadow);
                    } else if pixel_mode {
                        if hover {
                            screen.paint_rgba_surface(cx, ry, crate_w, crate_h, "crateHov", &BlitOpts::default(), |_, _, _, _| [255, 224, 150, 38]);
                        }
                    } else {
                        let tile_bg = if hover { 0x382b18 } else if owned { if is_shadow { 0x2b1336 } else { 0x241c13 } } else { 0x181411 };
                        screen.fill_rect(cx, ry, crate_w, crate_h, ' ', 0x9c7b41, Some(tile_bg), 0);
                    }

                    let icon = if !revealed {
                        [0, 7]
                    } else if *is_upg {
                        UPGRADES[id].icon
                    } else {
                        ACHIEVEMENTS[id].icon
                    };
                    let no_frame_alpha = if !g.prefs.crates && pixel_mode && !owned && !hover {
                        0.35
                    } else {
                        1.0
                    };
                    if let Some(sp) = sprites.get_icon(icon, icon_w, icon_h) {
                        screen.blit_sprite(
                            &sp,
                            cx as f64 + (crate_w as f64 - icon_w) / 2.0,
                            ry as f64 + (crate_h as f64 - icon_h) / 2.0,
                            &BlitOpts {
                                brightness: if owned {
                                    if hover { 1.18 } else { 1.05 }
                                } else if revealed {
                                    0.55
                                } else {
                                    0.75
                                },
                                alpha_scale: no_frame_alpha,
                                ..Default::default()
                            },
                        );
                    }
                    let mut chit = HitRegion::new(format!("crate-{mode}-{id}"), cx, ry, crate_w, crate_h, 16);
                    chit.on_click = Some(if *is_upg {
                        HitAction::ClickUpgradeCrate(id)
                    } else {
                        HitAction::ClickAchievCrate(id)
                    });
                    chit.tooltip = Some(if *is_upg {
                        TooltipSource::Upgrade(id, "stats")
                    } else {
                        TooltipSource::Achiev(id)
                    });
                    screen.add_hit(chit);
                }
            }
        }
    }
    screen.pop_clip();

    if max_scroll > 0 {
        screen.draw_scrollbar(x + w - 1, y, h, cur_scroll, rows.len(), vis_h);
    }
}

fn render_stats_menu(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let menu = palette(screen);
    screen.fill_rect(x, y, w, h, ' ', menu.ink, Some(menu.base), 0);
    if !screen.minimal && screen.pixels.is_some() {
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, y, w, h, 0, 0, 0.0, Some("shadedBorders.png"));
    }
    banner(
        screen,
        state,
        x,
        y,
        w,
        "Statistics",
        "closeStatsMenu",
        Some(HitAction::ShowMenu(String::new())),
        18,
    );
    if !screen.minimal {
        render_stats_unified(screen, state, g, sprites, PanelRect { x, y: y + 2, w, h: (h - 2).max(1) });
        return;
    }
    let sub_tab = state.stats_tab.clone();
    let choices = [
        TabChoice { id: "overview", label: "General", short: "Stats", action: HitAction::StatsTab("overview".into()) },
        TabChoice { id: "upgrades", label: "Upgrades", short: "Upgrades", action: HitAction::StatsTab("upgrades".into()) },
        TabChoice { id: "achievs", label: "Achievements", short: "Awards", action: HitAction::StatsTab("achievs".into()) },
    ];
    tabs(screen, state, x, y + 2, w, &choices, &sub_tab, "statsTab-", false);

    let body = PanelRect { x, y: y + 3, w, h: (h - 3).max(1) };
    match sub_tab.as_str() {
        "upgrades" => render_stats_crate_grid(screen, state, g, sprites, body, true),
        "achievs" => render_stats_crate_grid(screen, state, g, sprites, body, false),
        _ => render_stats_overview(screen, state, g, sprites, body),
    }
}

#[derive(Clone)]
enum StatLine {
    Sec(&'static str),
    Row {
        k: String,
        v: String,
        v_fg: i32,
        extra: Option<&'static str>,
    },
    MilkStrip { offset: usize, max_rank: usize },
    SantaStrip { offset: usize, level: usize },
    DragonStrip { offset: usize, level: usize },
}

fn render_stats_overview(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let bg = palette(screen).base;
    let totals = get_stats_totals(g);
    let mut lines: Vec<StatLine> = Vec::new();
    let add_stat = |lines: &mut Vec<StatLine>, key: &str, value: String, extra: Option<&'static str>, v_fg: i32| {
        let k = key.trim_end_matches(':').to_string();
        let limit = (w - 5 - if extra.is_some() { 3 } else { 0 }).max(8) as usize;
        if display_width(&k) + display_width(&value) + 1 <= limit {
            lines.push(StatLine::Row { k, v: value, v_fg, extra });
        } else {
            lines.push(StatLine::Row { k, v: String::new(), v_fg: MENU.ink, extra: None });
            let pieces = wrap_text_lines(&value, limit, 12);
            let last_i = pieces.len().saturating_sub(1);
            for (i, part) in pieces.into_iter().enumerate() {
                lines.push(StatLine::Row {
                    k: String::new(),
                    v: part,
                    v_fg,
                    extra: if i == last_i { extra } else { None },
                });
            }
        }
    };

    let now = g.current_time_ms();
    let time_in_secs = ((now - g.start_date) / 1000.0).max(0.0);
    let full_secs = ((now - g.full_date) / 1000.0).max(0.0);
    let drop_mult = g.drop_rate_mult();
    let heavenly_mult = g.get_heavenly_multiplier();

    lines.push(StatLine::Sec("General"));
    add_stat(
        &mut lines,
        "Cookies in bank",
        fmt(g, g.cookies, 0),
        if !g.has_achiev("Tiny cookie") { Some("tinyCookie") } else { None },
        MENU.ink,
    );
    add_stat(&mut lines, "Baked (this ascension)", fmt(g, g.cookies_earned, 0), None, MENU.ink);
    add_stat(&mut lines, "Baked (all time)", fmt(g, g.cookies_earned + g.cookies_reset, 0), None, MENU.ink);
    if g.cookies_reset > 0.0 {
        add_stat(&mut lines, "Forfeited by ascending", fmt(g, g.cookies_reset, 0), None, MENU.ink);
    }
    if g.resets > 0 {
        let full_str = if g.full_date == 0.0 {
            "a long while ago".to_string()
        } else if full_secs < 1.0 {
            "just now".to_string()
        } else {
            format!("{} ago", fmt_time(g, full_secs * g.fps))
        };
        add_stat(
            &mut lines,
            "Legacy started:",
            format!("{full_str}, with {} ascension{}", fmt(g, g.resets as f64, 0), if g.resets == 1 { "" } else { "s" }),
            None,
            MENU.ink,
        );
    }
    let start_str = if time_in_secs < 1.0 {
        "just now".to_string()
    } else {
        format!("{} ago", fmt_time(g, time_in_secs * g.fps))
    };
    add_stat(&mut lines, "Run started:", start_str, None, MENU.ink);
    add_stat(&mut lines, "Buildings owned:", fmt(g, g.buildings_owned as f64, 0), None, MENU.ink);
    let cps_extra = if g.cps_sucked > 0.0 {
        let wpct = (g.cps_sucked * 100.0).round();
        format!(" (withered: {}%)", fmt(g, wpct, 0))
    } else {
        String::new()
    };
    add_stat(
        &mut lines,
        "Cookies per second",
        format!("{} (mult: {}%){cps_extra}", fmt(g, g.cookies_ps, 1), fmt(g, (g.global_cps_mult * 100.0).round(), 0)),
        None,
        if g.cps_sucked > 0.0 { THEME.red } else { THEME.text_bright },
    );
    add_stat(
        &mut lines,
        "Raw CpS:",
        format!("{} (highest: {})", fmt(g, g.cookies_ps_raw, 1), fmt(g, g.cookies_ps_raw_highest, 1)),
        None,
        MENU.ink,
    );
    add_stat(&mut lines, "Cookies per click", fmt(g, g.computed_mouse_cps, 1), None, MENU.ink);
    add_stat(&mut lines, "Cookie clicks:", fmt(g, g.cookie_clicks as f64, 0), None, MENU.ink);
    add_stat(&mut lines, "Hand-made cookies:", fmt(g, g.handmade_cookies, 0), None, MENU.ink);
    add_stat(
        &mut lines,
        "Golden cookie clicks",
        format!("{} (all time: {})", fmt(g, g.golden_clicks_local as f64, 0), fmt(g, g.golden_clicks as f64, 0)),
        None,
        MENU.ink,
    );
    if (drop_mult - 1.0).abs() > 1e-6 {
        add_stat(&mut lines, "Random drop mult:", format!("x{}", fmt(g, drop_mult, 2)), None, MENU.ink);
    }
    if g.cookies_sent > 0 || g.cookies_received > 0 {
        add_stat(
            &mut lines,
            "Gifts:",
            format!("Sent {} / Received {}", fmt(g, g.cookies_sent as f64, 0), fmt(g, g.cookies_received as f64, 0)),
            None,
            MENU.ink,
        );
    }
    add_stat(&mut lines, "Running version:", format!("v. {}", g.version), None, MENU.ink);

    let per_strip = ((w - 12) / 3).max(1) as usize;
    let wrath_label = match g.elder_wrath {
        1 => "awoken",
        2 => "displeased",
        3 => "angered",
        _ if g.pledges > 0 => "appeased",
        _ => "",
    };
    let has_special = g.resets > 0
        || !g.season.is_empty()
        || g.research_t > 0.0
        || !wrath_label.is_empty()
        || g.pledge_t > 0.0
        || g.wrinklers_popped > 0
        || g.reindeer_clicked > 0
        || (g.can_lumps() && g.lumps_total > -1.0)
        || g.has("A festive hat")
        || g.has("A crumbly egg")
        || g.is_minigame_ready(2)
        || g.is_minigame_ready(5)
        || g.is_minigame_ready(6)
        || g.is_minigame_ready(7);

    if has_special {
        lines.push(StatLine::Sec("Special"));
        if g.resets > 0 {
            if let Some((mname, _)) = ASCENSION_MODES.get(g.ascension_mode as usize) {
                add_stat(&mut lines, "Challenge mode:", (*mname).to_string(), None, MENU.ink);
            }
        }
        if !g.season.is_empty() {
            let s_name = SEASONS
                .iter()
                .find(|s| s.key == g.season)
                .map(|s| s.name)
                .unwrap_or(g.season.as_str());
            let s_rem = if g.season_t > 0.0 {
                format!(" ({} remaining)", fmt_time(g, g.season_t))
            } else {
                String::new()
            };
            add_stat(&mut lines, "Seasonal event:", format!("{s_name}{s_rem}"), None, MENU.ink);
            if g.season == "fools" {
                add_stat(&mut lines, "Money made from cookies:", format!("{} cookie dollars", fmt(g, g.cookies_earned * 0.08, 2)), None, MENU.ink);
                if g.buildings[10].highest > 0 {
                    let tv = ((time_in_secs / 3600.0) * (g.buildings[10].highest as f64 * 0.13) + 1.0).floor();
                    add_stat(&mut lines, "TV show seasons produced:", fmt(g, tv, 0), None, MENU.ink);
                }
            }
        }
        if g.research_t > 0.0 {
            add_stat(&mut lines, "Research:", format!("{} remaining", fmt_time(g, g.research_t)), None, THEME.cyan);
        }
        if !wrath_label.is_empty() {
            add_stat(
                &mut lines,
                "Grandmatriarchs status:",
                wrath_label.to_string(),
                None,
                if g.elder_wrath >= 2 { THEME.red } else { THEME.amber },
            );
        }
        if g.pledge_t > 0.0 {
            add_stat(&mut lines, "Pledge:", format!("{} remaining", fmt_time(g, g.pledge_t)), None, THEME.cyan);
        }
        if g.wrinklers_popped > 0 {
            add_stat(&mut lines, "Wrinklers popped:", fmt(g, g.wrinklers_popped as f64, 0), None, MENU.ink);
        }
        if g.reindeer_clicked > 0 {
            add_stat(&mut lines, "Reindeer found:", fmt(g, g.reindeer_clicked as f64, 0), None, MENU.ink);
        }
        if g.can_lumps() && g.lumps_total > -1.0 {
            add_stat(
                &mut lines,
                "Sugar lumps harvested:",
                format!("{} (in bank: {})", fmt(g, g.lumps_total, 0), fmt(g, g.lumps, 0)),
                None,
                THEME.lump,
            );
        }
        if g.has("A festive hat") {
            let slv = g.santa_level.min(14);
            add_stat(&mut lines, "Santa stages unlocked:", format!("Lv.{slv} / 14 ({})", SANTA_LEVELS[slv]), None, MENU.ink);
            let mut off = 0;
            while off <= slv {
                lines.push(StatLine::SantaStrip { offset: off, level: slv });
                off += per_strip;
            }
        }
        if g.has("A crumbly egg") {
            let a1 = DRAGON_AURAS.get(g.dragon_aura).map(|a| a.name).unwrap_or("None");
            let a2 = if g.dragon_level >= 27 {
                DRAGON_AURAS.get(g.dragon_aura2).map(|a| format!(", {}", a.name)).unwrap_or_default()
            } else {
                String::new()
            };
            add_stat(&mut lines, "Dragon training:", format!("Lv.{} ({a1}{a2})", g.dragon_level), None, MENU.ink);
            let main_levels = [0usize, 4, 8, DRAGON_LEVELS.len() - 3, DRAGON_LEVELS.len() - 2, DRAGON_LEVELS.len() - 1];
            let shown_n = main_levels.iter().filter(|&&lv| g.dragon_level >= lv).count();
            let mut off = 0;
            while off < shown_n {
                lines.push(StatLine::DragonStrip { offset: off, level: g.dragon_level });
                off += per_strip;
            }
        }
        if g.is_minigame_ready(2) {
            add_stat(&mut lines, "Garden seeds:", format!("{} / {}", g.garden.plants_unlocked_n, GARDEN_PLANTS.len()), None, MENU.ink);
        }
        if g.is_minigame_ready(5) {
            add_stat(&mut lines, "Stock Market profits:", format!("${} (brokers: {})", fmt(g, g.market.profit, 2), g.market.brokers), None, MENU.ink);
        }
        if g.is_minigame_ready(7) {
            add_stat(&mut lines, "Spells cast", format!("{} (all time: {})", fmt(g, g.grimoire.spells_cast as f64, 0), fmt(g, g.grimoire.spells_cast_total as f64, 0)), None, MENU.ink);
        }
        if g.is_minigame_ready(6) {
            const SLOT_NAMES: [&str; 3] = ["Diamond", "Ruby", "Jade"];
            let slotted: Vec<String> = g
                .pantheon
                .slot
                .iter()
                .enumerate()
                .filter_map(|(i, &gid)| {
                    if gid >= 0 && (gid as usize) < PANTHEON_GODS.len() {
                        let gname = PANTHEON_GODS[gid as usize].name.split(',').next().unwrap_or("");
                        Some(format!("{}:{gname}", SLOT_NAMES[i]))
                    } else {
                        None
                    }
                })
                .collect();
            add_stat(&mut lines, "Pantheon:", if slotted.is_empty() { "Empty".into() } else { slotted.join(", ") }, None, MENU.ink);
        }
    }

    if g.prestige > 0.0 || totals.prestige_owned > 0 {
        lines.push(StatLine::Sec("Prestige"));
        add_stat(
            &mut lines,
            "Prestige level:",
            format!(
                "{} ({}% potential, +{}% CpS)",
                fmt(g, g.prestige, 0),
                fmt(g, heavenly_mult * 100.0, 1),
                fmt(g, g.prestige * g.heavenly_power * heavenly_mult, 1)
            ),
            None,
            THEME.heavenly,
        );
        add_stat(
            &mut lines,
            "Heavenly chips:",
            format!("{} (spent: {})", fmt(g, g.heavenly_chips, 0), fmt(g, g.heavenly_chips_spent, 0)),
            None,
            MENU.ink,
        );
        if totals.prestige_total > 0 {
            add_stat(
                &mut lines,
                "Prestige upgrades",
                format!(
                    "{} / {} ({}%)",
                    totals.prestige_owned,
                    totals.prestige_total,
                    (totals.prestige_owned * 100) / totals.prestige_total.max(1)
                ),
                None,
                MENU.ink,
            );
        }
    }

    lines.push(StatLine::Sec("Upgrades & Achievements"));
    let milk_vis = get_milk_visual(g);
    add_stat(
        &mut lines,
        "Upgrades unlocked:",
        format!(
            "{} / {} ({}%)",
            g.upgrades_owned,
            totals.normal_upgrades,
            (g.upgrades_owned as usize * 100) / totals.normal_upgrades.max(1)
        ),
        Some("jumpUpgrades"),
        MENU.ink,
    );
    let shadow_suffix = if totals.shadow_owned > 0 {
        format!(" (+{})", totals.shadow_owned)
    } else {
        String::new()
    };
    add_stat(
        &mut lines,
        "Achievements unlocked:",
        format!(
            "{} / {} ({}%){shadow_suffix}",
            g.achievements_owned,
            totals.normal_achievs,
            (g.achievements_owned as usize * 100) / totals.normal_achievs.max(1)
        ),
        Some("jumpAchievs"),
        MENU.ink,
    );
    if totals.shadow_owned > 0 {
        add_stat(&mut lines, "Shadow achievements:", totals.shadow_owned.to_string(), None, THEME.purple);
    }
    if g.kitten_mult > 1.0 {
        add_stat(&mut lines, "Kitten multiplier:", format!("{}%", fmt(g, (g.kitten_mult * 100.0).round(), 0)), None, THEME.gold);
    }
    add_stat(&mut lines, "Milk:", format!("{}% ({})", (g.milk_progress * 100.0).round() as i32, milk_vis.name), None, MENU.ink);
    let max_rank = (g.milk_progress.floor().max(0.0) as usize).min(MILKS.len() - 1);
    let milk_count = max_rank + 1;
    let mut off = 0;
    while off < milk_count {
        lines.push(StatLine::MilkStrip { offset: off, max_rank });
        off += per_strip;
    }

    let vis_h = h.max(1) as usize;
    let max_scroll = lines.len().saturating_sub(vis_h);
    let cur_scroll = state.scroll_get("stats").min(max_scroll);
    state.scroll_set("stats", cur_scroll);

    let mut scroll_hit = HitRegion::new("statsOverviewScroll", x, y, w, h, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "stats".to_string(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    let needs_bar = lines.len() > vis_h;
    let avail_w = if needs_bar { w - 1 } else { w };
    let mouse = state.mouse;

    for i in 0..vis_h {
        let idx = cur_scroll + i;
        if idx >= lines.len() {
            break;
        }
        let ry = y + i as i32;
        match &lines[idx] {
            StatLine::Sec(title) => subsection_title(screen, x, ry, avail_w, title),
            StatLine::MilkStrip { offset, max_rank } => {
                let sbg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(bg) };
                screen.draw_text(x + 2, ry, "Flavors:", THEME.text_dim, sbg, 0, 9);
                let mut mx = x + 11;
                for rank in *offset..=(*max_rank).min(*offset + per_strip - 1) {
                    if mx + 3 > x + avail_w {
                        break;
                    }
                    let m = &MILKS[rank];
                    let swatch = milk_color(m.pic);
                    if !screen.minimal && screen.pixels.is_some() {
                        let key = format!("milkSw/{swatch}");
                        screen.paint_rgba_surface(mx, ry, 2, 1, &key, &BlitOpts::default(), |i, j, ww, hh| {
                            if i == 0 || j == 0 || i + 1 == ww || j + 1 == hh {
                                [20, 20, 20, 220]
                            } else {
                                [((swatch >> 16) & 0xff) as u8, ((swatch >> 8) & 0xff) as u8, (swatch & 0xff) as u8, 255]
                            }
                        });
                    } else {
                        screen.fill_rect(mx, ry, 2, 1, '█', swatch, Some(bg), 0);
                    }
                    let mut mhit = HitRegion::new(format!("milkSwatch-{rank}"), mx, ry, 2, 1, 18);
                    let rank_roman = romanize(rank + 1);
                    let req_desc = if rank == 0 {
                        "starter milk".to_string()
                    } else {
                        format!("for {} achievements", fmt(g, (rank * 25) as f64, 0))
                    };
                    mhit.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">Rank {rank_roman} - {}</div><div class=\"line\"></div><small>({req_desc})</small>",
                        m.name
                    )));
                    screen.add_hit(mhit);
                    mx += 3;
                }
            }
            StatLine::SantaStrip { offset, level } => {
                let sbg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(bg) };
                screen.draw_text(x + 2, ry, "Stages: ", THEME.text_dim, sbg, 0, 9);
                let mut sx = x + 11;
                for lv in *offset..=(*level).min(*offset + per_strip - 1) {
                    if sx + 3 > x + avail_w {
                        break;
                    }
                    let t_iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                    if let Some(sp) = (!screen.minimal).then(|| sprites.get_santa_frame(lv, t_iw, 1.0)).flatten() {
                        screen.blit_sprite(&sp, sx as f64, ry as f64, &BlitOpts { fallback_bg: Some(bg), ..Default::default() });
                    } else {
                        screen.draw_text(sx, ry, &lv.to_string(), THEME.red, Some(bg), 0, 2);
                    }
                    let mut sh = HitRegion::new(format!("santaStage-{lv}"), sx, ry, 2, 1, 18);
                    sh.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">{}</div><div class=\"line\"></div>Santa stage {lv}/14.",
                        SANTA_LEVELS[lv]
                    )));
                    screen.add_hit(sh);
                    sx += 3;
                }
            }
            StatLine::DragonStrip { offset, level } => {
                let sbg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(bg) };
                screen.draw_text(x + 2, ry, "Stages: ", THEME.text_dim, sbg, 0, 9);
                let mut dx = x + 11;
                let main_levels = [0usize, 4, 8, DRAGON_LEVELS.len() - 3, DRAGON_LEVELS.len() - 2, DRAGON_LEVELS.len() - 1];
                let unlocked: Vec<usize> = main_levels.into_iter().filter(|&lv| lv <= *level).collect();
                for &lv in unlocked.iter().skip(*offset).take(per_strip) {
                    if dx + 3 > x + avail_w {
                        break;
                    }
                    let dl = &DRAGON_LEVELS[lv];
                    let t_iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                    if let Some(sp) = (!screen.minimal).then(|| sprites.get_dragon_frame(dl.pic as usize, t_iw, 1.0)).flatten() {
                        screen.blit_sprite(&sp, dx as f64, ry as f64, &BlitOpts { fallback_bg: Some(bg), ..Default::default() });
                    } else {
                        screen.draw_text(dx, ry, &lv.to_string(), THEME.amber, Some(bg), 0, 2);
                    }
                    let mut dh = HitRegion::new(format!("dragonStage-{lv}"), dx, ry, 2, 1, 18);
                    dh.tooltip = Some(TooltipSource::Static(format!(
                        "<div class=\"name\">{}</div><div class=\"line\"></div>Dragon training stage {lv}.",
                        dl.name
                    )));
                    screen.add_hit(dh);
                    dx += 3;
                }
            }
            StatLine::Row { k, v, v_fg, extra } => {
                let row_bg = if i % 2 != 0 { palette(screen).row } else { bg };
                let last = x + avail_w - 2;
                let value_w = avail_w - 4 - if extra.is_some() { 3 } else { 0 };
                if screen.minimal || screen.pixels.is_none() {
                    let menu = palette(screen);
                    screen.fill_rect(x, ry, avail_w, 1, ' ', menu.ink, Some(row_bg), 0);
                    if !k.is_empty() {
                        screen.draw_text(x + 2, ry, k, menu.muted, Some(row_bg), 0, (avail_w - 4).max(1) as usize);
                    }
                    if !v.is_empty() {
                        let ink = if screen.minimal && *v_fg == MENU.ink { SKY } else { *v_fg };
                        screen.draw_right(x + 2, ry, value_w.max(1), v, ink, Some(row_bg), ATTR_BOLD);
                    }
                } else {
                    if i % 2 != 0 {
                        screen.paint_rgba_surface(x + 1, ry, (avail_w - 2).max(1), 1, "zebraRow", &BlitOpts::default(), |_, _, _, _| {
                            [255, 255, 255, 11]
                        });
                    }
                    if !k.is_empty() {
                        label_left(screen, (x + 2) as f64, ry as f64, (avail_w - 4).max(1) as f64, k, 0x9c9c9c, 0.84, 1.0, false, true);
                    }
                    if !v.is_empty() {
                        crate::ui::menu_style::label_right(
                            screen,
                            (x + 2) as f64,
                            ry as f64,
                            value_w.max(1) as f64,
                            v,
                            if *v_fg == MENU.ink { 0xffffff } else { *v_fg },
                            0.86,
                            1.0,
                            false,
                            true,
                        );
                    }
                }
                if *extra == Some("tinyCookie") {
                    let tcx = last - 2;
                    let tc_hover = mouse.y == ry && mouse.x >= tcx && mouse.x < tcx + 2;
                    let tc_iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.2);
                    if let Some(tc_sp) = (!screen.minimal).then(|| sprites.get_full_sprite("perfectCookie.png", tc_iw, 1.0)).flatten() {
                        screen.blit_sprite(
                            &tc_sp,
                            tcx as f64 + (2.0 - tc_iw) * 0.5,
                            ry as f64,
                            &BlitOpts {
                                fallback_bg: Some(if tc_hover { THEME.bg_hover } else { row_bg }),
                                brightness: if tc_hover { 1.3 } else { 1.0 },
                                ..Default::default()
                            },
                        );
                    } else {
                        screen.draw_text(tcx, ry, "o", THEME.gold, Some(if tc_hover { THEME.bg_hover } else { bg }), ATTR_BOLD, 2);
                    }
                    let mut tch = HitRegion::new("tinyCookieEasterEgg", tcx, ry, 2, 1, 18);
                    tch.on_click = Some(HitAction::ClickTinyCookie);
                    tch.tooltip = Some(TooltipSource::Static(
                        "<div class=\"name\">Tiny Cookie</div><div class=\"line\"></div>Wait... is that a tiny clickable cookie?".to_string(),
                    ));
                    screen.add_hit(tch);
                } else if *extra == Some("jumpAchievs") || *extra == Some("jumpUpgrades") {
                    let target = if *extra == Some("jumpAchievs") { "achievs" } else { "upgrades" };
                    let jbg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(row_bg) };
                    screen.draw_text(last - 2, ry, " >", MENU.gold, jbg, ATTR_BOLD, 2);
                    let mut jh = HitRegion::new(format!("statsJump-{target}"), x + 1, ry, avail_w - 2, 1, 18);
                    jh.on_click = Some(HitAction::StatsTab(target.to_string()));
                    screen.add_hit(jh);
                }
            }
        }
    }

    if needs_bar {
        screen.draw_scrollbar(x + w - 1, y, h, cur_scroll, lines.len(), vis_h);
    }
}

fn render_stats_crate_grid(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
    is_upg: bool,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let bg = if screen.minimal { THEME.bg_panel } else { 0x120e0b };
    let mode = if is_upg { "upgrades" } else { "achievs" };

    let mut cur_y = y;
    if screen.minimal || screen.pixels.is_none() {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.text_muted, Some(0x161616), 0);
    }

    let filters: Vec<TabChoice<'static>> = if is_upg {
        let mut f = vec![
            TabChoice { id: "owned", label: "Owned", short: "Owned", action: HitAction::StatsFilter(true, "owned".into()) },
            TabChoice { id: "cookie", label: "Cookies", short: "Food", action: HitAction::StatsFilter(true, "cookie".into()) },
            TabChoice { id: "prestige", label: "Heavenly", short: "Stars", action: HitAction::StatsFilter(true, "prestige".into()) },
        ];
        if g.has("Neuromancy") || g.sesame {
            f.push(TabChoice { id: "all", label: "All", short: "All", action: HitAction::StatsFilter(true, "all".into()) });
        }
        f
    } else {
        vec![
            TabChoice { id: "all", label: "Normal", short: "All", action: HitAction::StatsFilter(false, "all".into()) },
            TabChoice { id: "won", label: "Unlocked", short: "Won", action: HitAction::StatsFilter(false, "won".into()) },
            TabChoice { id: "locked", label: "Locked", short: "Locked", action: HitAction::StatsFilter(false, "locked".into()) },
            TabChoice { id: "shadow", label: "Shadow", short: "Shadow", action: HitAction::StatsFilter(false, "shadow".into()) },
        ]
    };

    let mut cur_filter = if is_upg {
        state.stats_upg_filter.clone()
    } else {
        state.stats_ach_filter.clone()
    };
    if !filters.iter().any(|f| f.id == cur_filter) {
        cur_filter = filters[0].id.to_string();
    }
    tabs(
        screen,
        state,
        x,
        cur_y,
        w,
        &filters,
        &cur_filter,
        &format!("statsFilter-{mode}-"),
        true,
    );
    cur_y += 1;

    let items: Vec<usize> = if is_upg {
        let mut all: Vec<usize> = (0..UPGRADES.len()).collect();
        all.sort_by(|&a, &b| UPGRADES[a].order.partial_cmp(&UPGRADES[b].order).unwrap_or(std::cmp::Ordering::Equal));
        all.into_iter()
            .filter(|&id| {
                let u = &UPGRADES[id];
                let bought = g.upgrades[id].bought;
                match cur_filter.as_str() {
                    "owned" => bought && u.pool != Pool::Prestige && u.pool != Pool::Debug && u.pool != Pool::Toggle,
                    "cookie" => bought && u.pool == Pool::Cookie,
                    "prestige" => bought && u.pool == Pool::Prestige,
                    _ => true,
                }
            })
            .collect()
    } else {
        let mut items: Vec<_> = (0..ACHIEVEMENTS.len())
            .filter(|&id| {
                let a = &ACHIEVEMENTS[id];
                let won = g.achievements[id].won;
                match cur_filter.as_str() {
                    "shadow" => a.pool == AchievPool::Shadow && (won || g.sesame),
                    "won" => won && a.pool != AchievPool::Shadow && a.pool != AchievPool::Dungeon,
                    "locked" => !won && a.pool != AchievPool::Shadow && a.pool != AchievPool::Dungeon,
                    _ => a.pool != AchievPool::Shadow && a.pool != AchievPool::Dungeon,
                }
            })
            .collect();
        // A text list can otherwise open on several screens of identical locked rows.
        let earned_first = screen.minimal && cur_filter == "all";
        items.sort_unstable_by(|&a, &b| {
            let locked = |id: usize| earned_first && !g.achievements[id].won;
            locked(a).cmp(&locked(b))
                .then_with(|| ACHIEVEMENTS[a].order.partial_cmp(&ACHIEVEMENTS[b].order).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.cmp(&b))
        });
        items
    };

    let totals = get_stats_totals(g);
    let (count, total) = if is_upg {
        (g.upgrades_owned as usize, totals.normal_upgrades)
    } else {
        (g.achievements_owned as usize, totals.normal_achievs)
    };
    let header_title = if is_upg {
        format!("Upgrades {count} / {total}")
    } else if totals.shadow_owned > 0 {
        format!("Awards {count} / {total} (+{})", totals.shadow_owned)
    } else {
        format!("Awards {count} / {total}")
    };
    section(
        screen,
        x,
        cur_y,
        w,
        &header_title,
        None,
    );
    cur_y += 1;

    let inspect_h = if h >= 12 { 4 } else { 0 };
    let (crate_w, crate_h) = if screen.minimal {
        let cols = ((w - 2) / 34).max(1);
        (((w - 2) / cols).max(1), 1)
    } else {
        crate_size(screen)
    };
    let (icon_w, icon_h) = crate_icon_size(screen, crate_w, crate_h);
    let list_h = (y + h - cur_y - inspect_h).max(1);
    let cols = ((w - 2) / crate_w).max(1) as usize;
    let vis_rows = (list_h / crate_h).max(1) as usize;
    let total_rows = items.len().div_ceil(cols);
    let max_scroll = total_rows.saturating_sub(vis_rows);
    let cur_scroll = state.scroll_get("stats").min(max_scroll);
    state.scroll_set("stats", cur_scroll);

    let mut scroll_hit = HitRegion::new(format!("statsGridScroll-{mode}"), x, cur_y, w, list_h, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "stats".to_string(),
        step: 1,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    let mouse = state.mouse;
    let pixel_mode = screen.pixels.is_some();
    let mut hovered_id: Option<usize> = None;

    if items.is_empty() {
        if !screen.minimal && pixel_mode {
            caption(screen, x as f64, (cur_y + list_h / 2) as f64, w as f64, "Nothing here yet.", MENU.muted, 0.92, 0.85, false);
        } else {
            screen.draw_centered(x, cur_y + list_h / 2, w, "Nothing here yet.", THEME.text_dim, Some(bg), 0);
        }
    }

    for r in 0..vis_rows {
        let row_idx = cur_scroll + r;
        if row_idx >= total_rows {
            break;
        }
        let ry = cur_y + r as i32 * crate_h;
        for c in 0..cols {
            let idx = row_idx * cols + c;
            if idx >= items.len() {
                break;
            }
            let id = items[idx];
            let cx = x + (w - cols as i32 * crate_w) / 2 + c as i32 * crate_w;
            let hover = mouse.y >= ry && mouse.y < ry + crate_h && mouse.x >= cx && mouse.x < cx + crate_w;
            if hover {
                hovered_id = Some(id);
            }
            let owned = if is_upg { g.upgrades[id].bought } else { g.achievements[id].won };
            let is_shadow = !is_upg && ACHIEVEMENTS[id].pool == AchievPool::Shadow;
            let item_key = format!("{mode}:{id}");
            let is_selected = state.stats_selected_key.as_deref() == Some(item_key.as_str());

            let tile_bg = if hover || is_selected {
                0x382b18
            } else if owned {
                if is_shadow { 0x2b1336 } else { 0x241c13 }
            } else {
                0x181411
            };
            let border_col = if hover || is_selected {
                THEME.gold
            } else if owned {
                if is_shadow { THEME.purple } else { 0x9c7b41 }
            } else {
                0x2e2721
            };

            let revealed = owned || is_upg || ACHIEVEMENTS[id].name == "Here you go";
            if screen.minimal {
                let bg = if hover || is_selected { THEME.bg_hover } else if r % 2 == 0 { THEME.bg_panel_alt } else { THEME.bg_panel };
                let mark = if owned { '◆' } else { '◇' };
                let fg = if !owned { THEME.text_muted } else if is_shadow { THEME.purple } else { MINT };
                screen.fill_rect(cx, ry, crate_w, 1, ' ', fg, Some(bg), 0);
                screen.set_cell(cx, ry, mark, fg, None, ATTR_BOLD);
                let room = (crate_w - 3).max(0);
                if revealed {
                    let name = if is_upg { UPGRADES[id].name } else { ACHIEVEMENTS[id].name };
                    screen.draw_text(cx + 2, ry, name, THEME.text, None, 0, room as usize);
                } else {
                    pair(screen, cx + 2, ry, room, "Locked", &format!("#{id:03}"), THEME.text_muted);
                }
            } else if g.prefs.crates {
                // REAL `upgradeFrame.png` 60x60 golden / purple-shadow crate (`style.css:2217-2258`)
                crate_box_real(screen, sprites, cx, ry, crate_w, crate_h, owned, hover || is_selected, is_shadow);
            } else if pixel_mode {
                // REAL `.noCrates` (`style.css:2261`): icons sit cleanly over `darkNoise.jpg` with subtle hover highlight
                if hover || is_selected {
                    screen.paint_rgba_surface(cx, ry, crate_w, crate_h, "crateHov", &BlitOpts::default(), |_, _, _, _| [255, 224, 150, 38]);
                }
            } else {
                screen.fill_rect(cx, ry, crate_w, crate_h, ' ', border_col, Some(tile_bg), 0);
            }

            if !screen.minimal {
                // Locked achievements use real `[0, 7]` mystery icon (`main.js:3764`)
                let icon = if !revealed {
                    [0, 7]
                } else if is_upg {
                    UPGRADES[id].icon
                } else {
                    ACHIEVEMENTS[id].icon
                };
                let no_frame_alpha = if !g.prefs.crates && pixel_mode && !owned && !hover && !is_selected {
                    0.35
                } else {
                    1.0
                };
                if let Some(sp) = sprites.get_icon(icon, icon_w, icon_h) {
                    screen.blit_sprite(
                        &sp,
                        cx as f64 + (crate_w as f64 - icon_w) / 2.0,
                        ry as f64 + (crate_h as f64 - icon_h) / 2.0,
                        &BlitOpts {
                            brightness: if owned {
                                if hover { 1.18 } else { 1.05 }
                            } else if revealed {
                                0.55
                            } else {
                                0.75
                            },
                            alpha_scale: no_frame_alpha,
                            ..Default::default()
                        },
                    );
                } else {
                    screen.draw_centered(cx, ry + crate_h / 2, crate_w, if owned { "*" } else { "?" }, if owned { THEME.gold } else { THEME.text_dim }, Some(tile_bg), 0);
                }
                if is_upg
                    && matches!(
                        UPGRADES[id].name,
                        "Milk selector" | "Background selector" | "Golden cookie sound selector" | "Jukebox"
                    )
                {
                    let sw = (crate_w as f64 * 0.24).max(0.8);
                    let sh = (crate_h as f64 * 0.24).max(0.4);
                    if let Some(sel) = sprites.get_full_sprite("upgradeSelector.png", sw, sh) {
                        screen.blit_sprite(&sel, cx as f64, ry as f64 + crate_h as f64 - sh, &BlitOpts::default());
                    }
                }
            }

            let mut chit = HitRegion::new(format!("crate-{mode}-{id}"), cx, ry, crate_w, crate_h, 16);
            chit.on_click = Some(if is_upg {
                HitAction::ClickUpgradeCrate(id)
            } else {
                HitAction::ClickAchievCrate(id)
            });
            chit.tooltip = Some(if is_upg {
                TooltipSource::Upgrade(id, "stats")
            } else {
                TooltipSource::Achiev(id)
            });
            screen.add_hit(chit);
        }
    }

    if total_rows > vis_rows {
        screen.draw_scrollbar(x + w - 1, cur_y, list_h, cur_scroll, total_rows, vis_rows);
    }

    if inspect_h > 0 {
        let iy = y + h - inspect_h;
        if screen.minimal || !pixel_mode {
            let (insp_bg, border) = if screen.minimal { (THEME.bg_deep, THEME.border) } else { (0x121212, 0x875526) };
            screen.draw_box(x, iy, w, inspect_h, border, insp_bg, false, None, THEME.gold);
        } else {
            screen.draw_framed_box(sprites, x, iy, w, inspect_h);
        }
        let target = hovered_id.or_else(|| {
            if state
                .stats_selected_key
                .as_deref()
                .map(|k| k.starts_with(&format!("{mode}:")))
                .unwrap_or(false)
            {
                state.stats_selected_id.filter(|id| items.contains(id))
            } else {
                None
            }
        });
        if let Some(tid) = target {
            let owned = if is_upg { g.upgrades[tid].bought } else { g.achievements[tid].won };
            let hidden = !is_upg && !owned && ACHIEVEMENTS[tid].name != "Here you go";
            let icon = if is_upg { UPGRADES[tid].icon } else { ACHIEVEMENTS[tid].icon };
            let mut has_icon = false;
            if !screen.minimal && !hidden {
                if let Some(sp) = sprites.get_icon(icon, 4.0, 2.0) {
                    screen.blit_sprite(&sp, (x + 2) as f64, (iy + 1) as f64, &BlitOpts::default());
                    has_icon = true;
                }
            }
            let tx = if has_icon { x + 7 } else { x + 2 };
            let tw = (w - (tx - x) - 2).max(8) as usize;
            let (name, base_desc) = if is_upg {
                (UPGRADES[tid].name, UPGRADES[tid].base_desc)
            } else {
                (ACHIEVEMENTS[tid].name, ACHIEVEMENTS[tid].base_desc)
            };
            let title = if hidden {
                "??? [Locked Achievement]".to_string()
            } else {
                format!("{name}  [{}]", if owned { "Unlocked" } else { "Locked" })
            };
            let desc: String = if hidden {
                "Unlock this achievement to reveal its description.".to_string()
            } else {
                strip_html(base_desc).split_whitespace().collect::<Vec<_>>().join(" ")
            };
            screen.draw_text(tx, iy + 1, &title, if hidden { MENU.muted } else { MENU.gold }, None, ATTR_BOLD, tw);
            let max_desc_lines = (inspect_h - 3).clamp(1, 3) as usize;
            for (li, dline) in wrap_text_lines(&desc, tw, max_desc_lines).into_iter().enumerate() {
                screen.draw_text(tx, iy + 2 + li as i32, &dline, if hidden { MENU.muted } else { MENU.ink }, None, 0, tw);
            }
        } else {
            caption(
                screen,
                (x + 2) as f64,
                iy as f64 + if pixel_mode { 1.5 } else { 1.0 },
                (w - 4) as f64,
                "Hover for details",
                MENU.muted,
                1.0,
                1.0,
                false,
            );
        }
    }
}

/* ============================================================================
   INFO / VERSION HISTORY MENU
   ============================================================================ */

fn parse_info_cache(avail_w: usize) -> InfoCache {
    let mut lines = Vec::new();
    let mut headings = Vec::new();
    // Strip <div class="section">...</div>
    let mut cleaned = String::with_capacity(UPDATE_LOG.len());
    let mut rest = UPDATE_LOG;
    while let Some(pos) = rest.find("<div class=\"section\">") {
        cleaned.push_str(&rest[..pos]);
        if let Some(end) = rest[pos..].find("</div>") {
            rest = &rest[pos + end + 6..];
        } else {
            rest = "";
            break;
        }
    }
    cleaned.push_str(rest);

    let mut cur = cleaned.as_str();
    loop {
        if let Some(pos) = cur.find("<div class=\"title\">") {
            let before = &cur[..pos];
            if !before.trim().is_empty() {
                for rl in parse_rich_html(before, avail_w) {
                    lines.push(InfoRow::Rich(rl));
                }
            }
            let after_open = &cur[pos + 19..];
            if let Some(end) = after_open.find("</div>") {
                let title_raw = &after_open[..end];
                headings.push(lines.len());
                let title = strip_html(title_raw);
                for text in wrap_text_lines(&title, avail_w, 5) {
                    lines.push(InfoRow::Heading(text));
                }
                cur = &after_open[end + 6..];
            } else {
                break;
            }
        } else {
            if !cur.trim().is_empty() {
                for rl in parse_rich_html(cur, avail_w) {
                    lines.push(InfoRow::Rich(rl));
                }
            }
            break;
        }
    }
    InfoCache {
        width: avail_w,
        lines,
        headings,
    }
}

fn is_update_date_heading(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2] == b'/'
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
        && b[5] == b'/'
        && b[6].is_ascii_digit()
        && b[7].is_ascii_digit()
        && b[8].is_ascii_digit()
        && b[9].is_ascii_digit()
}

fn render_info_menu(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let bg = palette(screen).base;
    screen.fill_rect(x, y, w, h, ' ', MENU.ink, Some(bg), 0);
    if !screen.minimal && screen.pixels.is_some() {
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, y, w, h, 0, 0, 0.0, Some("shadedBorders.png"));
    }
    let info_title = if screen.minimal {
        format!("Info · v{}", g.version)
    } else {
        "Info".to_string()
    };
    banner(
        screen,
        state,
        x,
        y,
        w,
        &info_title,
        "closeInfoMenu",
        Some(HitAction::ShowMenu(String::new())),
        18,
    );
    let list_y = y + if screen.minimal { 3 } else { 2 };
    let list_h = (y + h - list_y).max(1) as usize;
    let avail_w = (w - 5).max(4).min(w.max(4)) as usize;

    if state.info_cache.as_ref().map(|c| c.width) != Some(avail_w) {
        state.info_cache = Some(parse_info_cache(avail_w));
    }
    let has_olden = g.has_achiev("Olden days");
    let (lines_len, history_idx) = {
        let cache = state.info_cache.as_ref().unwrap();
        (cache.lines.len(), cache.headings.get(1).copied().unwrap_or(0))
    };
    let total_lines = lines_len + if has_olden { 0 } else { 2 };
    let max_scroll = total_lines.saturating_sub(list_h);
    let start = state.scroll_get("info").min(max_scroll);
    state.scroll_set("info", start);

    let mut scroll_hit = HitRegion::new("infoScrollArea", x, list_y, w, list_h as i32, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "info".to_string(),
        step: 3,
        max: max_scroll,
    });
    screen.add_hit(scroll_hit);

    if screen.minimal {
        let active = if start == max_scroll && max_scroll > 0 {
            "end"
        } else if start >= history_idx && history_idx > 0 {
            "updates"
        } else {
            "about"
        };
        let choices = [
            TabChoice { id: "about", label: "About", short: "About", action: HitAction::InfoJump(0) },
            TabChoice { id: "updates", label: "Updates", short: "Updates", action: HitAction::InfoJump(history_idx) },
            TabChoice { id: "end", label: "Oldest", short: "Oldest", action: HitAction::InfoJump(max_scroll) },
        ];
        tabs(screen, state, x, y + 2, w, &choices, active, "infoSection-", false);
    }

    let cache = state.info_cache.as_ref().unwrap();
    for i in 0..list_h {
        let idx = start + i;
        if idx >= cache.lines.len() {
            break;
        }
        match &cache.lines[idx] {
            InfoRow::Heading(heading) => {
                if is_update_date_heading(heading) {
                    let is_small = UPDATE_LOG.contains(&format!("update small\"><div class=\"title\">{heading}"));
                    if screen.minimal {
                        section(screen, x, list_y + i as i32, w - 1, heading, Some(if is_small { 0xcccccc } else { 0x6699cc }));
                    } else {
                        // Real `.update .title` (`style.css:207-216`): left-aligned Merriweather in `#69c` (or `#fff` small)
                        subsection_title_colored(
                            screen,
                            x,
                            list_y + i as i32,
                            w - 1,
                            heading,
                            Some(if is_small { 0xcccccc } else { 0x6699cc }),
                        );
                    }
                } else {
                    subsection_title(screen, x, list_y + i as i32, w - 1, heading);
                }
            }
            InfoRow::Rich(rl) => {
                let row_bg = if !screen.minimal && screen.pixels.is_some() { None } else { Some(bg) };
                draw_menu_rich_line(screen, rl, x + 2, list_y + i as i32, avail_w as i32, row_bg);
            }
        }
    }

    if !has_olden {
        let mad_line_idx = lines_len + 1;
        if mad_line_idx >= start && mad_line_idx < start + list_h {
            let my = list_y + (mad_line_idx - start) as i32;
            if screen.minimal || screen.pixels.is_none() {
                let bw = 18.min((w - 2).max(4));
                let mx = (x + avail_w as i32 - bw).max(x + 1);
                button(
                    screen,
                    state,
                    mx,
                    my,
                    bw,
                    "* Madeleine...",
                    ButtonOpts {
                        id: "oldenDaysEgg".into(),
                        z: 18,
                        fg: Some(THEME.amber),
                        on_click: Some(HitAction::WinOldenDays),
                        tooltip: Some(TooltipSource::Static(
                            "<div class=\"name\">Forgotten Madeleine</div><div class=\"line\"></div>DashNet Farms remembers. Click it!".to_string(),
                        )),
                        ..Default::default()
                    },
                );
            } else {
                // REAL hidden `[12, 3]` madeleine icon in bottom-right of Info (`main.js:6687`)
                let mw = 2.min((w - 2).max(1)).max(1);
                let mx = (x + avail_w as i32 - mw).max(x + 1);
                let m_hover = over(state, mx, my, mw, 1);
                let iw = (1.0 / screen.cell_aspect().max(0.25)).clamp(1.2, 2.4);
                if let Some(sp) = sprites.get_icon([12, 3], iw, 1.0) {
                    screen.blit_sprite(
                        &sp,
                        mx as f64,
                        my as f64,
                        &BlitOpts {
                            brightness: if m_hover { 1.35 } else { 0.88 },
                            ..Default::default()
                        },
                    );
                }
                let mut mhit = HitRegion::new("oldenDaysEgg", mx, my, mw, 1, 18);
                mhit.on_click = Some(HitAction::WinOldenDays);
                mhit.tooltip = Some(TooltipSource::Static(
                    "<div class=\"name\">Forgotten Madeleine</div><div class=\"line\"></div>DashNet Farms remembers.".to_string(),
                ));
                screen.add_hit(mhit);
            }
        }
    }

    if total_lines > list_h {
        screen.draw_scrollbar(x + w - 1, list_y, list_h as i32, start, total_lines, list_h);
    }
}
