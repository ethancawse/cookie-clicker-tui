//! Floating objects, notifications, dialogs and tooltips.

use std::sync::Arc;

use cookie_engine::data::{
    Pool, ALL_BGS, ALL_MILKS, BUILDINGS, DRAGON_AURAS, GIFT_BOX_DESIGNS, GOLDEN_COOKIE_CHOICES,
    JUKEBOX_SOUNDS, TIERS, UPGRADES,
};
use cookie_engine::state::{achiev_id_by_name, now_ms, Shimmer};
use cookie_engine::GameState;

use crate::tui::richtext::{draw_rich_lines, parse_rich_html, strip_html, RichLine, RichSpan};
use crate::tui::screen::{
    display_width, truncate_text, wrap_text_lines, BlitOpts, HitAction, HitRegion, ScreenBuffer,
    TooltipSource, WheelAction, ATTR_BOLD, ATTR_ITALIC, THEME,
};
use crate::tui::sprites::{Sprite, SpriteAtlas, YOU_GENE_LENS};
use cookie_engine::loc::LANGS;
use crate::ui::helpers::{ASCENSION_MODES, MUSIC_TRACKS};
use crate::ui::menu_style::{
    button, caption, dialog_framed, hairline, input_well, label_left, over, section, ButtonOpts,
    MENU,
};
use crate::ui::minimal::{BRASS, SKY};
use crate::ui::right_panel::draw_price;
use crate::ui::state::{PanelRect, UiState};

/* ============================================================================
   1. SHIMMERS (Golden Cookies, Wrath Cookies, Reindeer, Cookie Storm)
   ============================================================================ */

// Keep labels clickable when multiple drops land together or a popup floats past.
fn free_overlay_row(screen: &ScreenBuffer, x: i32, y: i32, w: i32, h: i32) -> i32 {
    let end = screen.height as i32 - h;
    (y..end).chain(2..y).find(|&row| {
        !screen.hits.regions.iter().rev().any(|r| {
            row <= r.y && r.y < row + h && x < r.x + r.w && r.x < x + w
                && matches!(r.on_click, Some(HitAction::ClickShimmer(_)))
        })
    }).unwrap_or(y)
}

fn shimmer_hit(s: &Shimmer, x: i32, y: i32, w: i32, h: i32) -> HitRegion {
    let mut hit = HitRegion::new(format!("shimmer-{}", s.id), x, y, w, h, 93);
    hit.on_click = Some(HitAction::ClickShimmer(s.id));
    hit.tooltip = Some(shimmer_tooltip(s));
    hit
}

pub(crate) fn shimmer_tooltip(s: &Shimmer) -> TooltipSource {
    TooltipSource::Static(if s.kind == "reindeer" {
        "<div class=\"name\">Reindeer!</div><div class=\"line\"></div>Click fast to catch this festive reindeer!".to_string()
    } else if s.wrath {
        "<div class=\"name\">Wrath Cookie</div><div class=\"line\"></div><span class=\"red\">Click at your own risk... or reward!</span>".to_string()
    } else {
        "<div class=\"name\">Golden Cookie!</div><div class=\"line\"></div><span class=\"green\">Click before it vanishes!</span>".to_string()
    })
}

pub fn render_shimmers(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::shimmers::render(screen, state, g, sprites, &v);
    }
    if g.shimmers.is_empty() {
        return;
    }
    let w = screen.width as f64;
    let h = screen.height as f64;
    let win_w = g.window_w.max(300.0);
    let win_h = g.window_h.max(200.0);
    let steps = if screen.pixels.is_some() { 4.0 } else { 1.0 };
    let aspect = screen.cell_aspect();

    for s in &g.shimmers {
        let is_reindeer = s.kind == "reindeer";
        let is_wrath = !is_reindeer && s.wrath;
        let is_storm = !is_reindeer && s.force == "cookie storm drop";

        let label = if is_reindeer {
            "[Reindeer]"
        } else if is_storm {
            "[Storm]"
        } else if is_wrath {
            "[Wrath Cookie]"
        } else {
            "[Golden Cookie]"
        };
        let sp_w = if screen.minimal {
            label.len() as f64
        } else if is_reindeer {
            9.0
        } else if is_storm {
            6.0
        } else {
            8.0
        };
        // `frostedReindeer.png` is 167x212 (`main.js:5753-5755`), golden/seasonal cookies are 96x96.
        let img_ratio = if is_reindeer { 212.0 / 167.0 } else { 1.0 };
        let sp_h = if screen.minimal { 1.0 } else { sp_w * img_ratio * aspect };
        let dur_frames = (s.dur * g.fps).max(1.0);
        let alpha = if is_reindeer {
            let r_curve = (1.0 - ((s.life / dur_frames) * 2.0 - 1.0).powi(12)).clamp(0.0, 1.0);
            if (s.life - dur_frames).abs() < 2.0 {
                s.opacity.clamp(0.0, 1.0)
            } else {
                (s.opacity * r_curve.max(0.25)).clamp(0.0, 1.0)
            }
        } else {
            s.opacity.clamp(0.0, 1.0)
        };
        if alpha < screen.min_sprite_opacity() {
            continue;
        }
        let (mut sx, mut sy) = if is_reindeer {
            // REAL `main.js:5775`: reindeer leaps in from off-left (`-sp_w`) and ALL THE WAY OFF
            // the right edge (`w`) before despawning!
            let progress = if s.dur > 0.0 {
                1.0 - (s.life / dur_frames).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let bounce_amp = (h * 0.18).clamp(2.0, 5.5);
            let bounce = (s.life * 0.1).sin().abs() * bounce_amp;
            (
                -sp_w * 0.85 + progress * (w + sp_w * 0.85),
                (s.y / win_h) * (h - sp_h - 3.0) - bounce + 2.0,
            )
        } else {
            (
                ((s.x / win_w) * (w - sp_w - 2.0)).round() + 1.0,
                ((s.y / win_h) * (h - sp_h - 3.0)).round() + 2.0,
            )
        };
        if !is_reindeer {
            sx = sx.clamp(1.0, (w - sp_w - 1.0).max(1.0));
        }
        sy = sy.clamp(1.0, (h - sp_h - 1.0).max(1.0));

        if screen.minimal {
            let x = sx.round() as i32;
            let width = label.len() as i32;
            if is_reindeer && (x + width <= 0 || x >= screen.width as i32) {
                continue;
            }
            let clamped_x = x.clamp(0, (screen.width as i32 - 1).max(0));
            let vis_w = (x + width).min(screen.width as i32) - clamped_x;
            if vis_w <= 0 {
                continue;
            }
            let y = free_overlay_row(screen, clamped_x, sy.round() as i32, vis_w, 1);
            let accent = if is_wrath { THEME.red } else if is_reindeer { THEME.cyan } else { THEME.gold };
            let (fg, bg) = if over(state, clamped_x, y, vis_w, 1) { (accent, THEME.bg_hover) } else { (THEME.bg_deep, accent) };
            let skip = (clamped_x - x).max(0) as usize;
            let visible_lbl: String = label.chars().skip(skip).take(vis_w as usize).collect();
            screen.draw_text(clamped_x, y, &visible_lbl, fg, Some(bg), ATTR_BOLD, vis_w as usize);
            screen.add_hit(shimmer_hit(s, clamped_x, y, vis_w, 1));
            continue;
        }

        let curve = (1.0 - ((s.life / dur_frames) * 2.0 - 1.0).abs().powi(4)).clamp(0.0, 1.0);
        let anim_curve = curve.max(alpha);
        let sid = s.id as f64;
        let gt = g.t as f64;
        let (scale, angle) = if is_reindeer {
            // REAL `main.js:5775`: `rotate(sin(life*0.2+0.3)*10 deg) scale(sizeMult*(1+sin(id*0.53)*0.1))`
            let sc = if g.prefs.fancy {
                s.size_mult.max(0.5) * (1.0 + (sid * 0.53).sin() * 0.1)
            } else {
                s.size_mult.max(0.5)
            };
            let ang = ((s.life * 0.2 + 0.3).sin() * 10.0).to_radians();
            (sc, ang)
        } else if g.prefs.fancy {
            // REAL `main.js:5389`: exact golden/wrath cookie pulse scale & rotation
            let deg = (sid * 0.69).sin() * 24.0
                + (gt * (0.35 + (sid * 0.97).sin() * 0.15) + sid).sin()
                    * (3.0 + (sid * 0.36).sin() * 2.0);
            let pulse = 1.0
                + (0.06 + (sid * 0.41).sin() * 0.05)
                    * (gt * (0.25 + (sid * 0.73).sin() * 0.15) + sid).sin();
            let sc = s.size_mult.max(0.25)
                * (1.0 + (sid * 0.53).sin() * 0.2)
                * anim_curve.max(0.35)
                * pulse;
            (sc, deg.to_radians())
        } else {
            (s.size_mult.max(0.25) * anim_curve.max(0.35), 0.0)
        };
        let size = if is_reindeer {
            ((sp_w * scale).min(w - 2.0).max(2.0) * steps).round() / steps
        } else {
            ((sp_w * scale).min(w - 2.0).min((h - 3.0) / aspect) * steps).round() / steps
        };

        let (file, ax, ay, aw, ah): (&str, usize, usize, usize, usize) = if is_reindeer {
            ("frostedReindeer.png", 0, 0, 0, 0)
        } else if g.season == "easter" {
            ("bunnies.png", (s.id as usize % 4) * 96, if is_wrath { 96 } else { 0 }, 96, 96)
        } else if g.season == "valentines" {
            ("hearts.png", (s.id as usize % 8) * 96, 0, 96, 96)
        } else if g.season == "fools" {
            (if is_wrath { "wrathContract.png" } else { "contract.png" }, 0, 0, 0, 0)
        } else if g.season == "halloween" && is_wrath {
            ("spookyCookie.png", 0, 0, 0, 0)
        } else {
            (if is_wrath { "wrathCookie.png" } else { "goldCookie.png" }, 0, 0, 0, 0)
        };

        if size <= 0.0 {
            continue;
        }
        let height = size * img_ratio * aspect;
        let dx = if is_reindeer {
            sx
        } else {
            (sx + (sp_w - size) / 2.0).clamp(0.0, (w - size).max(0.0))
        };
        let dy = (sy + (sp_h - height) / 2.0).clamp(0.0, (h - height).max(0.0));
        if dx + size <= 0.0 || dx >= w {
            continue;
        }
        // Include partially covered cells at both edges, including half-row starts.
        let (cw, ch) = screen.pixels.as_ref().map_or((1, 2), |p| (p.cw, p.ch));
        let bounds = |origin: f64, span: f64, unit: usize, max_cells: i32| {
            let start = (origin * unit as f64).round() as i32;
            let length = span * unit as f64;
            let length = if screen.pixels.is_some() { length.round() } else { length.ceil() };
            let first = start.div_euclid(unit as i32).max(0);
            let end = ((start + (length as i32).max(1) + unit as i32 - 1).div_euclid(unit as i32)).min(max_cells);
            (first, (end - first).max(0))
        };
        let (hx, hit_w) = bounds(dx, size, cw, screen.width as i32);
        let (hy, hit_h) = bounds(dy, height, ch, screen.height as i32);
        if hit_w <= 0 || hit_h <= 0 {
            continue;
        }
        let hover = over(state, hx, hy, hit_w, hit_h);
        if let Some(sp) = sprites.get_rotated_sprite(file, ax, ay, aw, ah, size, height, angle) {
            screen.blit_sprite(
                &sp, dx, dy,
                &BlitOpts {
                    alpha_scale: alpha,
                    brightness: if hover { 1.25 } else { 1.0 },
                    keep_text: true,
                    ..Default::default()
                },
            );
        } else {
            let label = if is_reindeer { "REINDEER" } else if is_wrath { "WRATH" } else { "GOLDEN" };
            screen.draw_overlay_text(dx, dy, label, if is_wrath { MENU.red } else { THEME.gold }, hit_w as usize, alpha);
        }
        screen.add_hit(shimmer_hit(s, hx, hy, hit_w, hit_h));
    }
}

/* ============================================================================
   1B. FLOATING GAME POPUPS
   ============================================================================ */

pub fn render_popups(screen: &mut ScreenBuffer, state: &UiState, g: &GameState) {
    if state.popups.is_empty() {
        return;
    }
    let w = screen.width as i32;
    let h = screen.height as i32;
    if w < 12 || h < 6 {
        return;
    }
    let win_w = g.window_w.max(300.0);
    let win_h = g.window_h.max(200.0);
    let now = now_ms();
    let has_px = screen.pixels.is_some();

    let start = state.popups.len().saturating_sub(6);
    for p in &state.popups[start..] {
        let age = (now - p.created_at_ms) / p.ttl_ms.max(1.0);
        if age >= 1.0 || age < 0.0 {
            continue;
        }
        let lines = parse_rich_html(&p.text, (w - 6).clamp(8, 44) as usize);
        if lines.is_empty() {
            continue;
        }
        let mut content_w = 12usize;
        for ln in &lines {
            if let RichLine::Spans(sps) = ln {
                let lw: usize = sps.iter().map(|s| display_width(&s.text)).sum();
                content_w = content_w.max(lw);
            }
        }
        let box_w = (content_w as i32 + 4).clamp(6, (w - 4).max(6)).min(w);
        let max_lines = lines.len().min(4);
        let box_h = (max_lines as i32 + 2).min(h);

        let base_x = match p.term_x {
            Some(tx) => tx - box_w / 2,
            None if p.x != 0.0 => ((p.x / win_w) * w as f64 - box_w as f64 / 2.0).round() as i32,
            None => (w - box_w) / 2,
        };
        let base_y = match p.term_y {
            Some(ty) => ty - box_h / 2,
            None if p.y != 0.0 => ((p.y / win_h) * h as f64 - box_h as f64 / 2.0).round() as i32,
            None => (h as f64 * 0.35).floor() as i32,
        };

        let float_rise = if has_px { age * 4.0 } else { (age * 4.0).round() };
        let px = base_x.clamp(1, (w - box_w - 1).max(1)) as f64;
        let py = (base_y as f64 - float_rise).clamp(1.0, (h - box_h - 1).max(1) as f64);
        let opacity = ((1.0 - age) / 0.28).clamp(0.0, 1.0);
        if opacity < screen.min_sprite_opacity() {
            continue;
        }
        let text_y = if screen.minimal {
            let x = px as i32 + 1;
            let y = free_overlay_row(screen, x, py as i32 + 1, (box_w - 2).max(1), max_lines as i32);
            screen.fill_rect(x, y, (box_w - 2).max(1), max_lines as i32, ' ', THEME.text, Some(THEME.bg_deep), 0);
            y as f64
        } else {
            // REAL `.particle.title` (`style.css:1286-1292`): soft dark translucent pill behind floating text
            if has_px {
                screen.draw_plate(px + 0.5, py + 0.5, (box_w - 1).max(1) as usize, 0x000000, opacity * 0.52);
                if max_lines > 1 {
                    for r in 1..max_lines {
                        screen.draw_plate(
                            px + 0.5,
                            py + 0.5 + r as f64,
                            (box_w - 1).max(1) as usize,
                            0x000000,
                            opacity * 0.45,
                        );
                    }
                }
            }
            py + 1.0
        };
        let plain_lower = strip_html(&p.text).to_lowercase();
        let negative = ["ruin", "clot", "backfire", "lost", "cursed"]
            .iter()
            .any(|k| plain_lower.contains(k));
        for (r, ln) in lines.iter().take(max_lines).enumerate() {
            if let RichLine::Spans(sps) = ln {
                let flat: String = sps.iter().map(|s| s.text.as_str()).collect();
                let fg = if r > 0 {
                    THEME.text_bright
                } else if negative {
                    MENU.red
                } else {
                    0xffffff
                };
                let scale = if r == 0 { 1.05 } else { 0.80 };
                let serif = has_px && !screen.minimal && r == 0 && !g.prefs.monospace;
                caption(
                    screen,
                    px + 2.0,
                    text_y + r as f64,
                    (box_w - 4).max(1) as f64,
                    flat.trim(),
                    fg,
                    scale,
                    opacity,
                    serif,
                );
            }
        }
    }
}

