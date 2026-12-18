//! Ascension map, heavenly upgrade list and reincarnation controls.

use cookie_engine::data::{Pool, UPGRADES};
use cookie_engine::state::now_ms;
use cookie_engine::GameState;

use crate::tui::screen::{
    lerp_color, truncate_text, BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource,
    WheelAction, ATTR_BOLD, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{fmt, ASCENSION_MODES};
use crate::ui::menu_style::{button, caption, crate_box, crate_icon_size, crate_size, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

fn draw_line_bresenham(screen: &mut ScreenBuffer, x0: i32, y0: i32, x1: i32, y1: i32, color: i32) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;
    let mut cx = x0;
    let mut cy = y0;
    for _ in 0..300 {
        let ch = if dx > dy * 2 {
            '─'
        } else if dy > dx * 2 {
            '│'
        } else if sx == sy {
            '\\'
        } else {
            '/'
        };
        let bg = screen.get_bg(cx, cy);
        screen.set_cell(cx, cy, ch, color, Some(bg), 0);
        if cx == x1 && cy == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            cx += sx;
        }
        if e2 < dx {
            err += dx;
            cy += sy;
        }
    }
}

fn get_heavenly_upgrades(g: &GameState) -> Vec<usize> {
    (0..UPGRADES.len())
        .filter(|&id| UPGRADES[id].pool == Pool::Prestige && g.prestige_upgrade_show_if(id))
        .collect()
}

fn assigned_upgrade(g: &GameState, uid: usize) -> Option<usize> {
    let slot = UPGRADES[uid].name.strip_prefix("Permanent upgrade slot ")?;
    let index = ["I", "II", "III", "IV", "V"].iter().position(|&s| s == slot)?;
    let assigned = g.permanent_upgrades[index] as usize;
    (assigned < UPGRADES.len()).then_some(assigned)
}

fn node_badge(owned: bool, affordable: bool, available: bool) -> (&'static str, i32) {
    if owned {
        ("*", THEME.gold)
    } else if affordable {
        ("+", THEME.green)
    } else if available {
        ("o", THEME.cyan)
    } else {
        ("x", THEME.text_muted)
    }
}

fn draw_sky(screen: &mut ScreenBuffer, w: i32, h: i32) {
    // Deep cosmic nebula sky gradient + twinkling starfield
    let sky_edge = 0x040610;
    let sky_core = 0x0e1a36;
    let sky_nebula = 0x1f1238;
    for row in 0..h {
        let ny = (row as f64 / (h - 1).max(1) as f64) * 2.0 - 1.0;
        for col in 0..w {
            let nx = (col as f64 / (w - 1).max(1) as f64) * 2.0 - 1.0;
            let core_mix = (1.0 - nx.hypot(ny)).max(0.0);
            let mut bg = lerp_color(sky_edge, sky_core, core_mix * 0.85);
            let neb = (nx * 2.3 + ny * 1.7).sin() * 0.5 + 0.5;
            if neb > 0.62 {
                bg = lerp_color(bg, sky_nebula, (neb - 0.62) * 0.75);
            }
            screen.set_cell(col, row, ' ', THEME.text, Some(bg), 0);
        }
    }

    const STAR_COLORS: [i32; 4] = [0x7ea8e0, 0xffdca3, 0xc299ff, 0x8ce6ff];
    let now = now_ms();
    let star_count = ((w * h) / 38).max(1);
    for i in 0..star_count {
        let sx = (i * 73 + 17) % w;
        let sy = (i * 37 + 11) % h;
        let twinkle = ((now / 550.0 + i as f64) % 5.0) < 1.0;
        let bg = screen.get_bg(sx, sy);
        screen.set_cell(
            sx,
            sy,
            if twinkle { '*' } else { '·' },
            if twinkle {
                STAR_COLORS[(i as usize) % STAR_COLORS.len()]
            } else {
                0x2c3e5e
            },
            Some(bg),
            0,
        );
    }
}

