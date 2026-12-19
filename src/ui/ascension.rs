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

// The map, its links and the list all use the same unlock snapshot. In particular,
// don't reformat prestige for the visibility rule on every visit to a parent.
pub(crate) struct HeavenlyTree {
    ids: [usize; UPGRADES.len()],
    len: usize,
    /// `canBePurchased` from `Game.BuildAscendTree` (or Neuromancy).
    pub(crate) open: [bool; UPGRADES.len()],
}

impl HeavenlyTree {
    pub(crate) fn new(g: &GameState) -> Self {
        let mut tree = Self { ids: [0; UPGRADES.len()], len: 0, open: [false; UPGRADES.len()] };
        let debug = g.has("Neuromancy");
        for (uid, u) in UPGRADES.iter().enumerate() {
            if u.pool != Pool::Prestige {
                continue;
            }
            let st = &g.upgrades[uid];
            let shown = g.prestige_upgrade_show_if(uid);
            tree.open[uid] = st.bought || st.can_be_purchased || debug || (shown && u.parents.iter().all(|&pid| {
                (pid as usize) < UPGRADES.len() && g.upgrades[pid as usize].bought
            }));
            if shown {
                tree.ids[tree.len] = uid;
                tree.len += 1;
            }
        }
        tree
    }

    /// Prestige upgrades whose `showIf` passes, in id order.
    pub(crate) fn shown(&self) -> &[usize] {
        &self.ids[..self.len]
    }

    fn on_map(&self, uid: usize) -> bool {
        self.open[uid] || UPGRADES[uid].parents.iter().any(|&pid| {
            (pid as usize) < UPGRADES.len() && self.open[pid as usize]
        })
    }
}

pub(crate) fn assigned_upgrade(g: &GameState, uid: usize) -> Option<usize> {
    let slot = UPGRADES[uid].name.strip_prefix("Permanent upgrade slot ")?;
    let index = ["I", "II", "III", "IV", "V"].iter().position(|&s| s == slot)?;
    let assigned = g.permanent_upgrades[index] as usize;
    (assigned < UPGRADES.len()).then_some(assigned)
}

fn node_display_label(g: &GameState, uid: usize) -> String {
    let u = &UPGRADES[uid];
    if let Some(slot) = u.name.strip_prefix("Permanent upgrade slot ") {
        match assigned_upgrade(g, uid) {
            Some(id) => format!("{slot}: {}", UPGRADES[id].name),
            None => format!("Slot {slot}"),
        }
    } else {
        u.name.to_string()
    }
}

const BRASS: i32 = 0xffca78;
const POWDER: i32 = 0x98caff;
const MINT: i32 = 0x7ce4b5;
const CORAL: i32 = 0xff8787;
const OWNED: (char, &str, i32) = ('◆', "Owned", BRASS);
const BUY: (char, &str, i32) = ('●', "Buy", MINT);
const NEED_CHIPS: (char, &str, i32) = ('○', "Need chips", POWDER);
const LOCKED: (char, &str, i32) = ('×', "Locked", THEME.text_muted);

fn node_badge(owned: bool, affordable: bool, available: bool) -> (char, &'static str, i32) {
    if owned { OWNED } else if affordable { BUY } else if available { NEED_CHIPS } else { LOCKED }
}

// Fixed, sparse points of light; no per-cell gradient or idle animation in text mode.
fn draw_stars(screen: &mut ScreenBuffer, w: i32, h: i32) {
    let mut seed = 19u32;
    for row in 0..h {
        let mut col = 0;
        while col < w {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = col + ((seed >> 16) % 53) as i32;
            let color = if seed % 7 == 0 { THEME.text_dim } else { THEME.border };
            screen.set_cell(x, row, '·', color, None, 0);
            col += 53;
        }
    }
}