/* ============================================================================
   2. CHOICE SELECTOR & FULL JUKEBOX
   ============================================================================ */

pub fn choice_selector_items(g: &GameState, uid: usize) -> Vec<(i32, String)> {
    let uname = UPGRADES.get(uid).map(|u| u.name).unwrap_or("");
    match uname {
        "Milk selector" => {
            // `main.js:10706`: plain milks (type 0) up to the achievement
            // rank, then the fanciful ones (type 1: unranked past Plain milk)
            // with "Fanciful dairy selection", ordered by type.
            let fanciful = |idx: usize, m: &cookie_engine::data::MilkDef| idx > 1 && m.rank == 0;
            let has_fancy = g.has("Fanciful dairy selection");
            let mut out = vec![(0, "Automatic".to_string())];
            for pass in [false, true] {
                for (idx, m) in ALL_MILKS.iter().enumerate().skip(1) {
                    if fanciful(idx, m) != pass || (pass && !has_fancy) {
                        continue;
                    }
                    if (m.rank as f64) <= g.milk_progress.floor() {
                        out.push((idx as i32, m.name.to_string()));
                    }
                }
            }
            out
        }
        "Background selector" => {
            // `main.js:10920`: the later wallpapers need
            // "Distinguished wallpaper assortment".
            let has_more = g.has("Distinguished wallpaper assortment");
            let mut out = vec![(0, "Automatic".to_string())];
            for (idx, b) in ALL_BGS.iter().enumerate().skip(1) {
                if b.order < 4.9 || has_more {
                    out.push((idx as i32, b.name.to_string()));
                }
            }
            out
        }
        "Golden cookie sound selector" => vec![
            (0, "No sound".to_string()),
            (1, "Chime".to_string()),
            (2, "Fortune".to_string()),
            (3, "Cymbal".to_string()),
            (4, "Squeak".to_string()),
        ],
        _ => Vec::new(),
    }
}