pub fn render_ascension_screen(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let w = screen.width as i32;
    let h = screen.height as i32;
    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    if minimal {
        screen.fill_rect(0, 0, w, h, ' ', THEME.text, Some(THEME.bg_deep), 0);
    } else if has_px {
        // REAL `#ascend` (`main.js:15215`, `style.css:2945`): parallax tiled `starbg.jpg` + `shadedBorders.png`
        let (cw, ch) = screen.pixels.as_ref().map_or((8, 16), |p| (p.cw, p.ch));
        let ox = (state.ascend_cam.x * 0.25 * 0.085 * cw as f64).round() as i32;
        let oy = (state.ascend_cam.y * 0.25 * 0.044 * ch as f64).round() as i32;
        screen.draw_tiled_bg(sprites, "starbg.jpg", 0, 0, w, h, ox, oy, 0.0, Some("shadedBorders.png"));
    } else {
        draw_sky(screen, w, h);
    }

    if g.ascend_timer > 0 && !g.on_ascend {
        let pct = (g.ascend_timer as f64 / g.ascend_duration.max(1) as f64).min(1.0);
        let mut sp_h = 0;
        if !minimal {
            let frame = ((pct * 10.0).floor() as usize).min(9);
            sp_h = ((h as f64 * 0.45).floor() as i32).clamp(6, 14);
            let sp_w = sp_h * 2;
            if let Some(sp) = sprites.get_broken_cookie_frame(frame, sp_w as f64, sp_h as f64) {
                screen.blit_sprite(
                    &sp,
                    ((w - sp_w) / 2) as f64,
                    ((h - sp_h) / 2 - 2) as f64,
                    &BlitOpts {
                        brightness: 1.0 + pct * 0.45,
                        ..Default::default()
                    },
                );
            }
        }
        let msg_y = ((h + sp_h) / 2).min(h - 3);
        screen.draw_centered(0, msg_y, w, "* ASCENDING TO THE HEAVENS *", THEME.heavenly, None, ATTR_BOLD);
        let bar_y = msg_y + 1;
        let bar_w = w / 2;
        let (fill, empty) = if minimal { (THEME.bg_active, THEME.bg_panel) } else { (THEME.heavenly, 0x0a1224) };
        screen.draw_progress_bar(w / 4, bar_y, bar_w, pct, fill, empty);
        screen.draw_centered(w / 4, bar_y, bar_w, &format!("{}%", (pct * 100.0).round() as i32), THEME.text_bright, None, ATTR_BOLD);
        if minimal {
            screen.draw_centered(0, bar_y + 1, w, "Esc to skip", THEME.text_muted, None, 0);
        }
        return;
    }

    let all_heavenly = get_heavenly_upgrades(g);
    let owned_count = all_heavenly.iter().filter(|&&id| g.upgrades[id].bought).count();
    let prestige = fmt(g, g.prestige, 0);
    let cps_bonus = fmt(g, (g.prestige * g.heavenly_power * g.get_heavenly_multiplier()).round(), 0);
    let chips = fmt(g, g.heavenly_chips, 0);
    let total = all_heavenly.len();
    let map_mode = state.ascend_view != "list";
    let (mname, mdesc) = ASCENSION_MODES
        .get(g.next_ascension_mode as usize)
        .copied()
        .unwrap_or(("Standard", ""));

    if has_px {
        // REAL Cookie Clicker `#ascend` layout (`style.css:2994-3036`):
        // Full-screen starfield + constellation map underneath, `#ascendBox` (`ascendBox.png`) top-center,
        // `#ascendInfo` (`ascendInfo.png`) bottom-center, compact nav controls flanking top corners!
        let aspect = screen.cell_aspect();
        let box_h = if h >= 28 { 6 } else { 5 }.min((h / 2).max(4));
        let prest_line = format!("Prestige: {prestige} (+{cps_bonus}% CpS)");
        let hc_txt = format!("{chips} HC  ·  {owned_count}/{total}");
        let min_box_w = (prest_line.len().max(hc_txt.len() + 4) as i32 + 6).min(46);
        let ideal_box_w = ((box_h as f64 / aspect) * (344.0 / 162.0)).round() as i32;
        let box_w = ideal_box_w.max(min_box_w).min((w - 2).max(14));
        let box_x = (w - box_w) / 2;

        let info_h = 3.min((h / 4).max(2));
        let info_line1 = if map_mode {
            "Drag/WASD: pan · Wheel/+/-: zoom"
        } else {
            "Scroll to browse · Click to buy"
        };
        let info_line2 = "Click stars to buy upgrades";
        let min_info_w = (info_line1.len().max(info_line2.len()) as i32 + 6).min(44);
        let ideal_info_w = ((info_h as f64 / aspect) * (308.0 / 94.0)).round() as i32;
        let info_w = ideal_info_w.max(min_info_w).min((w - 2).max(14));
        let info_x = (w - info_w) / 2;

        if map_mode {
            let map_area = PanelRect { x: 0, y: 0, w, h };
            render_constellation_map(screen, state, g, sprites, &all_heavenly, map_area);
        } else {
            let list_area = PanelRect {
                x: 0,
                y: box_h,
                w,
                h: (h - box_h - info_h).max(4),
            };
            render_heavenly_list(screen, state, g, &all_heavenly, list_area);
        }

        // Top-center REAL `ascendBox.png` (344x162)
        screen.draw_stretched_tex(
            sprites,
            "ascendBox.png",
            box_x as f64,
            0.0,
            box_w as f64,
            box_h as f64,
            &BlitOpts::default(),
        );
        // Dark translucent `.ascendData` pill inside `ascendBox.png` for crisp legibility
        let pill_w = (box_w - 4).max(10);
        let pill_x = box_x + (box_w - pill_w) / 2;
        screen.paint_rgba_surface(
            pill_x,
            0,
            pill_w,
            3.min(box_h - 1),
            "ascDataPill",
            &BlitOpts::default(),
            |_, _, _, _| [6, 8, 16, 195],
        );
        caption(
            screen,
            pill_x as f64,
            0.08,
            pill_w as f64,
            &prest_line,
            0xffffff,
            0.84,
            1.0,
            true,
        );
        let hc_cells = (hc_txt.len() as i32 + 2).min(pill_w - 1).max(2);
        let hc_x = pill_x + (pill_w - hc_cells) / 2;
        screen.draw_real_price_icon(sprites, "heavenlyMoney.png", hc_x as f64, 1.0);
        screen.draw_text(
            hc_x + 2,
            1,
            &hc_txt,
            THEME.heavenly,
            None,
            ATTR_BOLD,
            (pill_w - 3).max(4) as usize,
        );
        // Centered REINCARNATE button inside lower bay of `ascendBox.png`
        let rein_label = "Reincarnate";
        let rein_w = (rein_label.len() as i32 + 4).min(pill_w);
        let rein_x = box_x + (box_w - rein_w) / 2;
        button(
            screen,
            state,
            rein_x,
            (box_h - 2).max(2),
            rein_w,
            rein_label,
            ButtonOpts {
                id: "ascendReincarnate".into(),
                z: 55,
                active: true,
                fg: Some(0x99eeff),
                on_click: Some(HitAction::AscendReincarnate),
                tooltip: Some(TooltipSource::Static(
                    "<div class=\"name\">Reincarnate</div><div class=\"line\"></div>Return to the mortal world with all your new Heavenly Upgrades!".to_string(),
                )),
                ..Default::default()
            },
        );

        // Top-left compact controls: View + Refocus + Zoom
        let mut bx = 1;
        let mode_label = if box_x < 28 {
            if map_mode { "Map" } else { "List" }
        } else if map_mode {
            "Constellation"
        } else {
            "List View"
        };
        let mw = mode_label.len() as i32 + 2;
        button(
            screen,
            state,
            bx,
            0,
            mw,
            mode_label,
            ButtonOpts {
                id: "ascendToggleView".into(),
                z: 55,
                active: true,
                fg: Some(THEME.gold),
                on_click: Some(HitAction::AscendToggleView),
                ..Default::default()
            },
        );
        bx += mw + 1;
        if map_mode {
            if bx + 9 < box_x {
                button(
                    screen,
                    state,
                    bx,
                    0,
                    9,
                    "Refocus",
                    ButtonOpts {
                        id: "ascendRefocus".into(),
                        z: 55,
                        fg: Some(THEME.cyan),
                        on_click: Some(HitAction::AscendRefocus),
                        ..Default::default()
                    },
                );
                bx += 10;
            }
            if bx + 8 < box_x {
                button(
                    screen,
                    state,
                    bx,
                    0,
                    4,
                    " - ",
                    ButtonOpts {
                        id: "ascendZoomOut".into(),
                        z: 55,
                        on_click: Some(HitAction::AscendZoom(0.8)),
                        ..Default::default()
                    },
                );
                button(
                    screen,
                    state,
                    bx + 4,
                    0,
                    4,
                    " + ",
                    ButtonOpts {
                        id: "ascendZoomIn".into(),
                        z: 55,
                        on_click: Some(HitAction::AscendZoom(1.25)),
                        ..Default::default()
                    },
                );
            }
        }

        // Top-right Challenge Mode button
        let ch_label = format!("Mode: {mname}");
        let ch_w = ch_label.len() as i32 + 2;
        let ch_x = w - ch_w - 1;
        if ch_x > box_x + box_w {
            button(
                screen,
                state,
                ch_x,
                0,
                ch_w,
                &ch_label,
                ButtonOpts {
                    id: "ascendChallengeMode".into(),
                    z: 55,
                    fg: Some(if g.next_ascension_mode == 1 { THEME.amber } else { THEME.text }),
                    on_click: Some(HitAction::AscendPickChallenge),
                    tooltip: Some(TooltipSource::Static(format!(
                        "<div class=\"name\">Challenge Mode: {mname}</div><div class=\"line\"></div>{mdesc}<br><small>Click to switch between Standard and Born Again.</small>"
                    ))),
                    ..Default::default()
                },
            );
        }

        // Bottom-center REAL `ascendInfo.png` (308x94)
        screen.draw_stretched_tex(
            sprites,
            "ascendInfo.png",
            info_x as f64,
            (h - info_h) as f64,
            info_w as f64,
            info_h as f64,
            &BlitOpts::default(),
        );
        let ip_w = (info_w - 4).max(10);
        let ip_x = info_x + (info_w - ip_w) / 2;
        screen.paint_rgba_surface(
            ip_x,
            (h - 2).max(0),
            ip_w,
            2.min(h),
            "ascInfoPill",
            &BlitOpts::default(),
            |_, _, _, _| [6, 8, 16, 185],
        );
        caption(screen, ip_x as f64, (h - 2).max(0) as f64, ip_w as f64, info_line1, 0xcccccc, 0.78, 0.95, false);
        caption(screen, ip_x as f64, (h - 1).max(0) as f64, ip_w as f64, info_line2, 0x99ccff, 0.78, 0.95, false);
        return;
    }

    // 1. Top HUD Bar (minimal / non-pixel fallback)
    let header = if minimal { THEME.bg_panel } else { 0x0c1529 };
    screen.fill_rect(0, 0, w, 2, ' ', THEME.text, Some(header), 0);
    let prest_txt = if minimal {
        format!("Prestige: {prestige} (+{cps_bonus}% CpS)  Chips: {chips}  {owned_count}/{total}")
    } else {
        format!("♦ Prestige: {prestige} (+{cps_bonus}% CpS)   ♦ Heavenly Chips: {chips}   * {owned_count}/{total}")
    };
    screen.draw_text(2, 0, &prest_txt, THEME.heavenly, Some(header), ATTR_BOLD, (w - 4).max(8) as usize);

    // Row 2: Controls Bar
    let mut bx = 2;
    let mode_label = if w < 96 {
        if map_mode { "Map" } else { "List" }
    } else if map_mode {
        "View: Constellation"
    } else {
        "View: List"
    };
    let mw = mode_label.len() as i32 + 2;
    button(
        screen,
        state,
        bx,
        1,
        mw,
        mode_label,
        ButtonOpts {
            id: "ascendToggleView".into(),
            z: 55,
            active: true,
            fg: Some(THEME.gold),
            on_click: Some(HitAction::AscendToggleView),
            ..Default::default()
        },
    );
    bx += mw + 1;

    if map_mode {
        button(
            screen,
            state,
            bx,
            1,
            9,
            "Refocus",
            ButtonOpts {
                id: "ascendRefocus".into(),
                z: 55,
                fg: Some(THEME.cyan),
                on_click: Some(HitAction::AscendRefocus),
                ..Default::default()
            },
        );
        bx += 10;
        button(
            screen,
            state,
            bx,
            1,
            4,
            " - ",
            ButtonOpts {
                id: "ascendZoomOut".into(),
                z: 55,
                on_click: Some(HitAction::AscendZoom(0.8)),
                ..Default::default()
            },
        );
        bx += 4;
        button(
            screen,
            state,
            bx,
            1,
            4,
            " + ",
            ButtonOpts {
                id: "ascendZoomIn".into(),
                z: 55,
                on_click: Some(HitAction::AscendZoom(1.25)),
                ..Default::default()
            },
        );
        bx += 5;
    }

    // Right side: [Challenge Mode] + [REINCARNATE]
    let rein_label = if minimal { "Reincarnate" } else { " * REINCARNATE * " };
    let rein_w = rein_label.len() as i32 + 2;
    let rein_x = w - rein_w - 1;
    button(
        screen,
        state,
        rein_x,
        1,
        rein_w,
        rein_label,
        ButtonOpts {
            id: "ascendReincarnate".into(),
            z: 55,
            fg: Some(if minimal { THEME.gold } else { THEME.bg_ascend }),
            bg: Some(if minimal { THEME.bg_panel_alt } else { THEME.heavenly }),
            on_click: Some(HitAction::AscendReincarnate),
            tooltip: Some(TooltipSource::Static(
                "<div class=\"name\">Reincarnate</div><div class=\"line\"></div>Return to the mortal world with all your new Heavenly Upgrades!".to_string(),
            )),
            ..Default::default()
        },
    );

    let ch_label = format!("Mode: {mname}");
    let ch_w = ch_label.len() as i32 + 2;
    let ch_x = rein_x - ch_w - 2;
    if ch_x > bx {
        button(
            screen,
            state,
            ch_x,
            1,
            ch_w,
            &ch_label,
            ButtonOpts {
                id: "ascendChallengeMode".into(),
                z: 55,
                fg: Some(if g.next_ascension_mode == 1 {
                    THEME.amber
                } else {
                    THEME.text
                }),
                on_click: Some(HitAction::AscendPickChallenge),
                tooltip: Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Challenge Mode: {mname}</div><div class=\"line\"></div>{mdesc}<br><small>Click to switch between Standard and Born Again.</small>"
                ))),
                ..Default::default()
            },
        );
    }

    if minimal {
        screen.draw_centered(0, 2, w, "* Owned   + Buy   o Need chips   x Locked", THEME.text_muted, None, 0);
    } else {
        screen.draw_h_line(0, 2, w, THEME.border_bright, Some(THEME.bg_ascend), '─');
    }

    let area = PanelRect {
        x: 0,
        y: 3,
        w,
        h: (h - 4).max(4),
    };
    if map_mode {
        render_constellation_map(screen, state, g, sprites, &all_heavenly, area);
    } else {
        render_heavenly_list(screen, state, g, &all_heavenly, area);
    }

    let footer_bg = if minimal { THEME.bg_panel } else { 0x0a1120 };
    screen.fill_rect(0, h - 1, w, 1, ' ', THEME.text_muted, Some(footer_bg), 0);
    let footer = if minimal && map_mode {
        "Drag/arrows/WASD: pan  Wheel/+/-: zoom  Click: buy or assign  Tab: list"
    } else if minimal {
        "Wheel/arrows: scroll  Click: buy or assign  Tab: map  R: reincarnate"
    } else if map_mode {
        "Drag mouse or use Arrow/WASD keys to pan · Wheel or +/- to zoom · Click stars to buy Heavenly Upgrades (click owned Perm Slots to assign!)"
    } else {
        "Scroll wheel to browse · Click any affordable Heavenly Upgrade to purchase (click owned Permanent Upgrade Slots to assign!)"
    };
    screen.draw_centered(1, h - 1, w - 2, footer, THEME.text_muted, Some(footer_bg), 0);
}