fn draw_ascent(screen: &mut ScreenBuffer, w: i32, h: i32, pct: f64) {
    let width = (w - 4).clamp(0, 44);
    let x = (w - width) / 2;
    let y = (h - 3).max(0) / 2;
    if h >= 10 {
        screen.draw_centered(0, y - 2, w, "·   ─────  ◆  ─────   ·", BRASS, None, 0);
    }
    let title = if width >= 29 { "Ascending to the heavens" } else { "Ascending" };
    screen.draw_text(x, y, title, THEME.text_bright, None, ATTR_BOLD, (width - 5).max(0) as usize);
    screen.draw_right(x, y, width, &format!("{:.0}%", pct * 100.0), BRASS, None, ATTR_BOLD);
    let filled = (width as f64 * pct).round() as i32;
    screen.draw_h_line(x, y + 1, filled, BRASS, Some(THEME.bg_panel), '█');
    screen.draw_h_line(x + filled, y + 1, width - filled, THEME.border_bright, Some(THEME.bg_panel), '─');
    screen.draw_centered(0, y + if h >= 6 { 3 } else { 2 }, w, "Esc to skip", POWDER, None, 0);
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
        if state.ascend_view != "list" || !g.on_ascend {
            draw_stars(screen, w, h);
        }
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
        let dur = g.ascend_duration.max(1) as f64;
        let timer = g.ascend_timer as f64;
        let pct = (timer / dur).min(1.0);
        if minimal {
            draw_ascent(screen, w, h, pct);
            return;
        }
        let half = dur * 0.5;
        let sp_h = ((h as f64 * 0.45).floor() as i32).clamp(6, 14);
        {
            let sp_w = (sp_h as f64 / screen.cell_aspect()).round().max(6.0);
            let sp_h_f = sp_h as f64;
            let cx = w as f64 * 0.5;
            let cy = h as f64 * 0.5 - 2.0;
            let t_base = ((timer - half) / (dur - half)).max(0.0);
            let t_fly = t_base.sqrt();
            let shake = if timer < half { timer / half } else { 0.0 };
            let jx = ((g.t as f64 * 1.7).sin()) * 0.45 * shake;
            let jy = ((g.t as f64 * 2.3).cos()) * 0.25 * shake;

            if has_px && t_base > 0.0 {
                let ring_alpha = (1.0 - t_fly.sqrt()).clamp(0.0, 1.0);
                let s1_w = sp_w * (0.8 + t_base.powf(0.6) * 1.6);
                let s1_h = s1_w * screen.cell_aspect();
                screen.draw_rotated_tex(
                    sprites,
                    "heavenRing1.jpg",
                    cx - s1_w * 0.5,
                    cy - s1_h * 0.5,
                    s1_w,
                    s1_h,
                    g.t as f64 * 0.007,
                    &BlitOpts { additive: true, alpha_scale: ring_alpha, ..Default::default() },
                );
                let s2_w = sp_w * (0.8 + (1.0 - t_base).powf(0.4) * 1.6);
                let s2_h = s2_w * screen.cell_aspect();
                screen.draw_rotated_tex(
                    sprites,
                    "heavenRing2.jpg",
                    cx - s2_w * 0.5,
                    cy - s2_h * 0.5,
                    s2_w,
                    s2_h,
                    -(g.t as f64 * 0.002),
                    &BlitOpts { additive: true, alpha_scale: ring_alpha, ..Default::default() },
                );
            }

            let halo_alpha = if timer < half {
                timer / half
            } else {
                (1.0 - (t_fly * 3.0).min(1.0)).max(0.0)
            };
            if has_px && halo_alpha > 0.01 {
                let hw = sp_w * 1.5;
                let hh = sp_h_f * 1.5;
                screen.draw_stretched_tex(
                    sprites,
                    "brokenCookieHalo.png",
                    cx + jx - hw * 0.5,
                    cy + jy - hh * 0.5,
                    hw,
                    hh,
                    &BlitOpts { alpha_scale: halo_alpha, ..Default::default() },
                );
            }

            // `main.js:15590-15611`: 10 pie-slice chunks shake then fly outward radially.
            const CHUNKS: [usize; 10] = [7, 6, 3, 2, 8, 1, 9, 5, 0, 4];
            let chunk_alpha = (1.0 - t_fly).clamp(0.0, 1.0);
            let scale = 1.0 + t_fly * 0.5;
            let cw_f = sp_w * scale;
            let ch_f = sp_h_f * scale;
            if chunk_alpha > screen.min_sprite_opacity() {
                for (i, &chunk) in CHUNKS.iter().enumerate() {
                    let dist = t_fly * (2.5 + ((i + 2) % 3) as f64 * 1.4);
                    let ang = -(((chunk + 4) % 10) as f64 / 10.0) * std::f64::consts::TAU;
                    let dx = cx + jx + ang.sin() * dist / screen.cell_aspect() - cw_f * 0.5;
                    let dy = cy + jy + ang.cos() * dist - ch_f * 0.5;
                    if let Some(sp) = sprites.get_broken_cookie_frame(chunk, cw_f, ch_f) {
                        screen.blit_sprite(
                            &sp,
                            dx,
                            dy,
                            &BlitOpts {
                                alpha_scale: chunk_alpha,
                                brightness: 1.0 + pct * 0.4,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        let msg_y = ((h + sp_h) / 2).min(h - 3);
        screen.draw_centered(0, msg_y, w, "* ASCENDING TO THE HEAVENS *", THEME.heavenly, None, ATTR_BOLD);
        let bar_y = msg_y + 1;
        let bar_w = w / 2;
        screen.draw_progress_bar(w / 4, bar_y, bar_w, pct, THEME.heavenly, 0x0a1224);
        screen.draw_centered(w / 4, bar_y, bar_w, &format!("{}%", (pct * 100.0).round() as i32), THEME.text_bright, None, ATTR_BOLD);
        return;
    }

    let mut tree = HeavenlyTree::new(g);
    let owned_count = tree.ids[..tree.len].iter().filter(|&&id| g.upgrades[id].bought).count();
    let prestige = fmt(g, g.prestige, 0);
    let cps_bonus = fmt(g, g.prestige * g.heavenly_power * g.get_heavenly_multiplier(), 1);
    let chips = fmt(g, g.heavenly_chips, 0);
    let total = tree.len;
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
            render_constellation_map(screen, state, g, sprites, &tree, map_area);
        } else {
            let list_area = PanelRect {
                x: 0,
                y: box_h,
                w,
                h: (h - box_h - info_h).max(4),
            };
            render_heavenly_list(screen, state, g, &mut tree, list_area);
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
        // Non-blocking tooltips for Prestige & Heavenly Chips (`main.js:4066-4067`)
        let mut ptip = HitRegion::new("ascData1Tip", pill_x, 0, pill_w, 1, 54);
        ptip.tooltip = Some(TooltipSource::Static(format!(
            "(<b>{prestige}</b>)<div class=\"line\"></div>Each prestige level grants you a permanent <b>+1% CpS</b>.<br>Currently granting <b>+{cps_bonus}% CpS</b>."
        )));
        screen.add_hit(ptip);
        let mut hctip = HitRegion::new("ascData2Tip", pill_x, 1, pill_w, 1, 54);
        hctip.tooltip = Some(TooltipSource::Static(format!(
            "(<b>{chips} heavenly chips</b>)<div class=\"line\"></div>Heavenly chips are used to buy heavenly upgrades.<br>You gain <b>1 chip</b> every time you gain a prestige level."
        )));
        screen.add_hit(hctip);

        // Centered red REINCARNATE button (`style.css:305`: `a.option.framed.large.red`)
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
                fg: Some(0xffffff),
                bg: Some(0x9a2400),
                on_click: Some(HitAction::AscendReincarnate),
                tooltip: Some(TooltipSource::Static(
                    "<div class=\"name\">Reincarnate</div><div class=\"line\"></div>Click this once you've bought everything you need! Return to the mortal world with all your new Heavenly Upgrades.".to_string(),
                )),
                ..Default::default()
            },
        );

        // Top-left compact controls: View + Refocus + Zoom (wrap cleanly to row 1 on narrow windows)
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
            let (ref_x, ref_y) = if bx + 9 < box_x {
                let p = (bx, 0);
                bx += 10;
                p
            } else {
                (1, 1)
            };
            button(
                screen,
                state,
                ref_x,
                ref_y,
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
            let (zx, zy) = if ref_y == 0 && bx + 8 < box_x {
                (bx, 0)
            } else if ref_y == 1 && ref_x + 18 < box_x {
                (ref_x + 10, 1)
            } else {
                (1, if ref_y == 0 { 1 } else { 2 })
            };
            button(
                screen,
                state,
                zx,
                zy,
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
                zx + 4,
                zy,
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

        // Top-right Challenge Mode button + icon (`main.js:4017-4034`)
        let ch_icon = if g.next_ascension_mode == 1 { [2, 7] } else { [10, 0] };
        let ch_label = if w - (box_x + box_w) >= 20 {
            format!("Mode: {mname}")
        } else {
            mname.to_string()
        };
        let ch_w = (ch_label.len() as i32 + 2).min((w - (box_x + box_w) - 1).max(8));
        let (ch_x, ch_y) = if w - ch_w - 1 > box_x + box_w {
            (w - ch_w - 1, 0)
        } else {
            ((w - ch_w - 1).max(box_x + box_w + 1).min(w - ch_w), 1)
        };
        if ch_x >= 0 && ch_x + ch_w <= w {
            button(
                screen,
                state,
                ch_x,
                ch_y,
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
            let iw = (1.0 / aspect).clamp(1.5, 2.5);
            if ch_x as f64 - iw - 0.3 > (box_x + box_w) as f64 {
                if let Some(sp) = sprites.get_icon(ch_icon, iw, 1.0) {
                    screen.blit_sprite(&sp, ch_x as f64 - iw - 0.3, ch_y as f64, &BlitOpts::default());
                }
            }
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

    let controls_y = if minimal {
        draw_dashboard(screen, state, &prestige, &cps_bonus, &chips, owned_count, total);
        0
    } else {
        let header = 0x0c1529;
        screen.fill_rect(0, 0, w, 2, ' ', THEME.text, Some(header), 0);
        let prest_txt = format!("♦ Prestige: {prestige} (+{cps_bonus}% CpS)   ♦ Heavenly Chips: {chips}   * {owned_count}/{total}");
        screen.draw_text(2, 0, &prest_txt, THEME.heavenly, Some(header), ATTR_BOLD, (w - 4).max(8) as usize);
        screen.draw_h_line(0, 2, w, THEME.border_bright, Some(THEME.bg_ascend), '─');
        1
    };

    let mut bx = if minimal && w >= 66 { (w - 54).min(16) } else { 2 };
    let mode_label = if minimal && w >= 84 {
        if map_mode { "Constellation" } else { "Upgrade list" }
    } else if w < 96 {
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
        controls_y,
        mw,
        mode_label,
        ButtonOpts {
            id: "ascendToggleView".into(),
            z: 55,
            active: true,
            fg: Some(if minimal { BRASS } else { THEME.gold }),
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
            controls_y,
            9,
            "Refocus",
            ButtonOpts {
                id: "ascendRefocus".into(),
                z: 55,
                fg: Some(if minimal { POWDER } else { THEME.cyan }),
                on_click: Some(HitAction::AscendRefocus),
                ..Default::default()
            },
        );
        bx += 10;
        button(
            screen,
            state,
            bx,
            controls_y,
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
            controls_y,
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
        controls_y,
        rein_w,
        rein_label,
        ButtonOpts {
            id: "ascendReincarnate".into(),
            z: 55,
            primary: minimal,
            fg: Some(if minimal { BRASS } else { THEME.bg_ascend }),
            bg: Some(if minimal { THEME.bg_panel } else { THEME.heavenly }),
            on_click: Some(HitAction::AscendReincarnate),
            tooltip: Some(TooltipSource::Static(
                "<div class=\"name\">Reincarnate</div><div class=\"line\"></div>Return to the mortal world with all your new Heavenly Upgrades!".to_string(),
            )),
            ..Default::default()
        },
    );

    let mode_text;
    let ch_label = if minimal && rein_x - bx < 22 {
        mname
    } else {
        mode_text = format!("Mode: {mname}");
        &mode_text
    };
    let ch_w = ch_label.len() as i32 + 2;
    let ch_x = rein_x - ch_w - 2;
    if ch_x > bx {
        button(
            screen,
            state,
            ch_x,
            controls_y,
            ch_w,
            ch_label,
            ButtonOpts {
                id: "ascendChallengeMode".into(),
                z: 55,
                fg: Some(if g.next_ascension_mode == 1 {
                    if minimal { CORAL } else { THEME.amber }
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

    // Keep the projection origin in sync with pointer-centred wheel zoom.
    let area = PanelRect {
        x: 0,
        y: 3,
        w,
        h: (h - 4).max(4),
    };
    if map_mode {
        render_constellation_map(screen, state, g, sprites, &tree, area);
    } else {
        render_heavenly_list(screen, state, g, &mut tree, area);
    }

    if minimal {
        draw_navigation(screen, map_mode);
        return;
    }
    let footer_bg = 0x0a1120;
    screen.fill_rect(0, h - 1, w, 1, ' ', THEME.text_muted, Some(footer_bg), 0);
    let footer = if map_mode {
        "Drag mouse or use Arrow/WASD keys to pan · Wheel or +/- to zoom · Click stars to buy Heavenly Upgrades (click owned Perm Slots to assign!)"
    } else {
        "Scroll wheel to browse · Click any affordable Heavenly Upgrade to purchase (click owned Permanent Upgrade Slots to assign!)"
    };
    screen.draw_centered(1, h - 1, w - 2, footer, THEME.text_muted, Some(footer_bg), 0);
}

fn draw_dashboard(
    screen: &mut ScreenBuffer,
    state: &UiState,
    prestige: &str,
    bonus: &str,
    chips: &str,
    owned: usize,
    total: usize,
) {
    let w = screen.width as i32;
    screen.fill_rect(0, 0, w, 1, ' ', THEME.text, Some(THEME.bg_panel_alt), 0);
    screen.fill_rect(0, 1, w, 2, ' ', THEME.text, Some(THEME.bg_panel), 0);
    screen.set_cell(0, 0, '▌', BRASS, None, ATTR_BOLD);
    if w >= 66 {
        screen.draw_text(2, 0, "ASCENSION", THEME.text_bright, None, ATTR_BOLD, 9);
    }

    let bonus = format!("+{bonus}% CpS");
    let balance = format!("{owned}/{total}");
    let full = prestige.len() + bonus.len() + chips.len() + 32 <= screen.width;
    screen.draw_text(2, 1, "Prestige", THEME.text_muted, None, 0, 8);
    let mut col = 11;
    col += screen.draw_text(col, 1, prestige, BRASS, None, ATTR_BOLD, prestige.len()) as i32 + 2;
    col += screen.draw_text(col, 1, &bonus, POWDER, None, ATTR_BOLD, (w - col).max(0) as usize) as i32;
    let chip_label = if full { "Heavenly chips" } else { "Chips" };
    let chip_w = (chip_label.len() + chips.len() + 1) as i32;
    let chip_y = if col + chip_w + 4 <= w { 1 } else { 2 };
    let chip_x = (w - chip_w - 2).max(0);
    screen.draw_text(chip_x, chip_y, chip_label, THEME.text_muted, None, 0, chip_label.len());
    screen.draw_text(chip_x + chip_label.len() as i32 + 1, chip_y, chips, BRASS, None, ATTR_BOLD, chips.len());

    let legend_end = if chip_y == 2 { chip_x - 1 } else { w - 1 };
    let gap = if legend_end >= 60 { 3 } else { 1 };
    col = 2;
    for (glyph, label, color) in [OWNED, BUY, NEED_CHIPS, LOCKED] {
        if col >= legend_end { break; }
        screen.set_cell(col, 2, glyph, color, None, ATTR_BOLD);
        col += 2;
        if glyph != OWNED.0 || legend_end >= 45 {
            col += screen.draw_text(col, 2, label, THEME.text, None, 0, (legend_end - col).max(0) as usize) as i32;
            if glyph == OWNED.0 { col += 1; }
        }
        if glyph == OWNED.0 {
            col += screen.draw_text(col, 2, &balance, BRASS, None, ATTR_BOLD, (legend_end - col).max(0) as usize) as i32;
        }
        col += gap;
    }
    if chip_y == 1 && col + 12 <= w {
        if state.ascend_view != "list" {
            let zoom = format!("Zoom {:.0}%", state.ascend_cam.zoom * 100.0);
            screen.draw_right(0, 2, w - 2, &zoom, POWDER, None, 0);
        } else {
            screen.draw_right(0, 2, w - 2, "By cost", POWDER, None, 0);
        }
    }
}

fn draw_navigation(screen: &mut ScreenBuffer, map: bool) {
    let w = screen.width as i32;
    let y = screen.height as i32 - 1;
    screen.fill_rect(0, y, w, 1, ' ', THEME.text, Some(THEME.bg_panel_alt), 0);
    let hints: &[(&str, &str)] = if map {
        &[("Drag/arrows/WASD", "pan"), ("Wheel/+/-", "zoom"), ("Click", "buy or assign"), ("Tab", "list"), ("R", "refocus")]
    } else {
        &[("Wheel/arrows", "scroll"), ("Click", "buy or assign"), ("Tab", "map"), ("R", "reincarnate"), ("PgUp/PgDn", "page"), ("Home", "top")]
    };
    let gap = if w >= 100 { 4 } else { 2 };
    let mut x = 2;
    for &(key, hint) in hints {
        if x + (key.len() + hint.len()) as i32 + 1 > w { break; }
        x += screen.draw_text(x, y, key, POWDER, None, ATTR_BOLD, key.len()) as i32 + 1;
        x += screen.draw_text(x, y, hint, THEME.text, None, 0, hint.len()) as i32 + gap;
    }
}

fn render_constellation_map(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    tree: &HeavenlyTree,
    area: PanelRect,
) {
    let upgrades = &tree.ids[..tree.len];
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

    // 0. REAL wispy nebula rings around constellation origin (0, 0) (`main.js:15209-15232`)
    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    if has_px && g.prefs.fancy {
        let (ox, oy) = to_screen(0.0, 0.0);
        let aspect = screen.cell_aspect();
        let s1_w = (51.0 + 12.75 * (g.t as f64 * 0.007).sin()) * cam.zoom;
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
        let s2_w = (51.0 + 12.75 * (g.t as f64 * 0.0037).sin()) * cam.zoom;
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

    // Sort just the visible text anchors by row/column, without a heap workspace.
    let mut stars = [(0, 0, 0); UPGRADES.len()];
    let mut count = 0;
    // 1. Parent-child prerequisite lines (`main.js:4347-4361`: only open & 1-hop ghosted links)
    for &uid in upgrades {
        if !tree.on_map(uid) {
            continue;
        }
        let u = &UPGRADES[uid];
        let open = tree.open[uid];
        let st = &g.upgrades[uid];
        let (p1x, p1y) = to_screen(u.pos_x, u.pos_y);
        if minimal && area.contains(p1x, p1y) {
            stars[count] = (p1y, p1x, uid);
            count += 1;
        }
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
                if pst.bought && st.bought { THEME.border_gold } else if pst.bought { THEME.border_bright } else { THEME.border }
            } else if st.bought && pst.bought {
                0x8c7028
            } else if open && pst.bought {
                lerp_color(0x397494, 0xffec99, 0.52 + (g.t as f64 * 0.1).sin() * 0.32)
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
                    open && pst.bought && !st.bought,
                );
            } else {
                draw_line_bresenham(screen, p1x, p1y, p2x, p2y, line_col);
            }
        }
    }

    if minimal {
        draw_star_labels(screen, state, g, tree, area, &mut stars[..count]);
        screen.pop_clip();
        return;
    }

    // 2. Heavenly upgrade star nodes (`main.js:4316-4340`)
    for &uid in upgrades {
        let u = &UPGRADES[uid];
        let st = &g.upgrades[uid];
        let avail = tree.open[uid];
        if !tree.on_map(uid) {
            continue;
        }
        let (sx, sy) = to_screen(u.pos_x, u.pos_y);
        if sx < x + 1 || sx >= x + w - 2 || sy < y || sy >= y + h {
            continue;
        }
        let can_afford = avail && g.upgrade_can_buy(uid);
        let large = avail && cam.zoom >= 0.85;
        let aspect = screen.cell_aspect();
        let (ring_w, ring_h) = if has_px {
            let base_w = (3.4 / aspect).clamp(4.5, 9.5);
            let rw = (base_w * cam.zoom.clamp(0.45, 1.35)).max(2.6);
            (rw, (rw * aspect).max(1.3))
        } else {
            (0.0, 0.0)
        };
        let (nw, nh) = if has_px {
            (
                ring_w.round().max(2.0) as i32,
                ring_h.round().max(1.0) as i32,
            )
        } else if large {
            crate_size(screen)
        } else {
            ((1.0 / aspect).round().clamp(1.0, 4.0) as i32, 1)
        };
        let nx = sx - nw / 2;
        let ny = sy - nh / 2;
        let hover = !state.ascend_panning
            && mouse.y >= ny && mouse.y < ny + nh
            && mouse.x >= nx && mouse.x < nx + nw;

        let (glyph, fg, bg) = if st.bought {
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

        if has_px && avail {
            // Decorative `scale(1.3)` outer ring behind `Legacy` (`main.js:4316`)
            if u.name == "Legacy" {
                let ow = ring_w * 1.3;
                let oh = ring_h * 1.3;
                screen.draw_tex_rect(
                    sprites,
                    "ascendSlot.png",
                    0.0,
                    0.0,
                    88.0,
                    88.0,
                    sx as f64 - ow * 0.5,
                    sy as f64 - oh * 0.5,
                    ow,
                    oh,
                    &BlitOpts { alpha_scale: 0.55, ..Default::default() },
                );
            }
            // REAL `ascendSlot.png` (264x88 = 3x 88x88 celestial circular rings):
            // x=0 bought gold/silver ring, x=88 bright hover ring, x=176 available bronze ring!
            let slot_sx = if hover {
                88.0
            } else if st.bought {
                0.0
            } else {
                176.0
            };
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
        } else if avail {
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
            // Ghosted 1-hop preview node (`main.js:4337`, `style.css:2380`): `opacity: 0.2`
            let rw = ring_w * 0.85;
            let rh = ring_h * 0.85;
            screen.draw_tex_rect(
                sprites,
                "ascendSlot.png",
                176.0,
                0.0,
                88.0,
                88.0,
                sx as f64 - rw * 0.5,
                sy as f64 - rh * 0.5,
                rw,
                rh,
                &BlitOpts { alpha_scale: 0.22, ..Default::default() },
            );
            let iw = rw * 0.56;
            let ih = rh * 0.56;
            if let Some(sp) = sprites.get_icon(u.icon, iw, ih) {
                screen.blit_sprite(
                    &sp,
                    sx as f64 - iw * 0.5,
                    sy as f64 - ih * 0.5,
                    &BlitOpts { alpha_scale: 0.24, ..Default::default() },
                );
            }
            continue;
        } else {
            if hover {
                screen.draw_plate((sx - 1) as f64, sy as f64, 3, bg, 0.85);
            }
            screen.draw_overlay_text(sx as f64, sy as f64, glyph, fg, 1, 1.0);
        }

        if avail && (hover || cam.zoom >= 2.0 || u.name == "Legacy") {
            let full_name = node_display_label(g, uid);
            let label = truncate_text(&full_name, 20);
            let lw = label.chars().count() as i32;
            let lx = if nx + nw + lw <= x + w {
                nx + nw
            } else {
                (nx - lw).max(x + 1)
            };
            if hover {
                screen.draw_plate(lx as f64, sy as f64, lw.max(0) as usize, 0x081020, 0.78);
            }
            screen.draw_overlay_text(
                lx as f64,
                sy as f64,
                &label,
                if hover { THEME.text_bright } else { fg },
                20,
                1.0,
            );
        }

        let mut nhit = HitRegion::new(format!("heavenlyNode-{uid}"), nx, ny, nw, nh, 52);
        nhit.on_click = Some(HitAction::AscendClickNode(uid));
        nhit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(nhit);
    }

    screen.pop_clip();
}

fn draw_star_labels(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    tree: &HeavenlyTree,
    area: PanelRect,
    stars: &mut [(i32, i32, usize)],
) {
    // Each label can extend towards the previous label's edge or the next
    // anchor. Keeping a one-cell gutter prevents a label stealing another hit.
    stars.sort_unstable();
    let mut row = -1;
    let mut start = area.x;
    for (i, &(sy, sx, uid)) in stars.iter().enumerate() {
        if sy != row {
            row = sy;
            start = area.x;
        }
        let end = match stars.get(i + 1) {
            Some(&(next_y, next_x, _)) if next_y == sy => next_x - 1,
            _ => area.x + area.w,
        };
        let left = (sx - start).max(0);
        let right = (end - sx - 1).max(0);
        let owned = g.upgrades[uid].bought;
        let open = tree.open[uid];
        let (mark, _, color) = node_badge(owned, open && !owned && g.upgrade_can_buy(uid), open);
        let name = UPGRADES[uid].name;
        let mut parts = if let Some(slot) = name.strip_prefix("Permanent upgrade slot ") {
            match assigned_upgrade(g, uid) {
                Some(id) => [slot, ": ", UPGRADES[id].name],
                None => ["Slot ", slot, ""],
            }
        } else {
            [name, "", ""]
        };
        let room = left.max(right) - 1;
        if name.len() as i32 > room {
            if let Some(subject) = name.strip_prefix("Unshackled ") {
                parts = ["U: ", subject, ""];
            }
        }
        // Upgrade names are single-cell text. Stream the parts (including
        // permanent slot assignments) rather than formatting every map label.
        let chars = parts.into_iter().flat_map(str::chars);
        let len = chars.clone().count() as i32;
        let shown = if room >= len.min(5) { room.min(len) } else { 0 };
        let on_left = left > shown && (right <= shown || sx < area.x + area.w / 2);
        let span = if shown == 0 { 0 } else { shown + 1 };
        let lx = sx - if on_left { span } else { 0 };
        let rx = lx + span;
        let hit_x = lx - i32::from(lx > start);
        let hit_end = rx + 1 + i32::from(rx + 1 < end);
        let hover = !state.ascend_panning && state.mouse.y == sy && (hit_x..hit_end).contains(&state.mouse.x);
        let bg = if hover { THEME.bg_active } else if open { THEME.bg_panel_alt } else { THEME.bg_panel };
        let fg = if hover { THEME.text_bright } else if open { THEME.text } else { THEME.text_muted };
        screen.fill_rect(hit_x, sy, hit_end - hit_x, 1, ' ', fg, Some(bg), 0);
        screen.set_cell(sx, sy, mark, color, None, ATTR_BOLD);
        let text_x = if on_left { lx } else { sx + 2 };
        for (offset, c) in chars.take(shown as usize).enumerate() {
            let ch = if shown < len && offset as i32 == shown - 1 { '…' } else { c };
            screen.set_cell(text_x + offset as i32, sy, ch, fg, None, if hover || open { ATTR_BOLD } else { 0 });
        }
        let mut hit = HitRegion::new(format!("heavenlyNode-{uid}"), hit_x, sy, hit_end - hit_x, 1, 52);
        hit.on_click = Some(HitAction::AscendClickNode(uid));
        hit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(hit);
        start = hit_end + 1;
    }
}

fn render_heavenly_list(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    tree: &mut HeavenlyTree,
    area: PanelRect,
) {
    let (x, y, w, h) = (area.x, area.y, area.w, area.h);
    let cur_filter = state.ascend_list_filter.as_str();
    let mut fx = x + 2;
    let filters: [(&str, &str); 3] = [
        ("available", "Available"),
        ("owned", "Owned"),
        ("all", if w < 48 { "All" } else { "All Heavenly Upgrades" }),
    ];
    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    let header = if minimal { THEME.bg_panel_alt } else { 0x0d1629 };
    if has_px {
        screen.paint_rgba_surface(x, y, w, 1, "ascListHdr", &BlitOpts::default(), |_, _, _, _| [6, 12, 24, 175]);
    } else {
        screen.fill_rect(x, y, w, 1, ' ', THEME.text, Some(header), 0);
    }
    for (fid, flbl) in filters {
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

    // Reuse the snapshot for filtering; id is the original stable tie-breaker.
    let mut count = 0;
    for i in 0..tree.len {
        let id = tree.ids[i];
        let bought = g.upgrades[id].bought;
        let include = match cur_filter {
            "available" => !bought && tree.open[id],
            "owned" => bought,
            _ => true,
        };
        if include {
            tree.ids[count] = id;
            count += 1;
        }
    }
    let list = &mut tree.ids[..count];
    list.sort_unstable_by(|&a, &b| {
        g.upgrade_price(a)
            .partial_cmp(&g.upgrade_price(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(&b))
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

    if minimal && w >= 68 {
        let last = (cur_scroll + list_h).min(count);
        let range = format!("{}–{last} of {count}", cur_scroll + 1);
        screen.draw_right(fx, y, x + w - fx - 2, &range, POWDER, None, 0);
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
        let open = tree.open[uid];
        let can_buy = !st.bought && open && g.upgrade_can_buy(uid);
        let bg = if hover {
            THEME.bg_hover
        } else if minimal {
            if idx % 2 == 0 { THEME.bg_panel } else { THEME.bg_deep }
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
        let mut ihit = HitRegion::new(format!("ascListItem-{uid}"), x + 1, ry, list_w, 1, 52);
        ihit.on_click = Some(HitAction::AscendClickNode(uid));
        ihit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(ihit);

        if minimal {
            let (badge, status, color) = node_badge(st.bought, can_buy, open);
            let wide = list_w >= 84;
            let mut name_x = x + 5;
            screen.set_cell(x + 2, ry, badge, color, None, ATTR_BOLD);
            if wide {
                screen.draw_text(name_x, ry, status, color, None, ATTR_BOLD, 10);
                name_x += 13;
            }
            let mut right = x + list_w;
            if st.bought && u.name.starts_with("Permanent upgrade slot ") {
                let assigned = assigned_upgrade(g, uid).map_or("Empty", |id| UPGRADES[id].name);
                let hint = if list_w >= 60 { "(Click to set)" } else { "(Set)" };
                right -= hint.len() as i32;
                screen.draw_text(right, ry, hint, POWDER, None, 0, hint.len());
                let room = (right - name_x - 3 - (u.name.len() as i32).min(list_w / 2)).max(0);
                let slot_w = (assigned.chars().count() as i32).min(room);
                right -= slot_w + 1;
                screen.draw_text(right, ry, assigned, BRASS, None, ATTR_BOLD, slot_w as usize);
            } else if !st.bought {
                let price = fmt(g, g.upgrade_price(uid), 0);
                let price_color = if can_buy { MINT } else if open { CORAL } else { THEME.text_muted };
                right -= 2;
                screen.draw_text(right, ry, "HC", THEME.text_muted, None, 0, 2);
                right -= 1 + price.len() as i32;
                screen.draw_text(right, ry, &price, price_color, None, ATTR_BOLD, price.len());
            } else if !wide {
                right -= status.len() as i32;
                screen.draw_text(right, ry, status, color, None, ATTR_BOLD, status.len());
            }
            let ink = if hover { THEME.text_bright } else if open { THEME.text } else { THEME.text_muted };
            screen.draw_text(name_x, ry, u.name, ink, None, if can_buy || hover { ATTR_BOLD } else { 0 }, (right - name_x - 1).max(0) as usize);
            continue;
        }

        let (badge, fg) = if st.bought {
            ("*", THEME.gold)
        } else if can_buy {
            ("♦", THEME.heavenly)
        } else if open {
            ("○", THEME.text)
        } else {
            ("x", THEME.text_dim)
        };
        let price_str = if st.bought {
            if u.name.starts_with("Permanent upgrade slot") {
                let assigned = assigned_upgrade(g, uid).map_or("Empty", |id| UPGRADES[id].name);
                format!("OWNED: {} (Click to set)", truncate_text(assigned, (list_w - 48).max(5) as usize))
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
            (list_w - price_str.len() as i32 - 4).max(1) as usize,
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
    }

    if list.len() > list_h {
        screen.draw_scrollbar(x + w - 1, list_y, list_h as i32, cur_scroll, list.len(), list_h);
    }
}