fn render_jukebox_overlay(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(16, 60).min(sw);
    let box_h = (sh - 4).clamp(9, 21).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Jukebox", "choiceSelClose", Some(HitAction::CloseChoiceSelector), 89);
    let mut bg_hit = HitRegion::new("choiceSelBg", bx, by, box_w, box_h, 87);
    bg_hit.barrier = true;
    bg_hit.on_click = Some(HitAction::Noop);
    screen.add_hit(bg_hit);

    let mut ry = by + 2;
    let (_, track_name) = MUSIC_TRACKS[g.jukebox.on_track];
    let icon_w = if !screen.minimal && box_w >= 26 {
        if let Some(sp) = sprites.get_icon([31, 12], 4.0, 2.0) {
            screen.blit_sprite(&sp, (bx + 2) as f64, ry as f64, &BlitOpts::default());
            5
        } else {
            0
        }
    } else {
        0
    };
    let music_hdr = format!("Music: {track_name} (C418)");
    if has_px {
        label_left(
            screen,
            (bx + 2 + icon_w) as f64,
            ry as f64,
            (box_w - 4 - icon_w).max(6) as f64,
            &music_hdr,
            THEME.cyan,
            0.92,
            1.0,
            false,
            true,
        );
    } else {
        screen.draw_text(
            bx + 2 + icon_w,
            ry,
            &music_hdr,
            THEME.cyan,
            None,
            ATTR_BOLD,
            (box_w - 4 - icon_w).max(6) as usize,
        );
    }
    ry += 1;

    let jb = &g.jukebox;
    let m_btns: Vec<(&str, String, bool, i32, HitAction)> = vec![
        ("jbTrackPrev", "< Track".into(), false, THEME.text_bright, HitAction::JukeboxTrackDelta(-1)),
        (
            "jbTrackPlay",
            if state.jukebox_paused { "Play" } else { "Pause" }.into(),
            false,
            if state.jukebox_paused { THEME.green } else { THEME.amber },
            HitAction::JukeboxTogglePause,
        ),
        ("jbTrackNext", "Track >".into(), false, THEME.text_bright, HitAction::JukeboxTrackDelta(1)),
        (
            "jbTrackAuto",
            format!("Auto: {}", if jb.track_auto { "ON" } else { "OFF" }),
            jb.track_auto,
            if jb.track_auto { THEME.green } else { THEME.text_muted },
            HitAction::JukeboxToggleAuto,
        ),
        (
            "jbTrackLoop",
            format!("Loop: {}", if jb.track_looped { "ON" } else { "OFF" }),
            jb.track_looped,
            if jb.track_looped { THEME.gold } else { THEME.text_muted },
            HitAction::JukeboxToggleLoop,
        ),
    ];
    let mut mx = bx + 2 + icon_w;
    for (id, lbl, active, fg, act) in m_btns {
        let bw = lbl.len() as i32 + 1;
        if mx + bw > bx + box_w - 2 {
            break;
        }
        button(
            screen,
            state,
            mx,
            ry,
            bw,
            &lbl,
            ButtonOpts {
                id: id.into(),
                z: 89,
                active,
                fg: Some(fg),
                on_click: Some(act),
                ..Default::default()
            },
        );
        mx += bw + 1;
    }
    ry += 2;

    let sounds = JUKEBOX_SOUNDS;
    let cur_snd_idx = (jb.on_sound as usize).min(sounds.len().saturating_sub(1));
    let cur_snd_name = sounds.get(cur_snd_idx).copied().unwrap_or("tick");
    if has_px {
        hairline(screen, bx + 2, ry - 1, (box_w - 4).max(1));
    } else {
        screen.draw_h_line(bx + 2, ry - 1, (box_w - 4).max(1), THEME.border, None, '─');
    }
    let sfx_hdr = format!("SFX ({}/{}): {cur_snd_name}.mp3", cur_snd_idx + 1, sounds.len());
    if has_px {
        label_left(
            screen,
            (bx + 2) as f64,
            ry as f64,
            (box_w - 4).max(4) as f64,
            &sfx_hdr,
            MENU.gold,
            0.90,
            1.0,
            false,
            true,
        );
    } else {
        screen.draw_text(
            bx + 2,
            ry,
            &sfx_hdr,
            THEME.gold,
            None,
            ATTR_BOLD,
            (box_w - 4).max(4) as usize,
        );
    }
    ry += 1;

    let s_btns = [
        ("jbSfxPrev", "< Prev", THEME.text_bright, HitAction::JukeboxSetSound(cur_snd_idx as i32 - 1)),
        ("jbSfxPlay", "Play SFX", THEME.green, HitAction::JukeboxSetSound(cur_snd_idx as i32)),
        ("jbSfxNext", "Next >", THEME.text_bright, HitAction::JukeboxSetSound(cur_snd_idx as i32 + 1)),
        ("jbSfxRand", "Random", THEME.cyan, HitAction::JukeboxRandomSound),
    ];
    let mut sx = bx + 2;
    for (id, lbl, fg, act) in s_btns {
        let bw = lbl.len() as i32 + 2;
        if sx + bw > bx + box_w - 2 {
            break;
        }
        button(
            screen,
            state,
            sx,
            ry,
            bw,
            lbl,
            ButtonOpts {
                id: id.into(),
                z: 89,
                fg: Some(fg),
                on_click: Some(act),
                ..Default::default()
            },
        );
        sx += bw + 1;
    }
    ry += 2;

    let list_h = (by + box_h - 1 - ry).max(1) as usize;
    let max_scroll = sounds.len().saturating_sub(list_h);
    let cur_scroll = state.scroll_get("jukebox").min(max_scroll);
    state.scroll_set("jukebox", cur_scroll);

    let mut jscroll = HitRegion::new("jukeboxScroll", bx + 1, ry, (box_w - 2).max(1), list_h as i32, 88);
    jscroll.on_wheel = Some(WheelAction::Scroll {
        key: "jukebox".into(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(jscroll);

    let mouse = state.mouse;
    let list_w = if sounds.len() > list_h { (box_w - 5).max(4) } else { (box_w - 4).max(4) };
    for i in 0..list_h {
        let idx = cur_scroll + i;
        if idx >= sounds.len() {
            break;
        }
        let s_name = sounds[idx];
        let row_y = ry + i as i32;
        let is_sel = idx == cur_snd_idx;
        let hover = mouse.y == row_y && mouse.x >= bx + 2 && mouse.x < bx + 2 + list_w;
        let bg = if is_sel {
            THEME.bg_active
        } else if hover {
            THEME.bg_hover
        } else {
            THEME.bg_panel
        };
        if has_px {
            let (tag, rgba) = if is_sel {
                ("jbSel", [54, 42, 22, 180])
            } else if hover {
                ("jbHov", [40, 34, 28, 160])
            } else {
                ("jbRow", [10, 10, 10, 110])
            };
            screen.paint_rgba_surface(bx + 2, row_y, list_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
            label_left(
                screen,
                (bx + 3) as f64,
                row_y as f64,
                (list_w - 2).max(1) as f64,
                &format!("{}{:>2}. {s_name}.mp3", if is_sel { "* " } else { "  " }, idx + 1),
                if is_sel { MENU.gold } else { 0xffffff },
                0.85,
                1.0,
                false,
                is_sel,
            );
        } else {
            screen.fill_rect(bx + 2, row_y, list_w, 1, ' ', THEME.text, Some(bg), 0);
            screen.draw_text(
                bx + 3,
                row_y,
                &format!("{}{:>2}. {s_name}.mp3", if is_sel { "♪ " } else { "  " }, idx + 1),
                if is_sel { THEME.gold } else { THEME.text_bright },
                Some(bg),
                if is_sel { ATTR_BOLD } else { 0 },
                (list_w - 2).max(1) as usize,
            );
        }
        let mut rhit = HitRegion::new(format!("jbSfxRow-{idx}"), bx + 2, row_y, list_w, 1, 89);
        rhit.on_click = Some(HitAction::JukeboxSetSound(idx as i32));
        screen.add_hit(rhit);
    }
    if sounds.len() > list_h {
        screen.draw_scrollbar(bx + box_w - 2, ry, list_h as i32, cur_scroll, sounds.len(), list_h);
    }
}

pub fn render_choice_selector(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::selectors::render(screen, state, g, sprites, &v);
    }
    if g.choice_selector_on < 0 {
        return;
    }
    let uid = g.choice_selector_on as usize;
    let Some(upg) = UPGRADES.get(uid) else {
        return;
    };
    if upg.name == "Jukebox" {
        render_jukebox_overlay(screen, state, g, sprites);
        return;
    }

    let choices = choice_selector_items(g, uid);
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(14, 52).min(sw);
    let max_list_h = (sh - 10).clamp(2, 14) as usize;
    let box_h = (sh - 4).max(4).min(if choices.is_empty() {
        7
    } else {
        choices.len().min(max_list_h) as i32 + 4
    }).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, upg.name, "choiceSelClose", Some(HitAction::CloseChoiceSelector), 89);
    let mut bg_hit = HitRegion::new("choiceSelBg", bx, by, box_w, box_h, 87);
    bg_hit.barrier = true;
    bg_hit.on_click = Some(HitAction::Noop);
    screen.add_hit(bg_hit);

    let list_y = by + 2;
    let list_h = (box_h - 3).max(1) as usize;
    let max_scroll = choices.len().saturating_sub(list_h);
    let cur_scroll = state.scroll_get("choiceSel").min(max_scroll);
    state.scroll_set("choiceSel", cur_scroll);

    let mut cscroll = HitRegion::new("choiceSelScroll", bx + 1, list_y, (box_w - 2).max(1), list_h as i32, 88);
    cscroll.on_wheel = Some(WheelAction::Scroll {
        key: "choiceSel".into(),
        step: 1,
        max: max_scroll,
    });
    screen.add_hit(cscroll);

    let mouse = state.mouse;
    let has_sb = choices.len() > list_h;
    let row_w = if has_sb { (box_w - 5).max(4) } else { (box_w - 4).max(4) };
    for i in 0..list_h {
        let idx = cur_scroll + i;
        if idx >= choices.len() {
            break;
        }
        let (cid, cname) = &choices[idx];
        let ry = list_y + i as i32;
        let is_sel = *cid == g.choice_selector_selected;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + 2 + row_w;
        let bg = if is_sel {
            THEME.bg_active
        } else if hover {
            THEME.bg_hover
        } else {
            THEME.bg_panel
        };
        if has_px {
            let (tag, rgba) = if is_sel {
                ("chSel", [54, 42, 22, 180])
            } else if hover {
                ("chHov", [40, 34, 28, 160])
            } else {
                ("chRow", [10, 10, 10, 110])
            };
            screen.paint_rgba_surface(bx + 2, ry, row_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
            let icon = match upg.name {
                "Milk selector" => ALL_MILKS.get(*cid as usize).map(|m| m.icon),
                "Background selector" => ALL_BGS.get(*cid as usize).map(|b| b.icon),
                "Golden cookie sound selector" => Some(match *cid {
                    1 => [22, 6],
                    2 => [27, 6],
                    3 => [9, 10],
                    4 => [8, 10],
                    _ => [0, 7],
                }),
                _ => None,
            };
            let mut text_x = bx + 3;
            let mut text_w = (row_w - 2).max(1);
            if let Some(ic) = icon {
                if row_w >= 10 {
                    if let Some(sp) = sprites.get_icon(ic, 2.0, 1.0) {
                        screen.blit_sprite(&sp, (bx + 2) as f64, ry as f64, &BlitOpts::default());
                        text_x = bx + 5;
                        text_w = (row_w - 4).max(1);
                    }
                }
            }
            label_left(
                screen,
                text_x as f64,
                ry as f64,
                text_w as f64,
                &format!("{}{cname}", if is_sel { "* " } else { "" }),
                if is_sel { MENU.gold } else { 0xffffff },
                0.88,
                1.0,
                false,
                is_sel,
            );
        } else {
            screen.fill_rect(bx + 2, ry, row_w, 1, ' ', THEME.text, Some(bg), 0);
            screen.draw_text(
                bx + 3,
                ry,
                &format!("{}{cname}", if is_sel { "* " } else { "  " }),
                if is_sel { THEME.gold } else { THEME.text_bright },
                Some(bg),
                if is_sel { ATTR_BOLD } else { 0 },
                (row_w - 2).max(1) as usize,
            );
        }
        let mut rhit = HitRegion::new(format!("choicePick-{cid}"), bx + 2, ry, row_w, 1, 89);
        rhit.on_click = Some(HitAction::ChoicePick(uid, *cid));
        screen.add_hit(rhit);
    }
    if has_sb {
        screen.draw_scrollbar(bx + box_w - 2, list_y, list_h as i32, cur_scroll, choices.len(), list_h);
    }
}

/* ============================================================================
   3. NOTIFICATIONS (Game.Notes toast stack)
   ============================================================================ */

pub fn render_notifications(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::notes::render(screen, state, g, sprites, &v);
    }
    if g.notes.is_empty() {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    if sw < 14 || sh < 8 {
        return;
    }
    let mouse = state.mouse;
    let has_px = screen.pixels.is_some();

    let toast_w = ((sw as f64 * 0.42).floor() as i32)
        .clamp(24, 54)
        .min((sw - 2).max(10))
        .min(sw);
    let tx = (sw - toast_w) / 2;
    let mut ty = (sh - 2).max(1);

    if g.notes.len() > 1 {
        let lbl = format!(" Close all ({}) ", g.notes.len());
        let cw = (lbl.len() as i32).min(toast_w);
        let cx = tx + (toast_w - cw) / 2;
        button(
            screen,
            state,
            cx,
            ty,
            cw,
            &lbl,
            ButtonOpts {
                id: "closeAllNotes".into(),
                z: 92,
                fg: Some(THEME.text_muted),
                on_click: Some(HitAction::CloseAllNotes),
                ..Default::default()
            },
        );
        ty -= 1;
    }

    for n in g.notes.iter().take(4) {
        // REAL `main.js:6243-6259` + `prefs.notifs` (fast notes): fade out over last 10 ticks
        let opacity = if (n.quick > 0.0 || g.prefs.notifs) && n.life < 10.0 {
            (n.life / 10.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if opacity < screen.min_sprite_opacity() {
            continue;
        }
        let title = strip_html(&n.title);
        let desc: String = strip_html(&n.desc).split_whitespace().collect::<Vec<_>>().join(" ");
        let sp = if screen.minimal { None } else { sprites.get_icon(n.pic, 4.0, 2.0) };
        let text_x = tx + if sp.is_some() { 7 } else { 2 };
        let text_w = (tx + toast_w - 2 - text_x).max(6) as usize;
        let parsed: Vec<String> = parse_rich_html(&n.desc, text_w)
            .into_iter()
            .filter_map(|rl| match rl {
                RichLine::Spans(sps) => Some(sps.into_iter().map(|s| s.text).collect::<String>().trim().to_string()),
                RichLine::Divider => None,
            })
            .collect();
        let mut body: Vec<String> = parsed.iter().take(2).cloned().collect();
        if parsed.len() > 2 && body.len() == 2 {
            body[1] = truncate_text(&format!("{} ...", body[1].trim_end()), text_w);
        }
        let box_h = if screen.minimal { 1 + body.len() as i32 } else { 4 };
        ty -= box_h;
        if ty < 3 {
            break;
        }

        let hover = mouse.x >= tx && mouse.x < tx + toast_w && mouse.y >= ty && mouse.y < ty + box_h;
        let toast_bg = match (screen.minimal, hover) {
            (true, true) => THEME.bg_hover,
            (true, false) => THEME.bg_panel_alt,
            (false, true) => 0x3a2b1f,
            (false, false) => 0x221913,
        };
        let border_col = if hover { THEME.gold } else if screen.minimal { THEME.border_bright } else { 0xc28a44 };
        if !screen.minimal && has_px {
            // REAL `#notes .note.framed` (`style.css:2852-2900`): `darkNoise.jpg` + `shadedBordersSoft.png` + `frameBorder.png`
            screen.draw_framed_box(sprites, tx, ty, toast_w, box_h);
            if hover {
                screen.paint_rgba_surface(tx, ty, toast_w, box_h, "noteHov", &BlitOpts::default(), |_, _, _, _| [255, 232, 185, 28]);
            }
        } else if screen.minimal {
            screen.fill_rect(tx, ty, toast_w, box_h, ' ', THEME.text, Some(toast_bg), 0);
            screen.draw_v_line(tx, ty, box_h, BRASS, None, '▌');
        } else {
            screen.draw_box(tx, ty, toast_w, box_h, border_col, toast_bg, false, None, MENU.gold);
        }

        if let Some(sp) = sp {
            screen.blit_sprite(
                &sp,
                tx as f64 + if has_px { 1.5 } else { 2.0 },
                (ty + 1) as f64,
                &BlitOpts {
                    alpha_scale: opacity,
                    brightness: if hover { 1.15 } else { 1.0 },
                    ..Default::default()
                },
            );
        }

        if !screen.minimal && has_px {
            let title_room = text_w.saturating_sub(3).max(4) as f64;
            if body.is_empty() {
                // `.note.nodesc h3 { text-align: center; }` (`style.css:2897-2900`)
                caption(
                    screen,
                    text_x as f64,
                    ty as f64 + 1.5,
                    title_room,
                    &title,
                    0xffffff,
                    0.95,
                    opacity,
                    false,
                );
            } else {
                let first = ty as f64 + if body.len() > 1 { 0.45 } else { 0.72 };
                label_left(
                    screen,
                    text_x as f64,
                    first,
                    title_room,
                    &title,
                    MENU.gold,
                    0.92,
                    opacity,
                    false,
                    true,
                );
                if body.len() == 1 {
                    hairline(screen, text_x, ty + 1, text_w.min((toast_w - 4).max(1) as usize) as i32);
                }
                for (k, line) in body.iter().enumerate() {
                    label_left(
                        screen,
                        text_x as f64,
                        first + 1.1 + k as f64 * 0.95,
                        text_w as f64,
                        line,
                        if k > 0 { 0x999999 } else { MENU.ink },
                        0.78,
                        opacity * 0.85,
                        false,
                        false,
                    );
                }
            }
        } else {
            let inset = if screen.minimal { 2 } else { 3 };
            let fg = if screen.minimal { BRASS } else { MENU.gold };
            if !screen.minimal { screen.set_cell(tx + 2, ty, ' ', fg, Some(toast_bg), 0); }
            let used = screen.draw_text(tx + inset, ty, &title, fg, Some(toast_bg), ATTR_BOLD, (toast_w - inset - 5).max(0) as usize);
            if !screen.minimal { screen.set_cell(tx + inset + used as i32, ty, ' ', fg, Some(toast_bg), 0); }
            for (k, line) in body.iter().enumerate() {
                screen.draw_overlay_text(
                    text_x as f64,
                    (ty + 1 + k as i32) as f64,
                    line,
                    if screen.minimal { THEME.text } else if k > 0 { MENU.ink } else { 0xffffff },
                    text_w,
                    opacity,
                );
            }
        }

        let close_x = tx + toast_w - 4;
        let hot = mouse.y == ty && mouse.x >= close_x && mouse.x < close_x + 3;
        if !screen.minimal && has_px {
            caption(screen, close_x as f64, ty as f64 + 0.28, 3.0, "x", if hot { 0xffffff } else { 0xcccccc }, 1.0, opacity, false);
        } else {
            let close = if screen.minimal { "[x]" } else { " x " };
            screen.draw_text(close_x, ty, close, if screen.minimal && hot { THEME.text } else { MENU.red }, Some(toast_bg), ATTR_BOLD, 3);
        }
        let mut chit = HitRegion::new(format!("closeNote-{}", n.id), close_x, ty, 3, 1, 92);
        chit.on_click = Some(HitAction::CloseNote(n.id));
        screen.add_hit(chit);

        let tip_src = if let Some(ref ts) = n.tooltip {
            if let Some(id_str) = ts.strip_prefix("achiev:") {
                if let Ok(aid) = id_str.parse::<usize>() {
                    TooltipSource::Achiev(aid)
                } else {
                    TooltipSource::Static(ts.clone())
                }
            } else {
                TooltipSource::Static(ts.clone())
            }
        } else if let Some(aid) = achiev_id_by_name(&desc) {
            TooltipSource::Achiev(aid)
        } else {
            TooltipSource::Static(format!(
                "<div class=\"name\">{}</div><div class=\"line\"></div>{}",
                if title.is_empty() { "Notification" } else { &title },
                n.desc
            ))
        };

        let mut bhit = HitRegion::new(format!("noteBox-{}", n.id), tx, ty, toast_w, box_h, 90);
        bhit.barrier = true;
        bhit.on_click = Some(HitAction::CloseNote(n.id));
        bhit.tooltip = Some(tip_src);
        screen.add_hit(bhit);
        if screen.minimal { ty -= 1; }
    }
}

/* ============================================================================
   4. OPEN SESAME DEBUG PANEL
   ============================================================================ */

pub fn render_sesame_panel(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::panels::sesame(screen, state, g, sprites, &v);
    }
    if !g.sesame || !state.show_sesame {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let w = 60.min((sw - 4).max(16)).min(sw);
    let h = 22.min((sh - 4).max(8)).min(sh);
    let (x, y) = (2.min((sw - w).max(0)), 2.min((sh - h).max(0)));
    let has_px = !screen.minimal && screen.pixels.is_some();

    let bg = if screen.minimal { THEME.bg_panel } else { THEME.bg_modal };
    if has_px {
        dialog_framed(screen, sprites, state, x, y, w, h, "Open Sesame (Dev Tools)", "sesameClose", Some(HitAction::SesameClose), 96);
        if w >= 24 {
            if let Some(sp) = sprites.get_icon([10, 6], 2.0, 1.0) {
                screen.blit_sprite(&sp, (x + 1) as f64, y as f64 + 0.5, &BlitOpts::default());
            }
        }
    } else {
        screen.draw_box(x, y, w, h, THEME.pink, bg, !screen.minimal, Some("Open Sesame (Dev Tools)"), THEME.pink);
        button(
            screen,
            state,
            x + w - 4,
            y,
            3,
            "x",
            ButtonOpts {
                id: "sesameClose".into(),
                z: 96,
                fg: Some(THEME.red),
                on_click: Some(HitAction::SesameClose),
                ..Default::default()
            },
        );
    }
    let mut bg_hit = HitRegion::new("sesameBg", x, y, w, h, 94);
    bg_hit.barrier = true;
    bg_hit.on_click = Some(HitAction::Noop);
    screen.add_hit(bg_hit);

    let tab = state.sesame_tab.as_str();
    let tab_y = if has_px { y + 2 } else { y + 1 };
    let t1_w = 15.min((w - 4).max(4));
    button(
        screen,
        state,
        x + 2,
        tab_y,
        t1_w,
        "General Tools",
        ButtonOpts {
            id: "sesameTab-general".into(),
            z: 96,
            active: tab == "general",
            fg: Some(if tab == "general" { THEME.gold } else { THEME.text_muted }),
            on_click: Some(HitAction::SesameTab("general".into())),
            ..Default::default()
        },
    );
    if x + 18 + 8 <= x + w - 2 {
        button(
            screen,
            state,
            x + 18,
            tab_y,
            20.min((w - 20).max(6)),
            "Golden Cookie FX",
            ButtonOpts {
                id: "sesameTab-golden".into(),
                z: 96,
                active: tab == "golden",
                fg: Some(if tab == "golden" { THEME.gold } else { THEME.text_muted }),
                on_click: Some(HitAction::SesameTab("golden".into())),
                ..Default::default()
            },
        );
    }

    let actions = sesame_actions(tab);

    let mut ay = tab_y + 2;
    if has_px {
        hairline(screen, x + 2, tab_y + 1, (w - 4).max(1));
    }
    let mut ax = x + 2;
    for (i, (lbl, act_key)) in actions.into_iter().enumerate() {
        let bw = (lbl.len() as i32 + 2).min((w - 4).max(4));
        if ax + bw > x + w - 2 {
            ax = x + 2;
            ay += 1;
        }
        if ay >= y + h - 1 {
            break;
        }
        let is_danger = lbl == "Wipe" || lbl == "Ruin The Fun";
        button(
            screen,
            state,
            ax,
            ay,
            bw,
            &lbl,
            ButtonOpts {
                id: format!("sesameAct-{tab}-{i}"),
                z: 96,
                danger: is_danger,
                primary: !is_danger && has_px,
                fg: if has_px {
                    None
                } else {
                    Some(if is_danger { THEME.red } else { THEME.gold })
                },
                on_click: Some(HitAction::SesameAction(act_key)),
                ..Default::default()
            },
        );
        ax += bw + 1;
    }
}

/// The dev panel's buttons for `tab`: (label, `SesameAction` key).
pub(crate) fn sesame_actions(tab: &str) -> Vec<(String, String)> {
    let mut actions: Vec<(String, String)> = Vec::new();
    if tab == "golden" {
        actions.push(("Golden Cookie".into(), "gc".into()));
        actions.push(("Wrath Cookie".into(), "wrath".into()));
        actions.push(("Spawn Reindeer".into(), "reindeer".into()));
        actions.push(("Spawn Wrinkler".into(), "wrinkler".into()));
        actions.push(("Pop Wrinklers".into(), "popWrinklers".into()));
        for &(label, force) in GOLDEN_COOKIE_CHOICES {
            actions.push((label.to_string(), format!("force:{force}")));
        }
    } else {
        for &(lbl, key) in &[
            ("Ascend", "ascend"),
            ("x10", "x10"),
            ("/10", "d10"),
            ("x1k", "x1000"),
            ("/1k", "d1000"),
            ("Buy 100 all", "buy100"),
            ("Sell 100 all", "sell100"),
            ("+10 lumps", "lumps10"),
            ("+1k lumps", "lumps1k"),
            ("Reset levels", "resetLevels"),
            ("HC x1k", "hc1k"),
            ("Ruin The Fun", "ruin"),
            ("All debugs", "allDebugs"),
            ("No upgrades", "noUpgrades"),
            ("All upgrades", "allUpgrades"),
            ("No achievs", "noAchievs"),
            ("All achievs", "allAchievs"),
            ("Reset specials", "resetSpecials"),
            ("Max specials", "maxSpecials"),
            ("Reset refills", "resetRefills"),
            ("Re-seed", "reseed"),
            ("Max heralds", "maxHeralds"),
            ("Minigames Lv10", "mgLv10"),
            ("Wipe", "wipe"),
        ] {
            actions.push((lbl.to_string(), key.to_string()));
        }
    }
    actions
}

/* ============================================================================
   4B. SLEEP MODE OVERLAY
   ============================================================================ */

pub fn render_sleep_overlay(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::panels::sleep(screen, state, g, sprites, &v);
    }
    if !g.timedout {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("sleepBackdrop", 0, 0, sw, sh, 97);
    back.on_click = Some(HitAction::ResumeSleep);
    screen.add_hit(back);

    let box_w = (sw - 4).clamp(14, 58).min(sw);
    let box_h = 9.min((sh - 2).max(6)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Sleep Mode", "", None, 98);

    let msg = match (screen.minimal, g.has("Twin Gates of Transcendence")) {
        (true, true) => "Sleeping. Your bakery is earning offline CpS.",
        (true, false) => "Sleeping to save resources while inactive.",
        (false, true) => "Cookie Clicker is in sleep mode and generating offline CpS.",
        (false, false) => "Cookie Clicker is in sleep mode to save resources while inactive.",
    };
    let text_w = (box_w - 4).max(6);
    let lines = wrap_text_lines(msg, text_w as usize, 2);
    for (i, line) in lines.iter().enumerate() {
        if has_px {
            caption(screen, (bx + 2) as f64, (by + 2 + i as i32) as f64, text_w as f64, line, MENU.ink, 0.90, 1.0, false);
        } else {
            screen.draw_centered(bx + 2, by + 2 + i as i32, text_w, line, THEME.text_bright, None, 0);
        }
    }
    let hint_y = (by + 4).min(by + box_h - 3);
    if hint_y > by + 2 {
        let hint = "Click below or press Space / Enter to resume.";
        if has_px {
            caption(screen, (bx + 2) as f64, hint_y as f64, text_w as f64, hint, MENU.muted, 0.82, 0.9, false);
        } else {
            screen.draw_centered(bx + 2, hint_y, text_w, hint, THEME.text_muted, None, ATTR_ITALIC);
        }
    }
    let btn_w = 16.min(text_w);
    let btn_x = bx + (box_w - btn_w) / 2;
    button(
        screen,
        state,
        btn_x,
        by + box_h - 2,
        btn_w,
        "Resume Bakery",
        ButtonOpts {
            id: "sleepResumeBtn".into(),
            z: 98,
            primary: has_px,
            fg: if has_px { None } else { Some(THEME.green) },
            on_click: Some(HitAction::ResumeSleep),
            ..Default::default()
        },
    );
}

/* ============================================================================
   5. ALL 22+ COOKIE CLICKER PROMPTS
   ============================================================================ */

pub fn draw_text_input_box(
    screen: &mut ScreenBuffer,
    x: i32,
    y: i32,
    w: i32,
    value: &str,
    cursor: usize,
    placeholder: &str,
    focused: bool,
) {
    if w < 3 {
        return;
    }
    let has_px = !screen.minimal && screen.pixels.is_some();
    let bg = match (screen.minimal, focused) {
        (true, true) => THEME.bg_hover,
        (true, false) => THEME.bg_deep,
        (false, true) => 0x181512,
        (false, false) => MENU.well,
    };
    let text_bg = if has_px {
        None
    } else {
        Some(bg)
    };
    if has_px {
        input_well(screen, x, y, w, focused);
    } else {
        screen.fill_rect(x, y, w, 1, ' ', THEME.text_bright, Some(bg), 0);
    }
    let inner_w = (w - 2).max(1) as usize;
    let chars: Vec<char> = value.chars().collect();
    let cur = cursor.min(chars.len());
    let offset = if chars.len() > inner_w.saturating_sub(1) {
        cur.saturating_sub(inner_w.saturating_sub(2))
    } else {
        0
    };
    let display: String = chars.iter().skip(offset).take(inner_w).collect();
    if value.is_empty() && !placeholder.is_empty() {
        let fg = if screen.minimal { THEME.text_muted } else { MENU.muted };
        screen.draw_text(x + 1, y, placeholder, fg, text_bg, ATTR_ITALIC, inner_w);
    } else {
        screen.draw_text(x + 1, y, &display, THEME.text_bright, text_bg, 0, inner_w);
    }
    if focused {
        let rel = cur.saturating_sub(offset).min(inner_w.saturating_sub(1));
        let cx = x + 1 + rel as i32;
        let ch_at = chars.get(cur).copied().unwrap_or(' ');
        screen.set_cell(cx, y, ch_at, MENU.well, Some(THEME.gold), ATTR_BOLD);
    }
}

pub fn sync_prompt_input_state(state: &mut UiState, g: &mut GameState) {
    let Some(ref prompt) = g.active_prompt else {
        return;
    };
    let key = prompt.serial.to_string();
    if state.prompt_input.key == key {
        return;
    }
    let mut initial = String::new();
    let mut editable = false;
    let mut amount = String::new();

    match prompt.id.as_str() {
        "NameBakery" => {
            initial = g.bakery_name.clone();
            editable = true;
        }
        "ImportSave" | "GiftRedeem" | "YouImport" => {
            editable = true;
        }
        "ExportSave" => {
            initial = g.write_save(1);
        }
        "YouExport" => {
            initial = g.you_customizer.save();
        }
        "GiftSend" => {
            amount = "100".to_string();
            initial = amount.clone();
            editable = true;
        }
        "GiftSendReady" => {
            initial = prompt.raw_content.clone();
        }
        _ => {}
    }
    let cur = initial.chars().count();
    state.prompt_input = crate::ui::state::PromptInputState {
        key,
        value: initial,
        cursor: cur,
        editable,
        scroll: 0,
        error: String::new(),
        field: 0,
        amount,
        message: String::new(),
        box_idx: 0,
    };
}

pub fn render_game_prompt(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &mut GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::prompts::render(screen, state, g, sprites, &v);
    }
    if !g.prompt_on {
        return;
    }
    let Some(prompt) = g.active_prompt.clone() else {
        return;
    };
    sync_prompt_input_state(state, g);

    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("promptBackdrop", 0, 0, sw, sh, 98);
    back.on_click = Some(HitAction::Noop);
    back.barrier = true;
    screen.add_hit(back);

    match prompt.id.as_str() {
        "PickPermaUpgrade" => return render_pick_perma_prompt(screen, state, g, sprites, &prompt),
        "PickDragonAura" => return render_pick_dragon_aura_prompt(screen, state, g, sprites, &prompt),
        "PickChallengeMode" => return render_pick_challenge_prompt(screen, state, g, sprites),
        "ChangeLanguage" => return render_change_lang_prompt(screen, state, sprites, &prompt),
        "CustomizeYou" => return render_customize_you_prompt(screen, state, g, sprites),
        "GiftSend" => return render_gift_send_prompt(screen, state, sprites),
        "GiftSendReady" => return render_gift_send_ready_prompt(screen, state, sprites),
        "GiftRedeem" => return render_gift_redeem_prompt(screen, state, g, sprites),
        "ModData" => return render_mod_data_prompt(screen, state, g, sprites),
        _ => {}
    }

    // Standard / Input Prompts
    let min_w = if screen.minimal && prompt.id == "ImportSave" { 54 } else { 44 };
    let box_w = ((sw as f64 * 0.62).floor() as i32).clamp(min_w, 68).min((sw - 2).max(12)).min(sw.max(4));
    let inner_w = (box_w - 4).max(6) as usize;
    let mut parsed_lines = parse_rich_html(&prompt.raw_content, inner_w);
    if !prompt.raw_content.to_lowercase().contains("<h") {
        let lbl = if prompt.id == "SpendLump" {
            "Spend sugar lumps"
        } else {
            "Confirm"
        };
        parsed_lines.insert(
            0,
            RichLine::Spans(vec![RichSpan {
                text: lbl.to_string(),
                fg: THEME.gold,
                attr: ATTR_BOLD,
            }]),
        );
    }
    let title_line = match parsed_lines.first() {
        Some(RichLine::Spans(sps)) => sps.iter().map(|s| s.text.as_str()).collect::<String>().trim().to_string(),
        _ => if prompt.id.is_empty() { "Prompt".to_string() } else { prompt.id.clone() },
    };
    let body_lines: Vec<RichLine> = parsed_lines.into_iter().skip(1).collect();

    let has_px = !screen.minimal && screen.pixels.is_some();
    let gene_export = prompt.id == "YouExport";
    let has_input = state.prompt_input.editable || gene_export || prompt.id == "ExportSave";
    let extra_input_h = if has_input { 4 } else { 0 };
    let max_body_h = (body_lines.len() as i32).min((sh - 12 - extra_input_h).max(2)).max(2);
    let box_h = (max_body_h + extra_input_h + 6).min((sh - 2).max(6)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;

    dialog_framed(
        screen,
        sprites,
        state,
        bx,
        by,
        box_w,
        box_h,
        &title_line,
        "promptCloseX",
        if prompt.no_close { None } else { Some(HitAction::ClosePrompt) },
        101,
    );

    let mut cy = by + 2;
    let max_body_scroll = body_lines.len().saturating_sub(max_body_h as usize);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max_body_scroll);
    if max_body_scroll > 0 {
        let mut pscroll = HitRegion::new("promptScroll", bx, by, box_w, box_h, 100);
        pscroll.on_wheel = Some(WheelAction::Scroll {
            key: "__prompt__".into(),
            step: 1,
            max: max_body_scroll,
        });
        screen.add_hit(pscroll);
    }
    if has_px {
        for r in 0..max_body_h {
            let idx = state.prompt_input.scroll + r as usize;
            if idx >= body_lines.len() {
                break;
            }
            let ry = cy + r;
            match &body_lines[idx] {
                RichLine::Divider => hairline(screen, bx + 2, ry, inner_w as i32),
                RichLine::Spans(sps) => {
                    let recolored: Vec<RichSpan> = sps
                        .iter()
                        .map(|sp| RichSpan {
                            text: sp.text.clone(),
                            fg: if (sp.attr & ATTR_ITALIC) != 0 {
                                MENU.muted
                            } else if sp.fg == THEME.text {
                                MENU.ink
                            } else {
                                sp.fg
                            },
                            attr: sp.attr,
                        })
                        .collect();
                    let one = RichLine::Spans(recolored);
                    draw_rich_lines(screen, std::slice::from_ref(&one), bx + 2, ry, inner_w as i32, 1, None, 0);
                }
            }
        }
    } else {
        draw_rich_lines(
            screen,
            &body_lines,
            bx + 2,
            cy,
            inner_w as i32,
            max_body_h,
            None,
            state.prompt_input.scroll,
        );
    }
    cy += max_body_h + 1;

    match prompt.id.as_str() {
        "NameBakery" => {
            draw_text_input_box(
                screen,
                bx + 2,
                cy,
                inner_w as i32,
                &state.prompt_input.value,
                state.prompt_input.cursor,
                "Type bakery name...",
                true,
            );
        }
        "ExportSave" => {
            let preview: String = state.prompt_input.value.chars().take(inner_w * 2).collect();
            if has_px {
                input_well(screen, bx + 2, cy, inner_w as i32, false);
                screen.draw_text(bx + 3, cy, &truncate_text(&preview, inner_w.saturating_sub(2)), THEME.cyan, None, 0, inner_w.saturating_sub(2));
            } else {
                screen.draw_text(bx + 2, cy, &truncate_text(&preview, inner_w), THEME.cyan, Some(0x081018), 0, inner_w);
            }
            cy += 1;
            let copy_w = 20.min(inner_w as i32);
            button(
                screen,
                state,
                bx + 2,
                cy,
                copy_w,
                "Copy to Clipboard",
                ButtonOpts {
                    id: "exportCopyClip".into(),
                    z: 101,
                    fg: Some(THEME.green),
                    on_click: Some(HitAction::ExportCopyClip),
                    ..Default::default()
                },
            );
            if inner_w as i32 >= 38 {
                button(
                    screen,
                    state,
                    bx + 23,
                    cy,
                    16,
                    "Save to File...",
                    ButtonOpts {
                        id: "exportSaveFile".into(),
                        z: 101,
                        fg: Some(THEME.cyan),
                        on_click: Some(HitAction::ExportSaveFile),
                        ..Default::default()
                    },
                );
            }
        }
        "ImportSave" => {
            draw_text_input_box(
                screen,
                bx + 2,
                cy,
                inner_w as i32,
                &state.prompt_input.value,
                state.prompt_input.cursor,
                "Paste save code (Ctrl+V) or click buttons below...",
                true,
            );
            cy += 1;
            if !state.prompt_input.error.is_empty() {
                screen.draw_text(bx + 2, cy, &state.prompt_input.error, THEME.red, None, ATTR_BOLD, inner_w);
            }
            cy += 1;
            let mut ix = bx + 2;
            let b1_w = 19.min(inner_w as i32);
            button(
                screen,
                state,
                ix,
                cy,
                b1_w,
                "Paste Clipboard",
                ButtonOpts {
                    id: "importPasteClip".into(),
                    z: 101,
                    fg: Some(THEME.cyan),
                    on_click: Some(HitAction::ImportPasteClip),
                    ..Default::default()
                },
            );
            ix += b1_w + 1;
            if ix + 15 <= bx + box_w - 2 {
                button(
                    screen,
                    state,
                    ix,
                    cy,
                    15,
                    "Load File...",
                    ButtonOpts {
                        id: "importLoadFile".into(),
                        z: 101,
                        fg: Some(THEME.gold),
                        on_click: Some(HitAction::ImportLoadFile),
                        ..Default::default()
                    },
                );
                ix += 16;
            }
            if state.has_steam_save && ix + 13 <= bx + box_w - 2 {
                button(
                    screen,
                    state,
                    ix,
                    cy,
                    13,
                    "Steam Save",
                    ButtonOpts {
                        id: "importSteamBtn".into(),
                        z: 101,
                        fg: Some(THEME.amber),
                        on_click: Some(HitAction::ImportSteamFromPrompt),
                        ..Default::default()
                    },
                );
            }
        }
        "YouExport" => {
            if has_px {
                input_well(screen, bx + 2, cy, inner_w as i32, false);
                screen.draw_text(bx + 3, cy, &state.prompt_input.value, THEME.cyan, None, 0, inner_w.saturating_sub(2));
            } else {
                screen.draw_text(bx + 2, cy, &state.prompt_input.value, THEME.cyan, None, 0, inner_w);
            }
            button(
                screen,
                state,
                bx + 2,
                cy + 1,
                15.min(inner_w as i32),
                "Copy genes",
                ButtonOpts {
                    id: "copyGenes".into(),
                    z: 101,
                    on_click: Some(HitAction::YouCopyGenes),
                    ..Default::default()
                },
            );
        }
        _ if has_input => {
            if !state.prompt_input.error.is_empty() {
                screen.draw_text(bx + 2, cy + 1, &state.prompt_input.error, THEME.red, None, 0, inner_w);
            }
            draw_text_input_box(
                screen,
                bx + 2,
                cy,
                inner_w as i32,
                &state.prompt_input.value,
                state.prompt_input.cursor,
                "Type here...",
                true,
            );
        }
        _ => {}
    }

    // Bottom Prompt Option Buttons
    let btn_y = by + box_h - 2;
    let mut opt_buttons: Vec<(String, i32, i32, HitAction)> = match prompt.id.as_str() {
        "TuiQuit" => vec![
            ("Cancel".into(), 12, THEME.text_muted, HitAction::ClosePrompt),
            ("Save and quit".into(), 18, THEME.gold, HitAction::SaveAndQuit),
        ],
        "NameBakery" => vec![
            ("Confirm".into(), 11, THEME.green, HitAction::NameBakeryConfirm),
            ("Random".into(), 10, THEME.cyan, HitAction::NameBakeryRandom),
            ("Cancel".into(), 10, THEME.text_muted, HitAction::ClosePrompt),
        ],
        "ImportSave" => vec![
            ("Load Save".into(), 13, THEME.green, HitAction::ImportSaveSubmit),
            ("Cancel".into(), 10, THEME.text_muted, HitAction::ClosePrompt),
        ],
        "Ascend" => vec![
            ("* Ascend!".into(), 13, THEME.heavenly, HitAction::AscendConfirm),
            ("Cancel".into(), 10, THEME.text_muted, HitAction::ClosePrompt),
        ],
        "UpdateProgress" => Vec::new(),
        _ => {
            let mut v = Vec::new();
            for (i, opt) in prompt.options.iter().enumerate() {
                let lbl = strip_html(&opt.label);
                let label = if lbl.is_empty() { "OK".to_string() } else { lbl };
                let bw = (label.len() as i32 + 4).max(8);
                v.push((
                    label,
                    bw,
                    if i == 0 { THEME.green } else { THEME.text },
                    HitAction::PromptOption(i),
                ));
            }
            if v.is_empty() {
                v.push(("OK".into(), 8, THEME.green, HitAction::ClosePrompt));
            }
            v
        }
    };

    let focus_idx = g.prompt_option_focus.min(opt_buttons.len().saturating_sub(1));
    let limit = ((box_w - 3) / opt_buttons.len().max(1) as i32 - 1).max(6);
    for b in &mut opt_buttons {
        b.1 = b.1.min(limit);
    }
    let total_w: i32 = opt_buttons.iter().map(|b| b.1 + 1).sum::<i32>() - 1;
    let mut ox = bx + ((box_w - total_w) / 2).max(2);
    for (i, (label, bw, fg, act)) in opt_buttons.iter().enumerate() {
        if ox + *bw > bx + box_w - 1 {
            break;
        }
        let is_focused = !state.prompt_input.editable && opt_buttons.len() > 1 && i == focus_idx;
        let shown = if is_focused {
            format!(">{label}<")
        } else {
            label.clone()
        };
        let is_ascend_primary = prompt.id == "Ascend" && i == 0 && has_px;
        button(
            screen,
            state,
            ox,
            btn_y,
            *bw,
            &shown,
            ButtonOpts {
                id: format!("promptBtn-{i}"),
                z: 101,
                active: is_focused,
                primary: is_ascend_primary,
                fg: if is_ascend_primary { None } else { Some(if is_focused { THEME.gold } else { *fg }) },
                on_click: Some(act.clone()),
                ..Default::default()
            },
        );
        ox += *bw + 1;
    }
}

fn render_gift_send_prompt(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(20, 60).min(sw);
    let narrow = box_w < 44;
    let box_h = (if narrow { 17 } else { 15 }).min((sh - 2).max(10)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Send a Gift (Wrapping Paper)", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    let p = &state.prompt_input;
    let amount_label = if screen.minimal || narrow {
        "Cookies (1-1000):"
    } else {
        "Cookies to wrap (1 - 1000): [Tab switches]"
    };
    let amt_w = if narrow { (box_w - 4).max(6) } else { 18.min((box_w - 4).max(6)) };
    screen.draw_text(bx + 2, by + 2, amount_label, if has_px { MENU.muted } else { THEME.text_muted }, None, 0, (box_w - 4).max(4) as usize);
    draw_text_input_box(screen, bx + 2, by + 3, amt_w, &p.amount, if p.field == 0 { p.cursor } else { 0 }, "1..1000", p.field == 0);
    let mut f0 = HitRegion::new("giftAmountFocus", bx + 2, by + 3, amt_w, 1, 101);
    f0.on_click = Some(HitAction::GiftSendField(0));
    screen.add_hit(f0);

    let (d_x, d_y) = if narrow { (bx + 2, by + 4) } else { (bx + 23, by + 2) };
    let designs = GIFT_BOX_DESIGNS;
    let design = p.box_idx % designs.len();
    screen.draw_text(
        d_x,
        d_y,
        &format!("Box design ({}/{}):", design + 1, designs.len()),
        if has_px { MENU.muted } else { THEME.text_muted },
        None,
        0,
        (bx + box_w - 2 - d_x).max(6) as usize,
    );
    if screen.minimal {
        screen.draw_text(d_x, d_y + 1, &format!("#{:02}", design + 1), THEME.gold, None, ATTR_BOLD, 4);
        if !narrow {
            screen.draw_text(bx + 2, by + 4, "Tab: switch fields", THEME.text_muted, None, 0, 20);
        }
    } else if let Some(sp) = sprites.get_icon(designs[design], 4.0, 2.0) {
        screen.blit_sprite(&sp, d_x as f64, (d_y + 1) as f64, &BlitOpts::default());
    }
    if d_x + 16 <= bx + box_w - 2 {
        button(screen, state, d_x + 5, d_y + 1, 5, " < ", ButtonOpts { id: "giftBoxPrev".into(), z: 101, on_click: Some(HitAction::GiftBoxStep(-1)), ..Default::default() });
        button(screen, state, d_x + 11, d_y + 1, 5, " > ", ButtonOpts { id: "giftBoxNext".into(), z: 101, on_click: Some(HitAction::GiftBoxStep(1)), ..Default::default() });
    }

    let msg_y = if narrow { by + 7 } else { by + 6 };
    if msg_y + 2 < by + box_h - 2 {
        screen.draw_text(bx + 2, msg_y, &format!("Optional message ({}/100 chars):", p.message.chars().count()), if has_px { MENU.muted } else { THEME.text_muted }, None, 0, (box_w - 4).max(4) as usize);
        draw_text_input_box(screen, bx + 2, msg_y + 1, (box_w - 4).max(4), &p.message, if p.field == 1 { p.cursor } else { 0 }, "Write a nice note...", p.field == 1);
        let mut f1 = HitRegion::new("giftMsgFocus", bx + 2, msg_y + 1, (box_w - 4).max(4), 1, 101);
        f1.on_click = Some(HitAction::GiftSendField(1));
        screen.add_hit(f1);
    }

    let info_y = (msg_y + 3).min(by + box_h - 3);
    if info_y > msg_y + 1 {
        if !p.error.is_empty() {
            screen.draw_text(bx + 2, info_y, &p.error, THEME.red, None, ATTR_BOLD, (box_w - 4).max(4) as usize);
        } else if screen.minimal {
            screen.draw_text(bx + 2, info_y, "Share a code. 1 gift per hour. Expires in 2 days.", THEME.text_muted, None, 0, (box_w - 4).max(4) as usize);
        } else {
            screen.draw_text(bx + 2, info_y, "Generates a shareable gift code (1 per hour; expires in 2 days).", MENU.muted, None, 0, (box_w - 4).max(4) as usize);
        }
    }

    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 14.min((box_w - 14).max(6)), "* Wrap Gift", ButtonOpts { id: "promptBtn-0".into(), z: 101, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::GiftSendWrap), ..Default::default() });
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_gift_send_ready_prompt(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 62).min(sw);
    let box_h = 11.min((sh - 2).max(8)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Gift Wrapped & Ready!", "promptCloseX", Some(HitAction::ClosePrompt), 101);
    if screen.minimal {
        screen.draw_text(bx + 2, by + 2, "Copy this gift code to share it:", THEME.text, None, ATTR_BOLD, (box_w - 4).max(4) as usize);
    } else if let Some(sp) = sprites.get_icon([34, 6], 4.0, 2.0) {
        screen.blit_sprite(&sp, (bx + 2) as f64, (by + 2) as f64, &BlitOpts::default());
    }
    if !screen.minimal {
        let msg = "Here's your gift code! Copy it to share:";
        if has_px {
            label_left(screen, (bx + 7) as f64, (by + 2) as f64 + 0.35, (box_w - 9).max(4) as f64, msg, 0xffffff, 0.90, 1.0, false, true);
        } else {
            screen.draw_text(bx + 7, by + 2, msg, THEME.text_bright, None, ATTR_BOLD, (box_w - 9).max(4) as usize);
        }
    }
    let mut code = state.prompt_input.value.as_str();
    let width = (box_w - 4).max(4) as usize;
    let start_row = if screen.minimal { 3 } else { 4 };
    let end_row = (box_h - 3).max(start_row);
    let bg = if screen.minimal { THEME.bg_deep } else { MENU.well };
    for row in start_row..=end_row {
        if has_px {
            input_well(screen, bx + 2, by + row, width as i32, false);
        }
        let chunk_chars = if row == end_row { code.chars().count() } else { width.saturating_sub(if has_px { 2 } else { 0 }) };
        let byte_end = code.char_indices().nth(chunk_chars).map(|(i, _)| i).unwrap_or(code.len());
        let piece = &code[..byte_end];
        screen.draw_text(
            bx + if has_px { 3 } else { 2 },
            by + row,
            piece,
            THEME.cyan,
            if has_px { None } else { Some(bg) },
            0,
            width.saturating_sub(if has_px { 2 } else { 0 }),
        );
        code = &code[byte_end..];
        if code.is_empty() {
            break;
        }
    }
    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 18.min((box_w - 13).max(6)), "Copy Gift Code", ButtonOpts { id: "giftCopyCode".into(), z: 101, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::GiftCopyCode), ..Default::default() });
    button(screen, state, bx + box_w - 10, btn_y, 8, "Done", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.gold), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_gift_redeem_prompt(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 60).min(sw);
    let box_h = 12.min((sh - 2).max(9)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Redeem a Gift", "promptCloseX", Some(HitAction::ClosePrompt), 101);
    let p = &state.prompt_input;
    let valid = !p.value.trim().is_empty() && g.decode_gift_code(&p.value).is_ok();
    let icon_off = if !screen.minimal && box_w >= 26 {
        if let Some(sp) = sprites.get_icon([34, 6], 4.0, 2.0) {
            screen.blit_sprite(&sp, (bx + 2) as f64, (by + 2) as f64, &BlitOpts::default());
            5
        } else {
            0
        }
    } else {
        0
    };
    let hint = if screen.minimal { "Paste a gift code with Ctrl+V or Paste Clipboard:" } else { "Paste a Cookie Clicker gift code (Ctrl+V or Paste):" };
    screen.draw_text(bx + 2 + icon_off, by + 2, hint, if has_px { MENU.muted } else { THEME.text_muted }, None, 0, (box_w - 4 - icon_off).max(4) as usize);
    let in_y = if icon_off > 0 { by + 4 } else { by + 3 };
    draw_text_input_box(screen, bx + 2, in_y, (box_w - 4).max(4), &p.value, p.cursor, "Paste gift code...", true);

    let msg_y = (in_y + 2).min(by + box_h - 4);
    if !p.error.is_empty() {
        screen.draw_text(bx + 2, msg_y, &p.error, THEME.red, None, ATTR_BOLD, (box_w - 4).max(4) as usize);
    } else if valid {
        screen.draw_text(bx + 2, msg_y, "Valid gift code! Click Redeem or press Enter.", THEME.green, None, ATTR_BOLD, (box_w - 4).max(4) as usize);
    } else {
        let fg = if screen.minimal { THEME.text_muted } else { MENU.muted };
        screen.draw_text(bx + 2, msg_y, "You can redeem one gift per hour.", fg, None, 0, (box_w - 4).max(4) as usize);
    }

    let paste_y = (msg_y + 1).min(by + box_h - 3);
    if paste_y > in_y {
        button(screen, state, bx + 2, paste_y, 19.min((box_w - 4).max(6)), "Paste Clipboard", ButtonOpts { id: "giftPasteClip".into(), z: 101, fg: Some(THEME.cyan), on_click: Some(HitAction::GiftRedeemPaste), ..Default::default() });
    }
    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 12, "Redeem", ButtonOpts { id: "promptBtn-0".into(), z: 101, disabled: !valid, primary: valid && has_px, fg: if valid && has_px { None } else { Some(if valid { THEME.green } else { THEME.text_dim }) }, on_click: Some(HitAction::GiftRedeemSubmit), ..Default::default() });
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_mod_data_prompt(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let keys: Vec<&String> = g.mod_save_data.keys().collect();
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 58).min(sw);
    let box_h = (sh - 4).clamp(8, (keys.len() as i32 + 7).clamp(9, 18)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &format!("Mod Save Data ({})", keys.len()), "promptCloseX", Some(HitAction::ClosePrompt), 101);
    if keys.is_empty() {
        screen.draw_centered(bx + 2, by + 3, (box_w - 4).max(4), "No mod data present in your save.", THEME.text_muted, None, 0);
    } else {
        let list_y = by + 2;
        let list_h = (box_h - 5).max(1) as usize;
        let max_scroll = keys.len().saturating_sub(list_h);
        state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
        let mut mscroll = HitRegion::new("modScroll", bx, list_y, box_w, list_h as i32, 100);
        mscroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 1, max: max_scroll });
        screen.add_hit(mscroll);
        let sb_pad = if keys.len() > list_h { 1 } else { 0 };
        for i in 0..list_h {
            let idx = state.prompt_input.scroll + i;
            if idx >= keys.len() {
                break;
            }
            let mk = keys[idx];
            let ry = list_y + i as i32;
            let len = g.mod_save_data.get(mk).map(|s| s.len()).unwrap_or(0);
            screen.draw_text(bx + 2, ry, &format!("{mk} ({len} chars)"), THEME.text_bright, None, 0, (box_w - 12 - sb_pad).max(4) as usize);
            button(screen, state, bx + box_w - 8 - sb_pad, ry, 6, "Del", ButtonOpts { id: format!("modDel-{idx}"), z: 101, danger: !screen.minimal, fg: Some(THEME.red), on_click: Some(HitAction::ModDelete(mk.clone())), ..Default::default() });
        }
        if keys.len() > list_h {
            screen.draw_scrollbar(bx + box_w - 2, list_y, list_h as i32, state.prompt_input.scroll, keys.len(), list_h);
        }
    }
    let btn_y = by + box_h - 2;
    if !keys.is_empty() {
        button(screen, state, bx + 2, btn_y, 14.min((box_w - 13).max(6)), "Delete All", ButtonOpts { id: "modDelAll".into(), z: 101, danger: !screen.minimal, fg: Some(THEME.red), on_click: Some(HitAction::ModDeleteAll), ..Default::default() });
    }
    button(screen, state, bx + box_w - 10, btn_y, 8, "Back", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_pick_perma_prompt(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    prompt: &cookie_engine::state::PromptState,
) {
    let slot: usize = prompt
        .options
        .first()
        .and_then(|o| o.action.strip_prefix("perma:"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
        .min(4);
    let mut list: Vec<usize> = (0..UPGRADES.len())
        .filter(|&id| {
            let u = &UPGRADES[id];
            let st = &g.upgrades[id];
            st.bought
                && st.unlocked
                && !u.no_perm
                && matches!(u.pool, Pool::Normal | Pool::Cookie)
                && !g
                    .permanent_upgrades
                    .iter()
                    .enumerate()
                    .any(|(s, &v)| s != slot && v == id as i32)
        })
        .collect();
    list.sort_by(|&a, &b| UPGRADES[a].order.partial_cmp(&UPGRADES[b].order).unwrap_or(std::cmp::Ordering::Equal));

    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 62).min(sw);
    let box_h = (sh - 4).clamp(9, 22).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    const ROMAN: [&str; 5] = ["I", "II", "III", "IV", "V"];
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &format!("Permanent Upgrade Slot {}", ROMAN[slot]), "permaCloseX", Some(HitAction::ClosePrompt), 101);

    let cur_sel_id = g.selecting_permanent_upgrade;
    let cur_upg = if cur_sel_id >= 0 && (cur_sel_id as usize) < UPGRADES.len() {
        Some(&UPGRADES[cur_sel_id as usize])
    } else {
        None
    };
    let cur_name = cur_upg.map(|u| u.name).unwrap_or("(None)");
    let mut hdr_x = bx + 2;
    if has_px && box_w >= 26 {
        if let Some(sp) = sprites.get_icon([slot as u16, 10], 4.0, 2.0) {
            screen.blit_sprite(&sp, (bx + 2) as f64, (by + 2) as f64, &BlitOpts::default());
        }
        let sel_ic = cur_upg.map(|u| u.icon).unwrap_or([0, 7]);
        if let Some(sp) = sprites.get_icon(sel_ic, 4.0, 2.0) {
            screen.blit_sprite(&sp, (bx + 7) as f64, (by + 2) as f64, &BlitOpts::default());
        }
        hdr_x = bx + 12;
    }
    let hdr_w = (bx + box_w - 2 - hdr_x).max(4);
    if has_px {
        label_left(screen, hdr_x as f64, (by + 2) as f64 + 0.15, hdr_w as f64, &format!("Selected: {cur_name}"), MENU.gold, 0.92, 1.0, false, true);
        label_left(screen, hdr_x as f64, (by + 3) as f64, hdr_w as f64, "Kept across ascensions; reassign anytime.", MENU.muted, 0.78, 0.9, false, false);
    } else {
        screen.draw_text(hdr_x, by + 2, &format!("Selected: {cur_name}"), THEME.gold, None, ATTR_BOLD, hdr_w as usize);
    }

    let list_y = by + 4;
    let list_h = (box_h - 7).max(2) as usize;
    let max_scroll = list.len().saturating_sub(list_h);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
    let mut pscroll = HitRegion::new("permaScroll", bx + 1, list_y, (box_w - 2).max(1), list_h as i32, 100);
    pscroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 2, max: max_scroll });
    screen.add_hit(pscroll);

    let mouse = state.mouse;
    let row_w = (box_w - 5).max(4);
    for i in 0..list_h {
        let idx = state.prompt_input.scroll + i;
        if idx >= list.len() {
            break;
        }
        let uid = list[idx];
        let u = &UPGRADES[uid];
        let ry = list_y + i as i32;
        let is_sel = uid as i32 == cur_sel_id;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + 2 + row_w;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        if has_px {
            let (tag, rgba) = if is_sel { ("pmSel", [54, 42, 22, 180]) } else if hover { ("pmHov", [40, 34, 28, 160]) } else { ("pmRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, ry, row_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
            let mut tx = bx + 3;
            let mut tw = (row_w - 2).max(1);
            if row_w >= 10 {
                if let Some(sp) = sprites.get_icon(u.icon, 2.0, 1.0) {
                    screen.blit_sprite(&sp, (bx + 2) as f64, ry as f64, &BlitOpts::default());
                    tx = bx + 5;
                    tw = (row_w - 4).max(1);
                }
            }
            label_left(screen, tx as f64, ry as f64, tw as f64, &format!("{}{}", if is_sel { "* " } else { "" }, u.name), if is_sel { MENU.gold } else { 0xffffff }, 0.86, 1.0, false, is_sel);
        } else {
            screen.fill_rect(bx + 2, ry, row_w, 1, ' ', THEME.text, Some(bg), 0);
            screen.draw_text(bx + 3, ry, &format!("{}{}", if is_sel { "* " } else { "  " }, u.name), if is_sel { THEME.gold } else { THEME.text_bright }, Some(bg), if is_sel { ATTR_BOLD } else { 0 }, (row_w - 2).max(1) as usize);
        }
        let mut phit = HitRegion::new(format!("permaPick-{uid}"), bx + 2, ry, row_w, 1, 101);
        phit.on_click = Some(HitAction::PermaPick(uid, slot));
        phit.tooltip = Some(TooltipSource::Upgrade(uid, "stats"));
        screen.add_hit(phit);
    }
    if list.len() > list_h {
        screen.draw_scrollbar(bx + box_w - 2, list_y, list_h as i32, state.prompt_input.scroll, list.len(), list_h);
    }

    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 12.min((box_w - 4).max(6)), "Confirm", ButtonOpts { id: "promptBtn-0".into(), z: 101, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::PermaConfirm(slot)), ..Default::default() });
    if box_w >= 28 {
        button(screen, state, bx + 15, btn_y, 10, "Clear", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::PermaClear(slot)), ..Default::default() });
    }
    if box_w >= 38 {
        button(screen, state, bx + 26, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-2".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
    }
}