fn render_constellation_map(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    upgrades: &[usize],
    area: PanelRect,
) {
    let (x, y, w, h) = (area.x, area.y, area.w, area.h);
    let cam = state.ascend_cam;
    let mouse = state.mouse;

    let mut pan_hit = HitRegion::new("ascendCanvasPan", x, y, w, h, 45);
    pan_hit.on_wheel = Some(WheelAction::AscendZoom);
    screen.add_hit(pan_hit);

    screen.push_clip(x, y, w, h);

    let scale_x = 0.085 * cam.zoom;
    let scale_y = 0.044 * cam.zoom;
    let to_screen = |wx: f64, wy: f64| -> (i32, i32) {
        (
            (x as f64 + w as f64 / 2.0 + (wx - cam.x) * scale_x).round() as i32,
            (y as f64 + h as f64 / 2.0 + (wy - cam.y) * scale_y).round() as i32,
        )
    };

    // 0. REAL wispy nebula rings around constellation origin (0, 0) (`main.js:15222-15232`)
    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    if has_px {
        let (ox, oy) = to_screen(0.0, 0.0);
        let aspect = screen.cell_aspect();
        let s1_w = (28.0 + 7.0 * (g.t as f64 * 0.007).sin()) * cam.zoom;
        let s1_h = s1_w * aspect;
        screen.draw_rotated_tex(
            sprites,
            "heavenRing1.jpg",
            ox as f64 - s1_w * 0.5,
            oy as f64 - s1_h * 0.5,
            s1_w,
            s1_h,
            g.t as f64 * 0.001,
            &BlitOpts {
                additive: true,
                alpha_scale: 0.50,
                ..Default::default()
            },
        );
        let s2_w = (28.0 + 7.0 * (g.t as f64 * 0.0037).sin()) * cam.zoom;
        let s2_h = s2_w * aspect;
        screen.draw_rotated_tex(
            sprites,
            "heavenRing2.jpg",
            ox as f64 - s2_w * 0.5,
            oy as f64 - s2_h * 0.5,
            s2_w,
            s2_h,
            -(g.t as f64 * 0.0007),
            &BlitOpts {
                additive: true,
                alpha_scale: 0.50,
                ..Default::default()
            },
        );
    }

    // 1. Parent-child prerequisite lines
    for &uid in upgrades {
        let u = &UPGRADES[uid];
        if u.parents.is_empty() {
            continue;
        }
        let st = &g.upgrades[uid];
        let (p1x, p1y) = to_screen(u.pos_x, u.pos_y);
        for &pid_u16 in u.parents {
            let pid = pid_u16 as usize;
            if pid >= UPGRADES.len() {
                continue;
            }
            let parent = &UPGRADES[pid];
            let pst = &g.upgrades[pid];
            let (p2x, p2y) = to_screen(parent.pos_x, parent.pos_y);
            if (p1x < x - 20 && p2x < x - 20)
                || (p1x > x + w + 20 && p2x > x + w + 20)
                || (p1y < y - 10 && p2y < y - 10)
                || (p1y > y + h + 10 && p2y > y + h + 10)
            {
                continue;
            }
            let line_col = if minimal {
                if pst.bought { THEME.border_bright } else { THEME.border }
            } else if st.bought && pst.bought {
                0x8c7028
            } else if pst.bought {
                if st.can_be_purchased {
                    lerp_color(0x397494, 0xffec99, 0.52 + (g.t as f64 * 0.1).sin() * 0.32)
                } else {
                    0x2f6482
                }
            } else {
                0x1a2436
            };
            if has_px {
                screen.draw_pixel_line(
                    p1x as f64,
                    p1y as f64,
                    p2x as f64,
                    p2y as f64,
                    line_col,
                    pst.bought && st.can_be_purchased && !st.bought,
                );
            } else {
                draw_line_bresenham(screen, p1x, p1y, p2x, p2y, line_col);
            }
        }
    }

    // 2. Heavenly upgrade star nodes
    for &uid in upgrades {
        let u = &UPGRADES[uid];
        let st = &g.upgrades[uid];
        let (sx, sy) = to_screen(u.pos_x, u.pos_y);
        if sx < x + 1 || sx >= x + w - 2 || sy < y || sy >= y + h {
            continue;
        }
        let avail = st.can_be_purchased;
        let can_afford = avail && g.upgrade_can_buy(uid);
        let large = (st.bought || avail) && cam.zoom >= 0.85 && sy > y;
        let (nw, nh) = if minimal {
            (if large { 3 } else { 1 }, 1)
        } else if large {
            crate_size(screen)
        } else {
            ((1.0 / screen.cell_aspect()).round().clamp(1.0, 4.0) as i32, 1)
        };
        let nx = sx - nw / 2;
        let ny = sy - nh / 2;
        let hover = !state.ascend_panning
            && mouse.y >= ny && mouse.y < ny + nh
            && mouse.x >= nx && mouse.x < nx + nw;

        let (glyph, fg, bg) = if minimal {
            let (mark, color) = node_badge(st.bought, can_afford, avail);
            (mark, color, if hover { THEME.bg_hover } else { THEME.bg_deep })
        } else if st.bought {
            ("*", THEME.gold, if hover { 0x544012 } else { 0x33260b })
        } else if can_afford {
            ("♦", THEME.heavenly, if hover { 0x1e5273 } else { 0x12364f })
        } else if avail {
            ("○", 0x6e9bc2, if hover { 0x213652 } else { 0x101d30 })
        } else if hover {
            ("·", THEME.text_muted, 0x1d2738)
        } else {
            ("·", 0x3b4a61, screen.get_bg(sx, sy))
        };

        if minimal {
            if large {
                screen.set_cell(nx, sy, '[', fg, Some(bg), 0);
                screen.set_cell(nx + 2, sy, ']', fg, Some(bg), 0);
            }
            screen.draw_text(sx, sy, glyph, fg, Some(bg), ATTR_BOLD, 1);
        } else if has_px && (st.bought || avail) {
            // REAL `ascendSlot.png` (264x88 = 3x 88x88 celestial circular rings):
            // x=0 bought gold/silver ring, x=88 bright hover ring, x=176 locked/available bronze ring!
            let slot_sx = if hover {
                88.0
            } else if st.bought {
                0.0
            } else {
                176.0
            };
            let ring_w = if large { (nw as f64 * 1.15).max(4.0) } else { (nw as f64 * 1.4).max(2.4) };
            let ring_h = if large { (nh as f64 * 1.15).max(2.0) } else { (nh as f64 * 1.4).max(1.2) };
            let rx = sx as f64 - ring_w * 0.5;
            let ry = sy as f64 - ring_h * 0.5;
            screen.draw_tex_rect(
                sprites,
                "ascendSlot.png",
                slot_sx,
                0.0,
                88.0,
                88.0,
                rx,
                ry,
                ring_w,
                ring_h,
                &BlitOpts {
                    alpha_scale: if st.bought || can_afford || hover { 1.0 } else { 0.72 },
                    brightness: if hover { 1.25 } else { 1.0 },
                    ..Default::default()
                },
            );
            let icon = UPGRADES[assigned_upgrade(g, uid).unwrap_or(uid)].icon;
            let iw = ring_w * 0.56;
            let ih = ring_h * 0.56;
            if let Some(sp) = sprites.get_icon(icon, iw, ih) {
                screen.blit_sprite(
                    &sp,
                    sx as f64 - iw * 0.5,
                    sy as f64 - ih * 0.5,
                    &BlitOpts {
                        brightness: if hover {
                            1.35
                        } else if st.bought || can_afford {
                            1.08
                        } else {
                            0.55
                        },
                        ..Default::default()
                    },
                );
            }
        } else if st.bought || avail {
            let icon = UPGRADES[assigned_upgrade(g, uid).unwrap_or(uid)].icon;
            let edge = if hover { THEME.text_bright } else { fg };
            let (iw, ih) = if large {
                crate_box(screen, nx, ny, nw, nh, bg, edge);
                crate_icon_size(screen, nw, nh)
            } else {
                screen.fill_rect(nx, ny, nw, nh, ' ', fg, Some(bg), 0);
                (nw as f64, nh as f64)
            };
            if let Some(sp) = sprites.get_icon(icon, iw, ih) {
                screen.blit_sprite(
                    &sp,
                    nx as f64 + (nw as f64 - iw) / 2.0,
                    ny as f64 + (nh as f64 - ih) / 2.0,
                    &BlitOpts {
                        fallback_bg: Some(bg),
                        brightness: if hover {
                            1.35
                        } else if st.bought || can_afford {
                            1.05
                        } else {
                            0.55
                        },
                        ..Default::default()
                    },
                );
            }
        } else if has_px {
            // Subtle dimmed `ascendSlot.png` bronze ring for locked constellation nodes
            let rw = if hover { 3.2 } else { 2.0 };
            let rh = rw * screen.cell_aspect();
            screen.draw_tex_rect(
                sprites,
                "ascendSlot.png",
                if hover { 88.0 } else { 176.0 },
                0.0,
                88.0,
                88.0,
                sx as f64 - rw * 0.5,
                sy as f64 - rh * 0.5,
                rw,
                rh,
                &BlitOpts {
                    alpha_scale: if hover { 0.85 } else { 0.42 },
                    ..Default::default()
                },
            );
        } else {
            if hover {
                screen.draw_plate((sx - 1) as f64, sy as f64, 3, bg, 0.85);
            }
            screen.draw_overlay_text(sx as f64, sy as f64, glyph, fg, 1, 1.0);
        }

        if hover || cam.zoom >= 2.0 || u.name == "Legacy" {
            if minimal {
                let slot_label;
                let name = if let Some(slot) = u.name.strip_prefix("Permanent upgrade slot ") {
                    slot_label = match assigned_upgrade(g, uid) {
                        Some(id) => format!("{slot}: {}", UPGRADES[id].name),
                        None => format!("Slot {slot}"),
                    };
                    slot_label.as_str()
                } else {
                    u.name
                };
                let room = (x + w - nx - nw).min(18) as usize;
                screen.draw_text(nx + nw, sy, name, fg, Some(THEME.bg_deep), if hover { ATTR_BOLD } else { 0 }, room);
            } else {
                let label = truncate_text(u.name, 18);
                if nx + nw + label.len() as i32 <= x + w {
                    screen.draw_overlay_text(
                        (nx + nw) as f64,
                        sy as f64,
                        &label,
                        if hover { THEME.text_bright } else { fg },
                        18,
                        1.0,
                    );
                }
            }
        }

        let mut nhit = HitRegion::new(format!("heavenlyNode-{uid}"), nx, ny, nw, nh, 52);
        nhit.on_click = Some(HitAction::AscendClickNode(uid));
        nhit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(nhit);
    }

    screen.pop_clip();
}