fn render_pick_dragon_aura_prompt(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    prompt: &cookie_engine::state::PromptState,
) {
    let slot: usize = prompt
        .options
        .first()
        .and_then(|o| o.action.strip_prefix("aura:"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
        .min(1);
    let other_aura = if slot == 0 { g.dragon_aura2 } else { g.dragon_aura };
    let auras: Vec<usize> = (0..DRAGON_AURAS.len())
        .filter(|&id| g.dragon_level >= id + 4 && (id == 0 || id != other_aura))
        .collect();

    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(20, 62).min(sw);
    let box_h = (sh - 4).clamp(11, 23).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    let title = if slot == 1 { "Set Dragon's Secondary Aura" } else { "Set Dragon's Aura" };
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, title, "auraCloseX", Some(HitAction::ClosePrompt), 101);

    let cur_aura = &DRAGON_AURAS[g.selecting_dragon_aura.min(DRAGON_AURAS.len() - 1)];
    let mut hdr_x = bx + 2;
    if has_px && box_w >= 26 {
        if let Some(sp) = sprites.get_icon(cur_aura.pic, 4.0, 2.0) {
            screen.blit_sprite(&sp, (bx + 2) as f64, (by + 2) as f64, &BlitOpts::default());
            hdr_x = bx + 7;
        }
    }
    let hdr_w = (bx + box_w - 2 - hdr_x).max(4);
    if has_px {
        label_left(screen, hdr_x as f64, (by + 2) as f64, hdr_w as f64, &format!("Selected: {}", cur_aura.name), MENU.gold, 0.92, 1.0, false, true);
        label_left(screen, hdr_x as f64, (by + 3) as f64, hdr_w as f64, &strip_html(cur_aura.desc), THEME.cyan, 0.80, 1.0, false, false);
    } else {
        screen.draw_text(hdr_x, by + 2, &format!("Selected: {}", cur_aura.name), THEME.gold, None, ATTR_BOLD, hdr_w as usize);
        screen.draw_text(hdr_x, by + 3, &strip_html(cur_aura.desc), THEME.cyan, None, 0, hdr_w as usize);
    }

    let list_y = by + 5;
    let list_h = (box_h - 9).max(2) as usize;
    let max_scroll = auras.len().saturating_sub(list_h);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
    let mut ascroll = HitRegion::new("auraScroll", bx + 1, list_y, (box_w - 2).max(1), list_h as i32, 100);
    ascroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 2, max: max_scroll });
    screen.add_hit(ascroll);

    let mouse = state.mouse;
    let row_w = (box_w - 5).max(4);
    for i in 0..list_h {
        let idx = state.prompt_input.scroll + i;
        if idx >= auras.len() {
            break;
        }
        let id = auras[idx];
        let aura = &DRAGON_AURAS[id];
        let ry = list_y + i as i32;
        let is_sel = id == g.selecting_dragon_aura;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + 2 + row_w;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        if has_px {
            let (tag, rgba) = if is_sel { ("auSel", [54, 42, 22, 180]) } else if hover { ("auHov", [40, 34, 28, 160]) } else { ("auRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, ry, row_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
            let mut tx = bx + 3;
            let mut tw = (row_w - 2).max(1);
            if row_w >= 10 {
                if let Some(sp) = sprites.get_icon(aura.pic, 2.0, 1.0) {
                    screen.blit_sprite(&sp, (bx + 2) as f64, ry as f64, &BlitOpts::default());
                    tx = bx + 5;
                    tw = (row_w - 4).max(1);
                }
            }
            label_left(screen, tx as f64, ry as f64, tw as f64, &format!("{}{}", if is_sel { "* " } else { "" }, aura.name), if is_sel { MENU.gold } else { 0xffffff }, 0.86, 1.0, false, is_sel);
        } else {
            screen.fill_rect(bx + 2, ry, row_w, 1, ' ', THEME.text, Some(bg), 0);
            screen.draw_text(bx + 3, ry, &format!("{}{}", if is_sel { "* " } else { "  " }, aura.name), if is_sel { THEME.gold } else { THEME.text_bright }, Some(bg), if is_sel { ATTR_BOLD } else { 0 }, (row_w - 2).max(1) as usize);
        }
        let mut ahit = HitRegion::new(format!("auraPick-{id}"), bx + 2, ry, row_w, 1, 101);
        ahit.on_click = Some(HitAction::AuraPick(id, slot));
        ahit.tooltip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">{}</div><div class=\"line\"></div>{}",
            aura.name, aura.desc
        )));
        screen.add_hit(ahit);
    }
    if auras.len() > list_h {
        screen.draw_scrollbar(bx + box_w - 2, list_y, list_h as i32, state.prompt_input.scroll, auras.len(), list_h);
    }

    // REAL `main.js:14908`: show cost note for switching dragon aura (-1 highest owned building, or free)
    let cur_slot_val = if slot == 0 { g.dragon_aura } else { g.dragon_aura2 };
    let highest_bid = g.buildings.iter().rposition(|b| b.amount > 0);
    let costs_building = g.selecting_dragon_aura != cur_slot_val && highest_bid.is_some();
    let cost_note = match (g.selecting_dragon_aura != cur_slot_val, highest_bid) {
        (false, _) => "Keeping current aura is free.".to_string(),
        (true, None) => "Switching your aura is free because you own no buildings.".to_string(),
        (true, Some(bid)) => {
            let bsingle = if g.season == "fools" && !BUILDINGS[bid].fool_name.is_empty() {
                BUILDINGS[bid].fool_name
            } else {
                BUILDINGS[bid].single
            };
            format!("Cost of switching: 1 {bsingle}. This will affect your CpS!")
        }
    };
    let note_y = by + box_h - 3;
    if has_px {
        caption(screen, (bx + 2) as f64, note_y as f64, (box_w - 4).max(4) as f64, &cost_note, if costs_building { THEME.amber } else { MENU.muted }, 0.80, 1.0, false);
    } else {
        screen.draw_centered(bx + 2, note_y, (box_w - 4).max(4), &cost_note, if costs_building { THEME.amber } else { THEME.text_muted }, None, 0);
    }

    let btn_y = by + box_h - 2;
    let confirm_w = 26.min((box_w - 15).max(8));
    button(
        screen,
        state,
        bx + 2,
        btn_y,
        confirm_w,
        if costs_building { "Confirm (-1 top building)" } else { "Confirm (free)" },
        ButtonOpts {
            id: "promptBtn-0".into(),
            z: 101,
            primary: has_px,
            fg: if has_px { None } else { Some(THEME.green) },
            on_click: Some(HitAction::AuraConfirm(slot)),
            ..Default::default()
        },
    );
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_pick_challenge_prompt(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 56).min(sw);
    let box_h = (sh - 4).clamp(10, (ASCENSION_MODES.len() as i32 * 5 + 4).max(12)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Select Challenge Mode", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    let mouse = state.mouse;
    let mut cy = by + 2;
    let row_w = (box_w - 4).max(4);
    for (mode_id, &(name, desc)) in ASCENSION_MODES.iter().enumerate() {
        let icon_off = if !screen.minimal && row_w >= 16 { 5 } else { 0 };
        let desc_lines = wrap_text_lines(desc, (row_w - 2 - icon_off).max(6) as usize, 3);
        let item_h = (1 + desc_lines.len() as i32).max(2);
        if cy + item_h > by + box_h - 2 {
            break;
        }
        let is_sel = g.next_ascension_mode as usize == mode_id;
        let hover = mouse.y >= cy && mouse.y < cy + item_h && mouse.x >= bx + 2 && mouse.x < bx + 2 + row_w;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel { ("chmSel", [54, 42, 22, 180]) } else if hover { ("chmHov", [40, 34, 28, 160]) } else { ("chmRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, cy, row_w, item_h, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, cy, row_w, item_h, ' ', THEME.text, Some(bg), 0);
        }
        if icon_off > 0 {
            let ic = if mode_id == 1 { [2, 7] } else { [10, 0] };
            if let Some(sp) = sprites.get_icon(ic, 4.0, 2.0) {
                screen.blit_sprite(&sp, (bx + 2) as f64, cy as f64, &BlitOpts::default());
            }
        }
        let tx = bx + 3 + icon_off;
        let tw = (row_w - 2 - icon_off).max(4);
        if has_px {
            label_left(screen, tx as f64, cy as f64, tw as f64, &format!("{}{name}", if is_sel { "* " } else { "" }), if is_sel { MENU.gold } else { 0xffffff }, 0.90, 1.0, false, true);
            for (li, dl) in desc_lines.iter().enumerate() {
                label_left(screen, tx as f64, (cy + 1 + li as i32) as f64, tw as f64, dl, MENU.muted, 0.78, 1.0, false, false);
            }
        } else {
            screen.draw_text(tx, cy, &format!("{}{name}", if is_sel { "* " } else { "  " }), if is_sel { THEME.gold } else { THEME.text_bright }, tbg, ATTR_BOLD, tw as usize);
            for (li, dl) in desc_lines.iter().enumerate() {
                screen.draw_text(tx, cy + 1 + li as i32, dl, THEME.text_muted, tbg, 0, tw as usize);
            }
        }
        let mut chit = HitRegion::new(format!("challengePick-{mode_id}"), bx + 2, cy, row_w, item_h, 101);
        chit.on_click = Some(HitAction::ChallengeModePick(mode_id as u8));
        screen.add_hit(chit);
        cy += item_h + 1;
    }
    button(screen, state, bx + box_w / 2 - 5, by + box_h - 2, 10, "Confirm", ButtonOpts { id: "promptBtn-0".into(), z: 101, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_change_lang_prompt(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    sprites: &mut SpriteAtlas,
    prompt: &cookie_engine::state::PromptState,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(18, 54).min(sw);
    let cols = if box_w >= 34 { 2 } else { 1 };
    let box_h = (sh - 4).clamp(8, LANGS.len().div_ceil(cols) as i32 + 5).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(
        screen,
        sprites,
        state,
        bx,
        by,
        box_w,
        box_h,
        "Change Language (15 Languages)",
        "promptCloseX",
        if prompt.no_close { None } else { Some(HitAction::ClosePrompt) },
        101,
    );

    let col_w = ((box_w - 4) / cols as i32).max(6);
    let visible = (box_h - 4).max(0) as usize;
    let rows = LANGS.len().div_ceil(cols);
    let max = rows.saturating_sub(visible);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max);
    if max > 0 && visible > 0 {
        let mut scroll = HitRegion::new("languageScroll", bx, by + 2, box_w, visible as i32, 101);
        scroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 1, max });
        screen.add_hit(scroll);
        screen.draw_scrollbar(bx + box_w - 2, by + 2, visible as i32, state.prompt_input.scroll, rows, visible);
    }
    for (i, lang) in LANGS.iter().skip(state.prompt_input.scroll * cols).enumerate() {
        let (code, name) = (lang.code, lang.name_native);
        let r = (i / cols) as i32;
        let c = (i % cols) as i32;
        let lx = bx + 2 + c * col_w;
        let ly = by + 2 + r;
        if ly >= by + box_h - 2 {
            break;
        }
        let is_cur = state.lang_code == code;
        button(
            screen,
            state,
            lx,
            ly,
            (col_w - 1).max(4),
            &format!("{}{name} ({code})", if is_cur { "* " } else { "" }),
            ButtonOpts {
                id: format!("langPick-{code}"),
                z: 101,
                align_left: true,
                active: is_cur,
                fg: Some(if is_cur { THEME.gold } else { THEME.text_bright }),
                on_click: Some(HitAction::LangPick(code.to_string())),
                ..Default::default()
            },
        );
    }
    if !prompt.no_close {
        button(screen, state, bx + box_w / 2 - 5, by + box_h - 2, 10, "Cancel", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
    }
}

fn render_customize_you_prompt(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).clamp(20, 48).min(sw);
    let box_h = 14.min((sh - 2).max(11)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Customize Your Clones", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    let show_preview = !screen.minimal && box_w >= 44 && box_h >= 12;
    if screen.minimal || !show_preview {
        let genes = format!("Gene code: {}", g.you_customizer.save());
        screen.draw_centered(bx + 2, by + box_h - 4, (box_w - 4).max(4), &genes, THEME.cyan, None, 0);
    } else if let Some(sp) = sprites.get_clone(g, 12.0, 6.0) {
        screen.blit_sprite(&sp, (bx + box_w - 20) as f64, (by + 2) as f64, &BlitOpts::default());
    }
    const ROWS: [&str; 7] = ["Hair", "Hair color", "Skin color", "Head shape", "Face", "Extra-A", "Extra-B"];
    for (idx, label) in ROWS.iter().enumerate() {
        let ry = by + 2 + idx as i32;
        if ry >= by + box_h - 2 {
            break;
        }
        let val = g.you_customizer.genes[idx] + 1;
        let max_v = YOU_GENE_LENS[idx];
        button(screen, state, bx + 2, ry, 5, " < ", ButtonOpts { id: format!("youGeneL-{idx}"), z: 101, on_click: Some(HitAction::YouGeneStep(idx, -1)), ..Default::default() });
        if screen.minimal {
            let choice = format!("{label:<12} {val:>2} of {:>2}", max_v);
            screen.draw_centered(bx + 8, ry, (box_w - 16).max(6), &choice, THEME.text, None, ATTR_BOLD);
        } else {
            let text_w = if show_preview { (box_w - 28).max(8) } else { (box_w - 16).max(6) };
            let txt = format!("{label}: {val}/{max_v}");
            if has_px {
                caption(screen, (bx + 8) as f64, ry as f64, text_w as f64, &txt, 0xffffff, 0.88, 1.0, false);
            } else {
                screen.draw_centered(bx + 8, ry, text_w, &txt, THEME.text_bright, None, ATTR_BOLD);
            }
        }
        button(screen, state, bx + box_w - 7, ry, 5, " > ", ButtonOpts { id: format!("youGeneR-{idx}"), z: 101, on_click: Some(HitAction::YouGeneStep(idx, 1)), ..Default::default() });
    }

    let btn_y = by + box_h - 2;
    let bw = ((box_w - 14) / 3).clamp(6, 10);
    button(screen, state, bx + 2, btn_y, bw, "Random", ButtonOpts { id: "youRand".into(), z: 101, fg: Some(THEME.cyan), on_click: Some(HitAction::YouRandomize), ..Default::default() });
    if bx + 2 + bw + 1 + bw <= bx + box_w - 10 {
        button(screen, state, bx + 2 + bw + 1, btn_y, bw, "Export", ButtonOpts { id: "youExp".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::YouExport), ..Default::default() });
    }
    if bx + 2 + (bw + 1) * 2 + bw <= bx + box_w - 10 {
        button(screen, state, bx + 2 + (bw + 1) * 2, btn_y, bw, "Import", ButtonOpts { id: "youImp".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::YouImport), ..Default::default() });
    }
    button(screen, state, bx + box_w - 10, btn_y, 8, "Done", ButtonOpts { id: "promptBtn-0".into(), z: 101, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

/* ============================================================================
   6. CUSTOM SAVE/LOAD FILE MODAL
   ============================================================================ */

pub fn render_custom_modal(
    screen: &mut ScreenBuffer,
    state: &UiState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::panels::custom_modal(screen, state, sprites, &v);
    }
    let Some(ref m) = state.custom_modal else {
        return;
    };
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("customModalBg", 0, 0, sw, sh, 101);
    back.barrier = true;
    back.on_click = Some(HitAction::Noop);
    screen.add_hit(back);

    let box_w = (sw - 4).clamp(18, 68).min(sw);
    let extra_steam_row = m.mode == "loadFile" && state.has_steam_save && box_w < 49;
    let box_h = (if extra_steam_row && !m.error.is_empty() { 10 } else { 9 }).min((sh - 2).max(7)).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &m.title, "customModalX", Some(HitAction::CustomModalCancel), 103);

    let hint = if m.mode == "loadFile" {
        "Load a .txt or .cki save"
    } else {
        "Save a copy to a .txt or .cki file"
    };
    screen.draw_text(bx + 2, by + 2, hint, if has_px { MENU.muted } else { THEME.text_muted }, None, 0, (box_w - 4).max(4) as usize);
    draw_text_input_box(screen, bx + 2, by + 3, (box_w - 4).max(4), &m.value, m.cursor, "C:\\path\\to\\save.txt", true);
    if !m.error.is_empty() {
        screen.draw_text(bx + 2, by + 5, &m.error, THEME.red, None, ATTR_BOLD, (box_w - 4).max(4) as usize);
    }

    let btn_y = by + box_h - 2;
    let act_lbl = if m.mode == "saveFile" { "Save File" } else { "Load File" };
    button(screen, state, bx + 2, btn_y, 13.min((box_w - 13).max(6)), act_lbl, ButtonOpts { id: "customModalConfirm".into(), z: 103, primary: has_px, fg: if has_px { None } else { Some(THEME.green) }, on_click: Some(HitAction::CustomModalConfirm), ..Default::default() });
    if m.mode == "loadFile" && state.has_steam_save {
        let steam_y = if extra_steam_row { btn_y - 1 } else { btn_y };
        let sx = bx + 2 + if steam_y == btn_y { 14 } else { 0 };
        button(screen, state, sx, steam_y, 20.min((box_w - 4).max(8)), "Use Steam save.cki", ButtonOpts { id: "customModalSteam".into(), z: 103, fg: Some(THEME.amber), on_click: Some(HitAction::CustomModalUseSteam), ..Default::default() });
    }
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "customModalCancel".into(), z: 103, fg: Some(THEME.text_muted), on_click: Some(HitAction::CustomModalCancel), ..Default::default() });
}

/* ============================================================================
   7. HELP & SHORTCUTS OVERLAY
   ============================================================================ */

/// Help overlay rows (key, description); sections start at 0, 6 and 13.
pub(crate) const HELP_TIPS: &[(&str, &str)] = &[
    ("Left Click", "Click Cookie, Golden/Wrath Cookies, Wrinklers, Store, Menus, Minigames"),
    ("Right Click", "Quick-sell 1 building in Store · Unslot spirit in Pantheon"),
    ("Shift + Click", "Buy or sell 100 · Vault an upgrade · Plant multiple seeds"),
    ("Ctrl + Click", "Buy or sell 10 · Shift+Ctrl on a seed harvests mature plants of that type"),
    ("Drag & Drop", "Drag spirits to sockets in Pantheon · Pan Ascension constellation"),
    ("Mouse Wheel", "Scroll panels/lists · Zoom Ascension · Click cookie (Trigger finger)"),
    ("Space / Enter", "Bake · Enter activates the focused control when navigating"),
    ("Ctrl+S / S", "Save game immediately (autosaves every 60s)"),
    ("Ctrl+O / E", "Import Save (Ctrl+O) · Export Save (E / Ctrl+E)"),
    ("O / T / I / A", "Options · Stats (Tab cycles tabs) · Info · Legacy / Ascend"),
    ("N / G / U", "Rename Bakery · Pop active Golden Cookie/Reindeer · Harvest Lump"),
    ("B / C / M", "Toggle Buy/Sell · Toggle Store Cards/List · Mute/Unmute SFX"),
    ("1 / 2 / 3 / 4", "Toggle Garden / Stock Market / Pantheon / Grimoire (when Lv.1+)"),
    ("Tab/Shift+Tab", "Next/previous visible minigame control · Enter to use · Esc to leave focus"),
    ("Up/Dn/PgUp/Dn", "Scroll active panel/menu/store (or pan Ascension map)"),
    ("Left / Right", "Switch panes in a narrow window (under 36 columns)"),
    ("Tab / Esc", "Cycle menu sections or prompt buttons · Close a menu"),
    ("F7", "Cycle available display modes (Minimal / Classic / Full)"),
    ("Ctrl+L", "Force full redraw · [ and ] scroll tooltips"),
    ("X / V / Z", "Shift / Ctrl / both on the focused or hovered control"),
    ("? / F1 / Q", "Show help · Q saves and quits during play"),
];