fn render_heavenly_list(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    upgrades: &[usize],
    area: PanelRect,
) {
    let (x, y, w, h) = (area.x, area.y, area.w, area.h);
    let cur_filter = state.ascend_list_filter.clone();
    let mut fx = x + 2;
    const FILTERS: &[(&str, &str)] = &[
        ("available", "Available"),
        ("owned", "Owned"),
        ("all", "All Heavenly Upgrades"),
    ];
    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    let header = if minimal { THEME.bg_panel } else { 0x0d1629 };
    if has_px {
        screen.paint_rgba_surface(x, y, w, 1, "ascListHdr", &BlitOpts::default(), |_, _, _, _| [6, 12, 24, 175]);
    } else {
        screen.fill_rect(x, y, w, 1, ' ', THEME.text, Some(header), 0);
    }
    for &(fid, flbl) in FILTERS {
        let bw = flbl.len() as i32 + 2;
        button(
            screen,
            state,
            fx,
            y,
            bw,
            flbl,
            ButtonOpts {
                id: format!("ascListFilter-{fid}"),
                z: 54,
                active: cur_filter == fid,
                on_click: Some(HitAction::AscendListFilter(fid.to_string())),
                ..Default::default()
            },
        );
        fx += bw + 1;
    }

    let mut list: Vec<usize> = upgrades
        .iter()
        .copied()
        .filter(|&id| {
            let st = &g.upgrades[id];
            match cur_filter.as_str() {
                "available" => !st.bought && st.can_be_purchased,
                "owned" => st.bought,
                _ => true,
            }
        })
        .collect();
    list.sort_by(|&a, &b| {
        g.upgrade_price(a)
            .partial_cmp(&g.upgrade_price(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let list_y = y + 1;
    let list_h = (h - 1).max(1) as usize;
    let max_scroll = list.len().saturating_sub(list_h);
    let cur_scroll = state.scroll_get("ascendList").min(max_scroll);
    state.scroll_set("ascendList", cur_scroll);

    let mut lscroll = HitRegion::new("ascendListScroll", x, list_y, w, list_h as i32, 46);
    lscroll.on_wheel = Some(WheelAction::Scroll {
        key: "ascendList".to_string(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(lscroll);

    if list.is_empty() {
        screen.draw_centered(
            x,
            list_y + (list_h as i32) / 2,
            w,
            "No heavenly upgrades in this category.",
            THEME.text_muted,
            if has_px { None } else { Some(if minimal { THEME.bg_deep } else { THEME.bg_ascend }) },
            0,
        );
        return;
    }

    let mouse = state.mouse;
    let list_w = if list.len() > list_h { w - 3 } else { w - 2 };
    for i in 0..list_h {
        let idx = cur_scroll + i;
        if idx >= list.len() {
            break;
        }
        let uid = list[idx];
        let u = &UPGRADES[uid];
        let st = &g.upgrades[uid];
        let ry = list_y + i as i32;
        let hover = mouse.y == ry && mouse.x >= x + 1 && mouse.x < x + 1 + list_w;
        let can_buy = !st.bought && st.can_be_purchased && g.upgrade_can_buy(uid);
        let bg = if hover {
            THEME.bg_hover
        } else if minimal {
            if i % 2 == 0 { THEME.bg_panel } else { THEME.bg_panel_alt }
        } else if st.bought {
            0x24200e
        } else if can_buy {
            0x102838
        } else {
            0x0b1222
        };

        let row_tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if hover {
                ("ascRowHov", [34, 48, 72, 185])
            } else if st.bought {
                ("ascRowOwn", [44, 38, 16, 165])
            } else if can_buy {
                ("ascRowBuy", [16, 44, 62, 165])
            } else {
                ("ascRow", [10, 16, 30, 145])
            };
            screen.paint_rgba_surface(x + 1, ry, list_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(x + 1, ry, list_w, 1, ' ', THEME.text, Some(bg), 0);
        }
        let (badge, fg) = if minimal {
            node_badge(st.bought, can_buy, st.can_be_purchased)
        } else if st.bought {
            ("*", THEME.gold)
        } else if can_buy {
            ("♦", THEME.heavenly)
        } else if st.can_be_purchased {
            ("○", THEME.text)
        } else {
            ("x", THEME.text_dim)
        };
        let price_str = if st.bought {
            if u.name.starts_with("Permanent upgrade slot") {
                if minimal {
                    let assigned = assigned_upgrade(g, uid).map_or("Empty", |id| UPGRADES[id].name);
                    format!("{} (Click to set)", truncate_text(assigned, (list_w - 47).max(5) as usize))
                } else {
                    "OWNED (Click to set)".to_string()
                }
            } else {
                "OWNED".to_string()
            }
        } else {
            format!("{} HC", fmt(g, g.upgrade_price(uid), 0))
        };

        screen.draw_text(
            x + 2,
            ry,
            &format!("{badge} {}", u.name),
            fg,
            row_tbg,
            if st.bought || can_buy { ATTR_BOLD } else { 0 },
            (list_w - price_str.len() as i32 - 4).max(10) as usize,
        );
        screen.draw_right(
            x + 1,
            ry,
            list_w - 1,
            &price_str,
            if st.bought {
                THEME.gold
            } else if can_buy {
                THEME.green
            } else {
                THEME.red
            },
            row_tbg,
            0,
        );

        let mut ihit = HitRegion::new(format!("ascListItem-{uid}"), x + 1, ry, list_w, 1, 52);
        ihit.on_click = Some(HitAction::AscendClickNode(uid));
        ihit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(ihit);
    }

    if list.len() > list_h {
        screen.draw_scrollbar(x + w - 1, list_y, list_h as i32, cur_scroll, list.len(), list_h);
    }
}