pub fn render_help_overlay(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::panels::help(screen, state, sprites, &v);
    }
    if !state.show_help {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("helpBg", 0, 0, sw, sh, 104);
    back.on_click = Some(HitAction::HelpClose);
    screen.add_hit(back);

    const TIPS: &[(&str, &str)] = HELP_TIPS;

    enum HelpRow {
        Sec(&'static str),
        Item(&'static str, RichLine),
    }

    let box_w = (sw - 4).clamp(24, 78).min(sw);
    let mut rows: Vec<HelpRow> = Vec::new();
    for (idx, &(key, desc)) in TIPS.iter().enumerate() {
        match idx {
            0 => rows.push(HelpRow::Sec("Mouse")),
            6 => rows.push(HelpRow::Sec("Bakery")),
            13 => rows.push(HelpRow::Sec("Navigation")),
            _ => {}
        }
        let lines = parse_rich_html(desc, (box_w - 21).max(8) as usize);
        for (i, ln) in lines.into_iter().enumerate() {
            rows.push(HelpRow::Item(if i == 0 { key } else { "" }, ln));
        }
    }

    let box_h = (sh - 2).clamp(6, rows.len() as i32 + 5).min(sh);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let height = (box_h - 5).max(1) as usize;
    let limit = rows.len().saturating_sub(height);
    let cur = state.scroll_get("help").min(limit);
    state.scroll_set("help", cur);
    let has_px = !screen.minimal && screen.pixels.is_some();

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Controls & hotkeys", "helpX", Some(HitAction::HelpClose), 106);
    let mut hscroll = HitRegion::new("helpScroll", bx, by, box_w, box_h, 105);
    hscroll.barrier = true;
    hscroll.on_wheel = Some(WheelAction::Scroll { key: "help".into(), step: 3, max: limit });
    screen.add_hit(hscroll);

    for i in 0..height {
        let idx = cur + i;
        if idx >= rows.len() {
            break;
        }
        let ry = by + 2 + i as i32;
        match &rows[idx] {
            HelpRow::Sec(t) => section(screen, bx + 1, ry, (box_w - 2).max(2), t, None),
            HelpRow::Item(k, ln) => {
                screen.draw_text(bx + 2, ry, k, if screen.minimal { SKY } else { MENU.gold }, None, ATTR_BOLD, 14.min((box_w - 6).max(4) as usize));
                let draw_ln = if has_px {
                    if let RichLine::Spans(sps) = ln {
                        RichLine::Spans(
                            sps.iter()
                                .map(|sp| RichSpan {
                                    text: sp.text.clone(),
                                    fg: if sp.fg == THEME.text { MENU.ink } else { sp.fg },
                                    attr: sp.attr,
                                })
                                .collect(),
                        )
                    } else {
                        ln.clone()
                    }
                } else {
                    ln.clone()
                };
                draw_rich_lines(screen, std::slice::from_ref(&draw_ln), bx + 18, ry, (box_w - 21).max(4), 1, None, 0);
            }
        }
    }
    screen.draw_scrollbar(bx + box_w - 2, by + 2, height as i32, cur, rows.len(), height);

    let y_btn = by + box_h - 2;
    if limit > 0 && box_w >= 26 {
        button(screen, state, bx + 2, y_btn, 5, "Up", ButtonOpts { id: "helpUp".into(), z: 106, on_click: Some(HitAction::ScrollHelp(-(height as i32))), ..Default::default() });
        button(screen, state, bx + 8, y_btn, 6, "Down", ButtonOpts { id: "helpDown".into(), z: 106, on_click: Some(HitAction::ScrollHelp(height as i32)), ..Default::default() });
    }
    button(screen, state, bx + box_w - 12, y_btn, 10, "Close", ButtonOpts { id: "helpClose".into(), z: 106, primary: true, on_click: Some(HitAction::HelpClose), ..Default::default() });
}

/* ============================================================================
   8. FLOATING HOVER TOOLTIP (with extracted 4x4 icons.png / gardenPlants.png sprite!)
   ============================================================================ */

pub fn resolve_tooltip(g: &GameState, src: &TooltipSource) -> String {
    match src {
        TooltipSource::Static(s) => s.clone(),
        TooltipSource::Building(bid) => g.building_tooltip(*bid),
        TooltipSource::MutedBuilding(bid) => g.muted_building_tooltip(*bid),
        TooltipSource::BuildingLevel(bid) => g.level_tooltip(*bid),
        TooltipSource::Upgrade(uid, ctx) => g.upgrade_tooltip(*uid, ctx),
        TooltipSource::Achiev(aid) => g.achiev_tooltip(*aid),
        TooltipSource::Lump => g.lump_tooltip(),
        TooltipSource::Ascend => g.ascend_tooltip(),
        TooltipSource::GardenSeed(id) => g.garden_seed_tooltip(*id),
        TooltipSource::GardenTile(x, y) => g.garden_tile_tooltip(*x, *y),
        TooltipSource::GardenSoil(id) => g.garden_soil_tooltip(*id),
        TooltipSource::GardenTool(id) => g.garden_tool_tooltip(*id),
        TooltipSource::GardenRefill => g.garden_refill_tooltip(),
        TooltipSource::MarketGood(id) => g.market_good_tooltip(*id),
        TooltipSource::MarketLoan(id) => g.market_loan_tooltip(*id),
        TooltipSource::MarketOffice => g.market_office_tooltip(),
        TooltipSource::MarketBrokers => g.market_brokers_tooltip(),
        TooltipSource::MarketTrade(id, n) => g.market_trade_tooltip(*id, *n),
        TooltipSource::PantheonGod(id) => g.pantheon_god_tooltip(*id),
        TooltipSource::PantheonSlot(s) => g.pantheon_slot_tooltip(*s),
        TooltipSource::PantheonRefill => g.pantheon_refill_tooltip(),
        TooltipSource::GrimoireSpell(id) => g.grimoire_spell_tooltip(*id),
        TooltipSource::GrimoireRefill => g.grimoire_refill_tooltip(),
    }
}

fn extract_tooltip_sprite(html: &str, sprites: &mut SpriteAtlas) -> Option<Arc<Sprite>> {
    let lower = html.to_lowercase();
    let div_pos = lower.find("<div")?;
    let mut scan = &html[div_pos..];
    while let Some(end) = scan.find('>') {
        let tag = &scan[..=end];
        let tag_l = tag.to_lowercase();
        let is_icon = tag_l.contains("class=\"icon")
            || tag_l.contains(" icon\"")
            || tag_l.contains("gardenseedicon")
            || tag_l.contains("gardentileicon");
        if is_icon {
            if let Some(pos_idx) = tag_l.find("background-position") {
                let after = &tag[pos_idx..];
                let nums: Vec<i32> = after
                    .split(|c: char| !c.is_ascii_digit() && c != '-')
                    .filter(|s| !s.is_empty() && *s != "-")
                    .take(2)
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if nums.len() == 2 {
                    let sx = nums[0].unsigned_abs() as usize;
                    let sy = nums[1].unsigned_abs() as usize;
                    let sheet = if tag_l.contains("gardenplants.png")
                        || tag_l.contains("gardenseedicon")
                        || tag_l.contains("gardentileicon")
                    {
                        "gardenPlants.png"
                    } else {
                        "icons.png"
                    };
                    return sprites.get_sprite(sheet, sx, sy, 48, 48, 4.0, 2.0);
                }
            }
        }
        let rest = &scan[end + 1..];
        let Some(next) = rest.to_lowercase().find("<div") else {
            break;
        };
        scan = &rest[next..];
    }
    None
}

fn extract_price_and_details(html: &str) -> (Option<(String, String)>, String) {
    if html.contains("id=\"tooltipLevel\"") || html.contains("id=\"tooltipLumps\"") {
        return (None, html.to_string());
    }
    let lower = html.to_ascii_lowercase();
    let mut off = 0;
    while let Some(pos) = lower[off..].find("<span ") {
        let start = off + pos;
        let rest = &html[start..];
        let Some(gt) = rest.find('>') else { break };
        let open = &rest[..=gt];
        if open.to_ascii_lowercase().contains("price") {
            let after_open = &rest[gt + 1..];
            if let Some(close) = after_open.to_ascii_lowercase().find("</span>") {
                let span_end = start + gt + 1 + close + 7;
                let inner = strip_html(&after_open[..close]);
                let cls = open.to_ascii_lowercase();

                // If `<span class="price">` is wrapped in `<div style="float:right;...">...</div>`,
                // extract the wrapper too so sibling `costDetails` / `Planting cost` text does
                // not displace `.name` from line 0.
                if let Some(wrap_start) = lower[..start].rfind("<div ") {
                    if let Some(woe_rel) = lower[wrap_start..start].find('>') {
                        let wrap_open_end = wrap_start + woe_rel;
                        let is_float_right = lower[wrap_start..=wrap_open_end].contains("float:right");
                        if is_float_right && !lower[wrap_start..start].contains("</div>") {
                            let mut scan = wrap_start;
                            let mut depth = 0i32;
                            let mut wrap_end = None;
                            while scan < lower.len() {
                                let next_open = lower[scan..].find("<div");
                                let next_close = lower[scan..].find("</div>");
                                match (next_open, next_close) {
                                    (Some(no), Some(nc)) if no < nc => {
                                        depth += 1;
                                        scan += no + 4;
                                    }
                                    (_, Some(nc)) => {
                                        depth -= 1;
                                        scan += nc + 6;
                                        if depth <= 0 {
                                            wrap_end = Some(scan);
                                            break;
                                        }
                                    }
                                    _ => break,
                                }
                            }
                            if let Some(we) = wrap_end {
                                if we >= span_end + 6 {
                                    let mut extra = String::new();
                                    extra.push_str(&html[wrap_open_end + 1..start]);
                                    extra.push_str(&html[span_end..we - 6]);
                                    let mut stripped = String::with_capacity(html.len());
                                    stripped.push_str(&html[..wrap_start]);
                                    stripped.push_str(&html[we..]);
                                    let extra_plain = strip_html(&extra);
                                    if !extra_plain.is_empty() {
                                        let extra_block = format!("<div class=\"line\"></div><small>{}</small>", extra.trim());
                                        if let Some(ct_pos) = stripped.find("<div class=\"crateTip\">") {
                                            if let Some(line_pos) = stripped[..ct_pos].rfind("<div class=\"line\"></div>") {
                                                stripped.insert_str(line_pos, &extra_block);
                                            } else {
                                                stripped.insert_str(ct_pos, &extra_block);
                                            }
                                        } else {
                                            stripped.push_str(&extra_block);
                                        }
                                    }
                                    return (Some((cls, inner)), stripped);
                                }
                            }
                        }
                    }
                }

                let full_span = &html[start..span_end];
                return (Some((cls, inner)), html.replacen(full_span, "", 1));
            }
        }
        off = start + gt + 1;
    }
    (None, html.to_string())
}

fn parse_hex_rgb(hex: &str) -> Option<i32> {
    let h = hex.trim().strip_prefix('#')?;
    if h.len() == 6 {
        i32::from_str_radix(h, 16).ok()
    } else {
        None
    }
}

fn tag_colors(tag: &str) -> (i32, i32) {
    let tl = tag.trim().to_lowercase();
    if let Some(tier_name) = tl.strip_prefix("tier:") {
        let tn = tier_name.trim();
        if let Some(t) = TIERS.iter().find(|t| t.name.eq_ignore_ascii_case(tn)) {
            if let Some(col) = parse_hex_rgb(t.color) {
                let r = (col >> 16) & 0xff;
                let g = (col >> 8) & 0xff;
                let b = col & 0xff;
                let luma = (r * 299 + g * 587 + b * 114) / 1000;
                return (col, if luma > 135 { 0x000000 } else { 0xffffff });
            }
        }
        if tn.contains("self-referential") {
            return (0xff00ea, 0xffffff);
        }
    }
    match tl.as_str() {
        "heavenly" => (0xefa438, 0x000000),
        "tech" => (0x36a4ff, 0x000000),
        "debug" | "click to learn!" | "click to unlearn!" | "click to win!" | "click to lose!" => {
            (0x00c462, 0x000000)
        }
        "vaulted" => (0x4e7566, 0xffffff),
        "shadow achievement" => (0x9700cf, 0xffffff),
        "unlocked forever" => (0xf2ff87, 0x000000),
        "locked" => (0x666666, 0xe0e0e0),
        "purchased" | "purrchased" | "researched" | "unlocked" => (0xc4e6c8, 0x000000),
        _ => (0xcccccc, 0x000000),
    }
}

#[derive(Clone, Copy)]
struct TipArea {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    left: bool,
    above: bool,
}

fn tooltip_area(hit: &HitRegion, screen: &ScreenBuffer) -> Option<TipArea> {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let spaces = [
        TipArea { x: 0, y: 0, w: hit.x, h: sh, left: true, above: false },
        TipArea { x: hit.x + hit.w, y: 0, w: sw - hit.x - hit.w, h: sh, left: false, above: false },
        TipArea { x: 0, y: 0, w: sw, h: hit.y, left: false, above: true },
        TipArea { x: 0, y: hit.y + hit.h, w: sw, h: sh - hit.y - hit.h, left: false, above: false },
    ];
    spaces
        .iter()
        .copied()
        .filter(|a| a.w >= 19 && a.h >= 4)
        .max_by_key(|a| a.w.min(54) * a.h.min(20))
        .or_else(|| {
            spaces
                .iter()
                .copied()
                .filter(|a| a.w >= 12 && a.h >= 3)
                .max_by_key(|a| a.w.min(54) * a.h.min(20))
        })
        .or_else(|| {
            spaces
                .into_iter()
                .filter(|a| a.w >= 8 && a.h >= 3)
                .max_by_key(|a| a.w.min(54) * a.h.min(20))
        })
}

fn parse_bracket_tags(s: &str) -> Option<Vec<&str>> {
    let t = s.trim();
    if !t.starts_with('[') || !t.ends_with(']') {
        return None;
    }
    let mut tags = Vec::new();
    let mut rest = t;
    while let Some(r) = rest.strip_prefix('[') {
        let end = r.find(']')?;
        tags.push(&r[..end]);
        rest = &r[end + 1..];
        if rest.is_empty() {
            return Some(tags);
        }
        rest = rest.strip_prefix(' ')?;
    }
    None
}

pub fn render_tooltip(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    if let Some(v) = crate::ui::full::View::of(screen) {
        return crate::ui::full::overlays::tooltip::render(screen, state, g, sprites, &v);
    }
    state.tooltip_rect = None;
    let mut mouse = state.mouse;
    let hit = if state.minigame_focus.is_empty() {
        screen.hits.hit_test(mouse.x, mouse.y, |r| r.tooltip.is_some())
    } else {
        screen.hits.find_by_id(&state.minigame_focus)
    };
    let Some(hit) = hit.cloned() else { return };
    if !state.minigame_focus.is_empty() {
        mouse.x = hit.x + hit.w / 2;
        mouse.y = hit.y + hit.h / 2;
    }
    let Some(ref src) = hit.tooltip else {
        return;
    };
    let html = resolve_tooltip(g, src);
    if html.is_empty() {
        return;
    }
    let Some(area) = tooltip_area(&hit, screen) else {
        return;
    };

    let icon = if screen.minimal { None } else { extract_tooltip_sprite(&html, sprites) };
    let max_w = area.w.min(54) as usize;
    let indent = if icon.is_some() && max_w >= 16 { 5usize } else { 0usize };

    let (price_info, stripped_html) = extract_price_and_details(&html);
    let (cost_str, price_color, price_icon, source) = match price_info {
        Some((cls, inner)) => {
            let col = if cls.contains("disabled") {
                THEME.red
            } else if cls.contains("heavenly") {
                THEME.heavenly
            } else if cls.contains("lump") {
                THEME.lump
            } else {
                THEME.green
            };
            let icon_tex = if cls.contains("heavenly") {
                "heavenlyMoney.png"
            } else if cls.contains("lump") {
                "sugarLump.png"
            } else {
                "money.png"
            };
            (Some(inner), col, icon_tex, stripped_html)
        }
        None => (None, 0, "", stripped_html),
    };
    let has_price_icon = !price_icon.is_empty() && (!screen.minimal || price_icon == "money.png");
    let price_w = cost_str
        .as_ref()
        .map(|c| display_width(c) + if has_price_icon { 2 } else { 0 })
        .unwrap_or(0);

    let head_w = max_w.saturating_sub(4 + indent).max(6);
    let mut lines = parse_rich_html(&source, head_w);
    if lines.is_empty() {
        return;
    }
    if indent > 0 {
        if let Some(split) = lines.iter().position(|l| matches!(l, RichLine::Divider)) {
            if split > 0 {
                let wide = parse_rich_html(&source, max_w.saturating_sub(4).max(6));
                if let Some(wsplit) = wide.iter().position(|l| matches!(l, RichLine::Divider)) {
                    lines.truncate(split);
                    lines.extend(wide.into_iter().skip(wsplit));
                }
            }
        }
    }

    let line_text = |l: &RichLine| -> String {
        match l {
            RichLine::Divider => String::new(),
            RichLine::Spans(sps) => sps.iter().map(|s| s.text.as_str()).collect::<String>().trim_end().to_string(),
        }
    };
    let line_len = |l: &RichLine| -> usize {
        match l {
            RichLine::Divider => 0,
            RichLine::Spans(_) => display_width(&line_text(l)),
        }
    };

    let mut price_line_idx: Option<usize> = None;
    if cost_str.is_some() {
        if line_len(&lines[0]) + price_w + 2 <= head_w {
            price_line_idx = Some(0);
        } else {
            lines.insert(1, RichLine::Spans(Vec::new()));
            price_line_idx = Some(1);
        }
    }

    // Track `.framed q` quote blocks for right-alignment (`style.css:978-1006`).
    let mut quote_lines = vec![false; lines.len()];
    let mut in_quote = false;
    for (idx, l) in lines.iter().enumerate() {
        match l {
            RichLine::Divider => in_quote = false,
            RichLine::Spans(sps) => {
                let txt = line_text(l);
                let trimmed = txt.trim();
                let all_italic = !sps.is_empty() && sps.iter().all(|s| (s.attr & ATTR_ITALIC) != 0);
                if all_italic && trimmed.starts_with('“') {
                    in_quote = true;
                }
                if in_quote && all_italic {
                    quote_lines[idx] = true;
                } else {
                    in_quote = false;
                }
                if trimmed.ends_with('”') {
                    in_quote = false;
                }
            }
        }
    }

    let mut content_w = if icon.is_some() && indent > 0 { 32 } else { 15 };
    for (i, l) in lines.iter().enumerate() {
        let lw = line_len(l)
            + if i < 2 { indent } else { 0 }
            + if price_line_idx == Some(i) { price_w + 2 } else { 0 };
        content_w = content_w.max(lw);
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (max_w.min(content_w + 4) as i32).min(area.w).max(1);
    let visible = lines
        .len()
        .max(if icon.is_some() && indent > 0 { 2 } else { 1 })
        .min((area.h - 2).max(1) as usize);
    let box_h = (visible as i32 + 2).min(area.h).max(2);

    let tx = if area.left {
        (area.x + area.w - box_w).max(area.x)
    } else {
        (mouse.x - box_w / 2).clamp(area.x, (area.x + area.w - box_w).max(area.x))
    }
    .clamp(0, (sw - box_w).max(0));
    let ty = if area.above {
        (area.y + area.h - box_h).max(area.y)
    } else {
        (mouse.y - 1).clamp(area.y, (area.y + area.h - box_h).max(area.y))
    }
    .clamp(0, (sh - box_h).max(0));

    state.tooltip_rect = Some(PanelRect { x: tx, y: ty, w: box_w, h: box_h });
    if state.tip_last_key != hit.id {
        state.tip_last_key = hit.id.clone();
        state.tip_scroll = 0;
    }
    state.tip_scroll = state.tip_scroll.min(lines.len().saturating_sub(visible));
    let start = state.tip_scroll;
    let bg = if screen.minimal { THEME.bg_tooltip } else { 0x130f0b };
    let has_px = screen.pixels.is_some();

    if screen.minimal {
        screen.draw_box(tx, ty, box_w, box_h, THEME.border_bright, bg, false, None, BRASS);
        if box_h > 2 && box_w > 2 && start == 0 {
            screen.fill_rect(tx + 1, ty + 1, box_w - 2, 1, ' ', BRASS, Some(THEME.bg_panel_alt), 0);
        }
    } else if has_px {
        // REAL `#tooltip.framed` (`style.css:647-751`): `darkNoise.jpg` + `shadedBordersSoft.png` + 9-slice `frameBorder.png`
        screen.draw_framed_box(sprites, tx, ty, box_w, box_h);
    } else {
        screen.draw_box(tx, ty, box_w, box_h, 0xc49952, bg, true, None, MENU.gold);
    }
    if indent > 0 {
        if let Some(ref ic) = icon {
            if start == 0 {
                screen.blit_sprite(ic, (tx + 2) as f64, (ty + 1) as f64, &BlitOpts::default());
            }
        }
    }

    let has_name_class = source.contains("class=\"name\"");
    for row in 0..visible {
        let index = row + start;
        if index >= lines.len() {
            break;
        }
        let lx = tx + 2 + if start == 0 && index < 2 { indent as i32 } else { 0 };
        let lw = (tx + box_w - 2 - lx).max(1);
        let ly = ty + 1 + row as i32;

        if matches!(lines[index], RichLine::Divider) {
            if has_px && !screen.minimal {
                hairline(screen, lx, ly, lw);
            } else if has_px {
                screen.draw_pixel_line(lx as f64, ly as f64, (lx + lw - 1) as f64, ly as f64, 0x886540, false);
            } else {
                screen.draw_h_line(lx, ly, lw, if screen.minimal { THEME.border } else { 0x886540 }, Some(bg), '─');
            }
            continue;
        }

        if price_line_idx == Some(index) {
            if let Some(ref cost) = cost_str {
                let room = (price_w as i32).min(lw);
                let px = (lx + lw - room) as f64;
                if price_icon == "money.png" {
                    draw_price(screen, sprites, px, ly as f64, cost, price_color, room);
                } else if has_px && !screen.minimal && !price_icon.is_empty() {
                    screen.draw_real_price_icon(sprites, price_icon, px - 0.15, ly as f64);
                    label_left(
                        screen,
                        px + 1.85,
                        ly as f64,
                        (room - 2).max(1) as f64,
                        cost,
                        price_color,
                        0.88,
                        1.0,
                        false,
                        true,
                    );
                } else {
                    screen.draw_overlay_text(px, ly as f64, cost, price_color, room as usize, 1.0);
                }
            }
        }

        if screen.minimal {
            if index == 0 && has_name_class {
                screen.draw_text(lx, ly, &line_text(&lines[index]), BRASS, None, ATTR_BOLD, lw as usize);
            } else {
                draw_rich_lines(screen, &lines[index..=index], lx, ly, lw, 1, None, 0);
            }
            continue;
        }
        let text = line_text(&lines[index]);
        if has_px {
            if let Some(tags) = parse_bracket_tags(&text) {
                let mut col = lx;
                for tag in tags {
                    if col >= lx + lw {
                        break;
                    }
                    let n = (display_width(tag) as i32 + 2).min(lx + lw - col);
                    if n < 2 {
                        break;
                    }
                    let (tag_bg, tag_fg) = tag_colors(tag);
                    screen.draw_plate(col as f64, ly as f64, n as usize, tag_bg, 0.86);
                    caption(screen, col as f64, ly as f64, n as f64, tag, tag_fg, 0.84, 1.0, false);
                    col += n + 1;
                }
                continue;
            }
        }
        if index == 0 && has_name_class {
            let name_w = if price_line_idx == Some(0) {
                (lw - price_w as i32 - 1).max(4)
            } else {
                lw
            };
            if has_px {
                label_left(screen, lx as f64, ly as f64, name_w as f64, &text, 0xffffff, 0.98, 1.0, true, true);
            } else {
                screen.draw_overlay_text(lx as f64, ly as f64, &text, MENU.ink, name_w as usize, 1.0);
            }
        } else if let RichLine::Spans(ref sps) = lines[index] {
            let recolored: Vec<RichSpan> = sps
                .iter()
                .map(|sp| RichSpan {
                    text: sp.text.clone(),
                    fg: if (sp.attr & ATTR_ITALIC) != 0 {
                        MENU.muted
                    } else if sp.fg == THEME.text {
                        MENU.ink
                    } else {
                        sp.fg
                    },
                    attr: sp.attr,
                })
                .collect();
            let one = RichLine::Spans(recolored);
            let qx = if quote_lines[index] {
                let ql = line_len(&lines[index]) as i32;
                lx + (lw - ql).max(0)
            } else {
                lx
            };
            let qw = (lx + lw - qx).max(1);
            draw_rich_lines(
                screen,
                std::slice::from_ref(&one),
                qx,
                ly,
                qw,
                1,
                if has_px { None } else { Some(bg) },
                0,
            );
        }
    }

    if lines.len() > visible && box_w >= 8 {
        let hint = "[ / ] scroll";
        let max_hint_w = (box_w - 4).max(1);
        let shown = truncate_text(hint, max_hint_w as usize);
        let hx = (tx + box_w - 2 - display_width(&shown) as i32).max(tx + 2);
        screen.draw_overlay_text(
            hx as f64,
            (ty + box_h - 1) as f64,
            &shown,
            THEME.gold,
            max_hint_w as usize,
            1.0,
        );
    }
}
