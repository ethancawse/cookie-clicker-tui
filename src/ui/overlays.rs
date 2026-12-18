//! Floating objects, notifications, dialogs and tooltips.

use std::sync::Arc;

use cookie_engine::data::{
    Pool, ALL_BGS, ALL_MILKS, DRAGON_AURAS, GIFT_BOX_DESIGNS, GOLDEN_COOKIE_CHOICES,
    JUKEBOX_SOUNDS, UPGRADES,
};
use cookie_engine::state::{achiev_id_by_name, now_ms, Shimmer};
use cookie_engine::GameState;

use crate::tui::richtext::{draw_rich_lines, parse_rich_html, strip_html, RichLine, RichSpan};
use crate::tui::screen::{
    display_width, truncate_text, BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource,
    WheelAction, ATTR_BOLD, ATTR_ITALIC, THEME,
};
use crate::tui::sprites::{Sprite, SpriteAtlas, YOU_GENE_LENS};
use crate::ui::helpers::{ASCENSION_MODES, LANGS, MUSIC_TRACKS};
use crate::ui::menu_style::{
    button, caption, dialog_framed, hairline, label_left, over, section, ButtonOpts, MENU,
};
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
    hit.tooltip = Some(TooltipSource::Static(if s.kind == "reindeer" {
        "<div class=\"name\">Reindeer!</div><div class=\"line\"></div>Click fast to catch this festive reindeer!".to_string()
    } else if s.wrath {
        "<div class=\"name\">Wrath Cookie</div><div class=\"line\"></div><span class=\"red\">Click at your own risk... or reward!</span>".to_string()
    } else {
        "<div class=\"name\">Golden Cookie!</div><div class=\"line\"></div><span class=\"green\">Click before it vanishes!</span>".to_string()
    }));
    hit
}

pub fn render_shimmers(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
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
            10.0
        } else if is_storm {
            6.0
        } else {
            8.0
        };
        let sp_h = if screen.minimal { 1.0 } else { sp_w * aspect };
        let alpha = s.opacity.clamp(0.0, 1.0);
        if alpha < screen.min_sprite_opacity() {
            continue;
        }
        let (mut sx, mut sy) = if is_reindeer {
            // REAL `main.js:5775`: reindeer leaps in from off-left (`-sp_w`) and ALL THE WAY OFF
            // the right edge (`w`) before despawning!
            let progress = if s.dur > 0.0 {
                1.0 - (s.life / (g.fps * s.dur)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let bounce = (s.life * 0.1).sin().abs() * 4.0;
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

        let dur_frames = (s.dur * g.fps).max(1.0);
        let curve = 1.0 - ((s.life / dur_frames) * 2.0 - 1.0).abs().powi(4);
        let scale = if is_reindeer {
            1.0
        } else {
            (0.65 + 0.35 * curve) * s.size_mult.max(0.5)
        };
        let angle = if is_reindeer {
            // REAL `main.js:5775`: `rotate(Math.sin(me.life * 0.2 + 0.3) * 10 deg)`
            ((s.life * 0.2 + 0.3).sin() * 10.0).to_radians()
        } else {
            ((g.t as f64 + s.id as f64 * 17.0) * 0.05).sin() * 0.14
        };
        let size = if is_reindeer {
            sp_w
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
        let height = size * aspect;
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
                    brightness: if hover { 1.2 } else { 1.0 },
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
        let lines = parse_rich_html(&p.text, (w - 6).clamp(20, 44) as usize);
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
        let box_w = (content_w as i32 + 4).min(w - 4);
        let max_lines = lines.len().min(4);
        let box_h = max_lines as i32 + 2;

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
        let text_y = if screen.minimal {
            let x = px as i32 + 1;
            let y = free_overlay_row(screen, x, py as i32 + 1, box_w - 2, max_lines as i32);
            screen.fill_rect(x, y, box_w - 2, max_lines as i32, ' ', THEME.text, Some(THEME.bg_deep), 0);
            y as f64
        } else {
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
                    THEME.gold
                };
                caption(screen, px + 2.0, text_y + r as f64, (box_w - 4) as f64, flat.trim(), fg, 1.0, opacity, false);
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
            let mut out = vec![(0, "Automatic".to_string())];
            for (idx, m) in ALL_MILKS.iter().enumerate().skip(1) {
                if (m.rank as f64) <= g.milk_progress.floor() || m.rank == 0 {
                    out.push((idx as i32, m.name.to_string()));
                }
            }
            out
        }
        "Background selector" => {
            let mut out = vec![(0, "Automatic".to_string())];
            for (idx, b) in ALL_BGS.iter().enumerate().skip(1) {
                out.push((idx as i32, b.name.to_string()));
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
    let box_w = (sw - 4).min(60);
    let box_h = (sh - 4).min(21);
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
    screen.draw_text(bx + 2, ry, &format!("Music: {track_name}"), THEME.cyan, None, ATTR_BOLD, (box_w - 4) as usize);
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
    let mut mx = bx + 2;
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
        hairline(screen, bx + 2, ry - 1, box_w - 4);
    } else {
        screen.draw_h_line(bx + 2, ry - 1, box_w - 4, THEME.border, None, '─');
    }
    screen.draw_text(
        bx + 2,
        ry,
        &format!("SFX ({}/{}): {cur_snd_name}.mp3", cur_snd_idx + 1, sounds.len()),
        THEME.gold,
        None,
        ATTR_BOLD,
        (box_w - 4) as usize,
    );
    ry += 1;

    let s_btns = [
        ("jbSfxPrev", "< Prev", THEME.text_bright, HitAction::JukeboxSetSound(cur_snd_idx as i32 - 1)),
        ("jbSfxPlay", "♪ Play SFX", THEME.green, HitAction::JukeboxSetSound(cur_snd_idx as i32)),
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

    let list_h = (by + box_h - 1 - ry).max(2) as usize;
    let max_scroll = sounds.len().saturating_sub(list_h);
    let cur_scroll = state.scroll_get("jukebox").min(max_scroll);
    state.scroll_set("jukebox", cur_scroll);

    let mut jscroll = HitRegion::new("jukeboxScroll", bx + 1, ry, box_w - 2, list_h as i32, 88);
    jscroll.on_wheel = Some(WheelAction::Scroll {
        key: "jukebox".into(),
        step: 2,
        max: max_scroll,
    });
    screen.add_hit(jscroll);

    let mouse = state.mouse;
    let list_w = if sounds.len() > list_h { box_w - 5 } else { box_w - 4 };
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
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel {
                ("jbSel", [54, 42, 22, 180])
            } else if hover {
                ("jbHov", [40, 34, 28, 160])
            } else {
                ("jbRow", [10, 10, 10, 110])
            };
            screen.paint_rgba_surface(bx + 2, row_y, list_w, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, row_y, list_w, 1, ' ', THEME.text, Some(bg), 0);
        }
        screen.draw_text(
            bx + 3,
            row_y,
            &format!("{}{:>2}. {s_name}.mp3", if is_sel { "♪ " } else { "  " }, idx + 1),
            if is_sel { THEME.gold } else { THEME.text_bright },
            tbg,
            if is_sel { ATTR_BOLD } else { 0 },
            (list_w - 2).max(1) as usize,
        );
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
    let box_w = (sw - 4).min(52);
    let max_list_h = (sh - 10).clamp(4, 14) as usize;
    let box_h = (sh - 4).min(if choices.is_empty() {
        7
    } else {
        choices.len().min(max_list_h) as i32 + 4
    });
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

    let mut cscroll = HitRegion::new("choiceSelScroll", bx + 1, list_y, box_w - 2, list_h as i32, 88);
    cscroll.on_wheel = Some(WheelAction::Scroll {
        key: "choiceSel".into(),
        step: 1,
        max: max_scroll,
    });
    screen.add_hit(cscroll);

    let mouse = state.mouse;
    for i in 0..list_h {
        let idx = cur_scroll + i;
        if idx >= choices.len() {
            break;
        }
        let (cid, cname) = &choices[idx];
        let ry = list_y + i as i32;
        let is_sel = *cid == g.choice_selector_selected;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + box_w - 2;
        let bg = if is_sel {
            THEME.bg_active
        } else if hover {
            THEME.bg_hover
        } else {
            THEME.bg_panel
        };
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel {
                ("chSel", [54, 42, 22, 180])
            } else if hover {
                ("chHov", [40, 34, 28, 160])
            } else {
                ("chRow", [10, 10, 10, 110])
            };
            screen.paint_rgba_surface(bx + 2, ry, box_w - 4, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, ry, box_w - 4, 1, ' ', THEME.text, Some(bg), 0);
        }
        screen.draw_text(
            bx + 3,
            ry,
            &format!("{}{cname}", if is_sel { "* " } else { "  " }),
            if is_sel { THEME.gold } else { THEME.text_bright },
            tbg,
            if is_sel { ATTR_BOLD } else { 0 },
            (box_w - 6).max(1) as usize,
        );
        let mut rhit = HitRegion::new(format!("choicePick-{cid}"), bx + 2, ry, box_w - 4, 1, 89);
        rhit.on_click = Some(HitAction::ChoicePick(uid, *cid));
        screen.add_hit(rhit);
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
    if g.notes.is_empty() {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mouse = state.mouse;
    let has_px = screen.pixels.is_some();

    let toast_w = ((sw as f64 * 0.42).floor() as i32).clamp(24, 54).min((sw - 2).max(10));
    let tx = (sw - toast_w) / 2;
    let mut ty = (sh - 2).max(1);

    if g.notes.len() > 1 {
        let lbl = format!(" Close all ({}) ", g.notes.len());
        let cw = lbl.len() as i32;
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
        let box_h = 4;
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
        } else {
            screen.draw_box(tx, ty, toast_w, box_h, border_col, toast_bg, false, None, MENU.gold);
        }

        if let Some(sp) = sp {
            screen.blit_sprite(
                &sp,
                tx as f64 + if has_px { 1.5 } else { 2.0 },
                (ty + 1) as f64,
                &BlitOpts {
                    brightness: if hover { 1.15 } else { 1.0 },
                    ..Default::default()
                },
            );
        }

        let first = if has_px {
            ty as f64 + if body.len() > 1 { 0.45 } else { 0.85 }
        } else {
            ty as f64
        };
        if has_px {
            screen.draw_overlay_text(text_x as f64, first, &title, MENU.gold, text_w.saturating_sub(3).max(4), 1.0);
        } else {
            let t = format!(" {} ", truncate_text(&title, (toast_w - 8).max(4) as usize));
            let fg = if screen.minimal { THEME.gold } else { MENU.gold };
            screen.draw_text(tx + 2, ty, &t, fg, Some(toast_bg), ATTR_BOLD, (toast_w - 6) as usize);
        }
        for (k, line) in body.iter().enumerate() {
            screen.draw_overlay_text(
                text_x as f64,
                first + 1.0 + k as f64,
                line,
                if screen.minimal { THEME.text } else if k > 0 { MENU.ink } else { 0xffffff },
                text_w,
                1.0,
            );
        }

        let close_x = tx + toast_w - 4;
        let hot = mouse.y == ty && mouse.x >= close_x && mouse.x < close_x + 3;
        if has_px {
            caption(screen, close_x as f64, ty as f64 + 0.28, 3.0, "x", if hot { 0xffffff } else { MENU.red }, 1.0, 1.0, false);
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
    if !g.sesame || !state.show_sesame {
        return;
    }
    let w = 60.min(screen.width as i32 - 4);
    let h = 22.min(screen.height as i32 - 4);
    let (x, y) = (2, 2);

    let bg = if screen.minimal { THEME.bg_panel } else { THEME.bg_modal };
    if !screen.minimal && screen.pixels.is_some() {
        dialog_framed(screen, sprites, state, x, y, w, h, "Open Sesame (Dev Tools)", "sesameClose", Some(HitAction::SesameClose), 96);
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
    button(
        screen,
        state,
        x + 2,
        y + 1,
        15,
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
    button(
        screen,
        state,
        x + 18,
        y + 1,
        20,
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

    let mut ay = y + 3;
    let mut ax = x + 2;
    for (i, (lbl, act_key)) in actions.into_iter().enumerate() {
        let bw = (lbl.len() as i32 + 2).min(w - 4);
        if ax + bw > x + w - 2 {
            ax = x + 2;
            ay += if screen.minimal { 1 } else { 2 };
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
                fg: Some(if is_danger { THEME.red } else { THEME.gold }),
                on_click: Some(HitAction::SesameAction(act_key)),
                ..Default::default()
            },
        );
        ax += bw + 1;
    }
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
    if !g.timedout {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("sleepBackdrop", 0, 0, sw, sh, 97);
    back.on_click = Some(HitAction::ResumeSleep);
    screen.add_hit(back);

    let box_w = (sw - 4).min(58);
    let box_h = 9;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Sleep Mode", "", None, 98);

    let msg = match (screen.minimal, g.has("Twin Gates of Transcendence")) {
        (true, true) => "Sleeping. Your bakery is earning offline CpS.",
        (true, false) => "Sleeping to save resources while inactive.",
        (false, true) => "Cookie Clicker is in sleep mode and generating offline CpS.",
        (false, false) => "Cookie Clicker is in sleep mode to save resources while inactive.",
    };
    screen.draw_centered(bx + 2, by + 2, box_w - 4, msg, THEME.text_bright, None, 0);
    screen.draw_centered(
        bx + 2,
        by + 4,
        box_w - 4,
        "Click below or press Space / Enter to resume.",
        THEME.text_muted,
        None,
        ATTR_ITALIC,
    );
    let btn_w = 16;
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
            fg: Some(THEME.green),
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
    let bg = match (screen.minimal, focused) {
        (true, true) => THEME.bg_hover,
        (true, false) => THEME.bg_deep,
        (false, true) => 0x372619,
        (false, false) => MENU.well,
    };
    screen.fill_rect(x, y, w, 1, ' ', THEME.text_bright, Some(bg), 0);
    let inner_w = (w - 2).max(4) as usize;
    let chars: Vec<char> = value.chars().collect();
    let cur = cursor.min(chars.len());
    let offset = if chars.len() > inner_w.saturating_sub(1) {
        cur.saturating_sub(inner_w.saturating_sub(2))
    } else {
        0
    };
    let display: String = chars.iter().skip(offset).take(inner_w).collect();
    if value.is_empty() && !placeholder.is_empty() {
        let fg = if screen.minimal { THEME.text_muted } else { THEME.text_dim };
        screen.draw_text(x + 1, y, placeholder, fg, Some(bg), ATTR_ITALIC, inner_w);
    } else {
        screen.draw_text(x + 1, y, &display, THEME.text_bright, Some(bg), 0, inner_w);
    }
    if focused {
        let rel = cur.saturating_sub(offset).min(inner_w.saturating_sub(1));
        let cx = x + 1 + rel as i32;
        let ch_at = chars.get(cur).copied().unwrap_or(' ');
        screen.set_cell(cx, y, ch_at, THEME.bg_deep, Some(THEME.gold), ATTR_BOLD);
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
    let box_w = ((sw as f64 * 0.62).floor() as i32).clamp(min_w, 68).min((sw - 2).max(12));
    let inner_w = (box_w - 4).max(12) as usize;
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

    let gene_export = prompt.id == "YouExport";
    let has_input = state.prompt_input.editable || gene_export || prompt.id == "ExportSave";
    let extra_input_h = if has_input { 4 } else { 0 };
    let max_body_h = (body_lines.len() as i32).min((sh - 12 - extra_input_h).max(3)).max(3);
    let box_h = (max_body_h + extra_input_h + 6).min(sh - 2);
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
            screen.draw_text(bx + 2, cy, &truncate_text(&preview, inner_w), THEME.cyan, Some(0x081018), 0, inner_w);
            cy += 1;
            button(
                screen,
                state,
                bx + 2,
                cy,
                20,
                "Copy to Clipboard",
                ButtonOpts {
                    id: "exportCopyClip".into(),
                    z: 101,
                    fg: Some(THEME.green),
                    on_click: Some(HitAction::ExportCopyClip),
                    ..Default::default()
                },
            );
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
            button(
                screen,
                state,
                ix,
                cy,
                19,
                "Paste Clipboard",
                ButtonOpts {
                    id: "importPasteClip".into(),
                    z: 101,
                    fg: Some(THEME.cyan),
                    on_click: Some(HitAction::ImportPasteClip),
                    ..Default::default()
                },
            );
            ix += 20;
            if ix + 15 < bx + box_w - 2 {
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
            if state.has_steam_save && ix + 13 < bx + box_w - 2 {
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
            screen.draw_text(bx + 2, cy, &state.prompt_input.value, THEME.cyan, None, 0, inner_w);
            button(
                screen,
                state,
                bx + 2,
                cy + 1,
                15,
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
                fg: Some(if is_focused { THEME.gold } else { *fg }),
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
    let box_w = (sw - 4).min(60);
    let box_h = 15;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Send a Gift (Wrapping Paper)", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    let p = &state.prompt_input;
    let amount_label = if screen.minimal { "Cookies (1-1000)" } else { "Cookies to wrap (1 - 1000): [Tab switches field]" };
    screen.draw_text(bx + 2, by + 2, amount_label, THEME.text_muted, None, 0, (box_w - 4) as usize);
    draw_text_input_box(screen, bx + 2, by + 3, 18, &p.amount, if p.field == 0 { p.cursor } else { 0 }, "1..1000", p.field == 0);
    let mut f0 = HitRegion::new("giftAmountFocus", bx + 2, by + 3, 18, 1, 101);
    f0.on_click = Some(HitAction::GiftSendField(0));
    screen.add_hit(f0);

    let d_x = bx + 23;
    let designs = GIFT_BOX_DESIGNS;
    let design = p.box_idx % designs.len();
    screen.draw_text(
        d_x,
        by + 2,
        &format!("Box design ({}/{}):", design + 1, designs.len()),
        THEME.text_muted,
        None,
        0,
        (box_w - 25).max(8) as usize,
    );
    if screen.minimal {
        screen.draw_text(d_x, by + 3, &format!("#{:02}", design + 1), THEME.gold, None, ATTR_BOLD, 4);
        screen.draw_text(bx + 2, by + 4, "Tab: switch fields", THEME.text_muted, None, 0, 20);
    } else if let Some(sp) = sprites.get_icon(designs[design], 4.0, 2.0) {
        screen.blit_sprite(&sp, d_x as f64, (by + 3) as f64, &BlitOpts::default());
    }
    button(screen, state, d_x + 5, by + 3, 5, " < ", ButtonOpts { id: "giftBoxPrev".into(), z: 101, on_click: Some(HitAction::GiftBoxStep(-1)), ..Default::default() });
    button(screen, state, d_x + 11, by + 3, 5, " > ", ButtonOpts { id: "giftBoxNext".into(), z: 101, on_click: Some(HitAction::GiftBoxStep(1)), ..Default::default() });

    screen.draw_text(bx + 2, by + 6, &format!("Optional message ({}/100 chars):", p.message.chars().count()), THEME.text_muted, None, 0, (box_w - 4) as usize);
    draw_text_input_box(screen, bx + 2, by + 7, box_w - 4, &p.message, if p.field == 1 { p.cursor } else { 0 }, "Write a nice note...", p.field == 1);
    let mut f1 = HitRegion::new("giftMsgFocus", bx + 2, by + 7, box_w - 4, 1, 101);
    f1.on_click = Some(HitAction::GiftSendField(1));
    screen.add_hit(f1);

    if !p.error.is_empty() {
        screen.draw_text(bx + 2, by + 9, &p.error, THEME.red, None, ATTR_BOLD, (box_w - 4) as usize);
    } else if screen.minimal {
        screen.draw_text(bx + 2, by + 9, "Share a code. 1 gift per hour. Expires in 2 days.", THEME.text_muted, None, 0, (box_w - 4) as usize);
    } else {
        screen.draw_text(bx + 2, by + 9, "Generates a shareable gift code (1 per hour; expires in 2 days).", THEME.text_dim, None, 0, (box_w - 4) as usize);
    }

    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 14, "* Wrap Gift", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::GiftSendWrap), ..Default::default() });
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_gift_send_ready_prompt(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).min(62);
    let box_h = 11;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Gift Wrapped & Ready!", "promptCloseX", Some(HitAction::ClosePrompt), 101);
    if screen.minimal {
        screen.draw_text(bx + 2, by + 2, "Copy this gift code to share it:", THEME.text, None, ATTR_BOLD, (box_w - 4) as usize);
    } else if let Some(sp) = sprites.get_icon([34, 6], 4.0, 2.0) {
        screen.blit_sprite(&sp, (bx + 2) as f64, (by + 2) as f64, &BlitOpts::default());
    }
    if !screen.minimal {
        screen.draw_text(bx + 7, by + 2, "Here's your gift code! Copy it to share:", THEME.text_bright, None, ATTR_BOLD, (box_w - 9) as usize);
    }
    let mut code = state.prompt_input.value.as_str();
    let width = (box_w - 4) as usize;
    let rows = if screen.minimal { 3..=7 } else { 5..=5 };
    let bg = if screen.minimal { THEME.bg_deep } else { 0x081018 };
    for row in rows {
        // Generated codes are base64. Keep the final line truncated for long messages.
        let end = if row == 7 || !screen.minimal { code.len() } else { width.min(code.len()) };
        screen.draw_text(bx + 2, by + row, &code[..end], THEME.cyan, Some(bg), 0, width);
        code = &code[end..];
        if code.is_empty() {
            break;
        }
    }
    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 18, "Copy Gift Code", ButtonOpts { id: "giftCopyCode".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::GiftCopyCode), ..Default::default() });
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
    let box_w = (sw - 4).min(60);
    let box_h = 12;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Redeem a Gift", "promptCloseX", Some(HitAction::ClosePrompt), 101);
    let p = &state.prompt_input;
    let valid = !p.value.trim().is_empty() && g.decode_gift_code(&p.value).is_ok();
    let hint = if screen.minimal { "Paste a gift code with Ctrl+V or Paste Clipboard:" } else { "Paste a Cookie Clicker gift code (Ctrl+V or Paste button):" };
    screen.draw_text(bx + 2, by + 2, hint, THEME.text_muted, None, 0, (box_w - 4) as usize);
    draw_text_input_box(screen, bx + 2, by + 3, box_w - 4, &p.value, p.cursor, "Paste gift code...", true);

    if !p.error.is_empty() {
        screen.draw_text(bx + 2, by + 5, &p.error, THEME.red, None, ATTR_BOLD, (box_w - 4) as usize);
    } else if valid {
        screen.draw_text(bx + 2, by + 5, "Valid gift code! Click Redeem or press Enter.", THEME.green, None, ATTR_BOLD, (box_w - 4) as usize);
    } else {
        let fg = if screen.minimal { THEME.text_muted } else { THEME.text_dim };
        screen.draw_text(bx + 2, by + 5, "You can redeem one gift per hour.", fg, None, 0, (box_w - 4) as usize);
    }

    button(screen, state, bx + 2, by + 7, 19, "Paste Clipboard", ButtonOpts { id: "giftPasteClip".into(), z: 101, fg: Some(THEME.cyan), on_click: Some(HitAction::GiftRedeemPaste), ..Default::default() });
    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 12, "Redeem", ButtonOpts { id: "promptBtn-0".into(), z: 101, disabled: !valid, fg: Some(if valid { THEME.green } else { THEME.text_dim }), on_click: Some(HitAction::GiftRedeemSubmit), ..Default::default() });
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
    let box_w = (sw - 4).min(58);
    let box_h = (sh - 4).min((keys.len() as i32 + 7).clamp(9, 18));
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;

    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &format!("Mod Save Data ({})", keys.len()), "promptCloseX", Some(HitAction::ClosePrompt), 101);
    if keys.is_empty() {
        screen.draw_centered(bx + 2, by + 3, box_w - 4, "No mod data present in your save.", THEME.text_muted, None, 0);
    } else {
        let list_y = by + 2;
        let list_h = (box_h - 5).max(1) as usize;
        let max_scroll = keys.len().saturating_sub(list_h);
        state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
        let mut mscroll = HitRegion::new("modScroll", bx, list_y, box_w, list_h as i32, 100);
        mscroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 1, max: max_scroll });
        screen.add_hit(mscroll);
        for i in 0..list_h {
            let idx = state.prompt_input.scroll + i;
            if idx >= keys.len() {
                break;
            }
            let mk = keys[idx];
            let ry = list_y + i as i32;
            let len = g.mod_save_data.get(mk).map(|s| s.len()).unwrap_or(0);
            screen.draw_text(bx + 2, ry, &format!("{mk} ({len} chars)"), THEME.text_bright, None, 0, (box_w - 12).max(4) as usize);
            button(screen, state, bx + box_w - 8, ry, 6, "Del", ButtonOpts { id: format!("modDel-{idx}"), z: 101, fg: Some(THEME.red), on_click: Some(HitAction::ModDelete(mk.clone())), ..Default::default() });
        }
    }
    let btn_y = by + box_h - 2;
    if !keys.is_empty() {
        button(screen, state, bx + 2, btn_y, 14, "Delete All", ButtonOpts { id: "modDelAll".into(), z: 101, fg: Some(THEME.red), on_click: Some(HitAction::ModDeleteAll), ..Default::default() });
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
    let box_w = (sw - 4).min(62);
    let box_h = (sh - 4).min(22);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    const ROMAN: [&str; 5] = ["I", "II", "III", "IV", "V"];
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &format!("Permanent Upgrade Slot {}", ROMAN[slot]), "permaCloseX", Some(HitAction::ClosePrompt), 101);

    let cur_sel_id = g.selecting_permanent_upgrade;
    let cur_name = if cur_sel_id >= 0 && (cur_sel_id as usize) < UPGRADES.len() {
        UPGRADES[cur_sel_id as usize].name
    } else {
        "(None)"
    };
    screen.draw_text(bx + 2, by + 2, &format!("Selected: {cur_name}"), THEME.gold, None, ATTR_BOLD, (box_w - 4) as usize);

    let list_y = by + 4;
    let list_h = (box_h - 7).max(3) as usize;
    let max_scroll = list.len().saturating_sub(list_h);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
    let mut pscroll = HitRegion::new("permaScroll", bx + 1, list_y, box_w - 2, list_h as i32, 100);
    pscroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 2, max: max_scroll });
    screen.add_hit(pscroll);

    let mouse = state.mouse;
    for i in 0..list_h {
        let idx = state.prompt_input.scroll + i;
        if idx >= list.len() {
            break;
        }
        let uid = list[idx];
        let u = &UPGRADES[uid];
        let ry = list_y + i as i32;
        let is_sel = uid as i32 == cur_sel_id;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + box_w - 3;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel { ("pmSel", [54, 42, 22, 180]) } else if hover { ("pmHov", [40, 34, 28, 160]) } else { ("pmRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, ry, box_w - 5, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, ry, box_w - 5, 1, ' ', THEME.text, Some(bg), 0);
        }
        screen.draw_text(bx + 3, ry, &format!("{}{}", if is_sel { "* " } else { "  " }, u.name), if is_sel { THEME.gold } else { THEME.text_bright }, tbg, if is_sel { ATTR_BOLD } else { 0 }, (box_w - 7) as usize);
        let mut phit = HitRegion::new(format!("permaPick-{uid}"), bx + 2, ry, box_w - 5, 1, 101);
        phit.on_click = Some(HitAction::PermaPick(uid, slot));
        phit.tooltip = Some(TooltipSource::Upgrade(uid, "stats"));
        screen.add_hit(phit);
    }
    if list.len() > list_h {
        screen.draw_scrollbar(bx + box_w - 2, list_y, list_h as i32, state.prompt_input.scroll, list.len(), list_h);
    }

    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 12, "Confirm", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::PermaConfirm(slot)), ..Default::default() });
    button(screen, state, bx + 15, btn_y, 10, "Clear", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::PermaClear(slot)), ..Default::default() });
    button(screen, state, bx + 26, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-2".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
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
    let box_w = (sw - 4).min(62);
    let box_h = (sh - 4).min(22);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    let title = if slot == 1 { "Set Dragon's Secondary Aura" } else { "Set Dragon's Aura" };
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, title, "auraCloseX", Some(HitAction::ClosePrompt), 101);

    let cur_aura = &DRAGON_AURAS[g.selecting_dragon_aura.min(DRAGON_AURAS.len() - 1)];
    screen.draw_text(bx + 2, by + 2, &format!("Selected: {}", cur_aura.name), THEME.gold, None, ATTR_BOLD, (box_w - 4) as usize);
    screen.draw_text(bx + 2, by + 3, &strip_html(cur_aura.desc), THEME.cyan, None, 0, (box_w - 4) as usize);

    let list_y = by + 5;
    let list_h = (box_h - 8).max(3) as usize;
    let max_scroll = auras.len().saturating_sub(list_h);
    state.prompt_input.scroll = state.prompt_input.scroll.min(max_scroll);
    let mut ascroll = HitRegion::new("auraScroll", bx + 1, list_y, box_w - 2, list_h as i32, 100);
    ascroll.on_wheel = Some(WheelAction::Scroll { key: "__prompt__".into(), step: 2, max: max_scroll });
    screen.add_hit(ascroll);

    let mouse = state.mouse;
    for i in 0..list_h {
        let idx = state.prompt_input.scroll + i;
        if idx >= auras.len() {
            break;
        }
        let id = auras[idx];
        let aura = &DRAGON_AURAS[id];
        let ry = list_y + i as i32;
        let is_sel = id == g.selecting_dragon_aura;
        let hover = mouse.y == ry && mouse.x >= bx + 2 && mouse.x < bx + box_w - 3;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel { ("auSel", [54, 42, 22, 180]) } else if hover { ("auHov", [40, 34, 28, 160]) } else { ("auRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, ry, box_w - 5, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, ry, box_w - 5, 1, ' ', THEME.text, Some(bg), 0);
        }
        screen.draw_text(bx + 3, ry, &format!("{}{}", if is_sel { "* " } else { "  " }, aura.name), if is_sel { THEME.gold } else { THEME.text_bright }, tbg, if is_sel { ATTR_BOLD } else { 0 }, (box_w - 7) as usize);
        let mut ahit = HitRegion::new(format!("auraPick-{id}"), bx + 2, ry, box_w - 5, 1, 101);
        ahit.on_click = Some(HitAction::AuraPick(id, slot));
        ahit.tooltip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">{}</div><div class=\"line\"></div>{}",
            aura.name, aura.desc
        )));
        screen.add_hit(ahit);
    }

    let btn_y = by + box_h - 2;
    let cur_slot_val = if slot == 0 { g.dragon_aura } else { g.dragon_aura2 };
    let costs_building = g.selecting_dragon_aura != cur_slot_val;
    button(
        screen,
        state,
        bx + 2,
        btn_y,
        26,
        if costs_building { "Confirm (-1 top building)" } else { "Confirm (free)" },
        ButtonOpts {
            id: "promptBtn-0".into(),
            z: 101,
            fg: Some(THEME.green),
            on_click: Some(HitAction::AuraConfirm(slot)),
            ..Default::default()
        },
    );
    button(screen, state, bx + 30, btn_y, 10, "Cancel", ButtonOpts { id: "promptBtn-1".into(), z: 101, fg: Some(THEME.text_muted), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_pick_challenge_prompt(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).min(56);
    let box_h = (sh - 4).min((ASCENSION_MODES.len() as i32 * 3 + 5).max(10));
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let has_px = !screen.minimal && screen.pixels.is_some();
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Select Challenge Mode", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    let mouse = state.mouse;
    let mut cy = by + 2;
    for (mode_id, &(name, desc)) in ASCENSION_MODES.iter().enumerate() {
        if cy + 2 > by + box_h - 2 {
            break;
        }
        let is_sel = g.next_ascension_mode as usize == mode_id;
        let hover = mouse.y >= cy && mouse.y < cy + 2 && mouse.x >= bx + 2 && mouse.x < bx + box_w - 2;
        let bg = if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else { THEME.bg_panel };
        let tbg = if has_px { None } else { Some(bg) };
        if has_px {
            let (tag, rgba) = if is_sel { ("chmSel", [54, 42, 22, 180]) } else if hover { ("chmHov", [40, 34, 28, 160]) } else { ("chmRow", [10, 10, 10, 110]) };
            screen.paint_rgba_surface(bx + 2, cy, box_w - 4, 2, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(bx + 2, cy, box_w - 4, 2, ' ', THEME.text, Some(bg), 0);
        }
        screen.draw_text(bx + 3, cy, &format!("{}{name}", if is_sel { "* " } else { "  " }), if is_sel { THEME.gold } else { THEME.text_bright }, tbg, ATTR_BOLD, (box_w - 6) as usize);
        screen.draw_text(bx + 5, cy + 1, desc, THEME.text_muted, tbg, 0, (box_w - 8) as usize);
        let mut chit = HitRegion::new(format!("challengePick-{mode_id}"), bx + 2, cy, box_w - 4, 2, 101);
        chit.on_click = Some(HitAction::ChallengeModePick(mode_id as u8));
        screen.add_hit(chit);
        cy += 3;
    }
    button(screen, state, bx + box_w / 2 - 5, by + box_h - 2, 10, "Confirm", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

fn render_change_lang_prompt(
    screen: &mut ScreenBuffer,
    state: &UiState,
    sprites: &mut SpriteAtlas,
    prompt: &cookie_engine::state::PromptState,
) {
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let box_w = (sw - 4).min(54);
    let box_h = (sh - 4).min(LANGS.len().div_ceil(2) as i32 + 5);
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

    let col_w = (box_w - 4) / 2;
    for (i, &(code, name)) in LANGS.iter().enumerate() {
        let r = (i / 2) as i32;
        let c = (i % 2) as i32;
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
            col_w - 1,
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
    let box_w = (sw - 4).min(48);
    let box_h = 14;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, "Customize Your Clones", "promptCloseX", Some(HitAction::ClosePrompt), 101);

    if screen.minimal {
        let genes = format!("Gene code: {}", g.you_customizer.save());
        screen.draw_centered(bx + 2, by + 10, box_w - 4, &genes, THEME.cyan, None, 0);
    } else if let Some(sp) = sprites.get_clone(g, 12.0, 6.0) {
        screen.blit_sprite(&sp, (bx + box_w - 20) as f64, (by + 2) as f64, &BlitOpts::default());
    }
    const ROWS: [&str; 7] = ["Hair", "Hair color", "Skin color", "Head shape", "Face", "Extra-A", "Extra-B"];
    for (idx, label) in ROWS.iter().enumerate() {
        let ry = by + 2 + idx as i32;
        let val = g.you_customizer.genes[idx] + 1;
        button(screen, state, bx + 2, ry, 5, " < ", ButtonOpts { id: format!("youGeneL-{idx}"), z: 101, on_click: Some(HitAction::YouGeneStep(idx, -1)), ..Default::default() });
        if screen.minimal {
            let choice = format!("{label:<12} {val:>2} of {:>2}", YOU_GENE_LENS[idx]);
            screen.draw_centered(bx + 8, ry, box_w - 16, &choice, THEME.text, None, ATTR_BOLD);
        } else {
            screen.draw_centered(bx + 8, ry, (box_w - 28).max(8), &format!("{label}: #{val}"), THEME.text_bright, None, ATTR_BOLD);
        }
        button(screen, state, bx + box_w - 7, ry, 5, " > ", ButtonOpts { id: format!("youGeneR-{idx}"), z: 101, on_click: Some(HitAction::YouGeneStep(idx, 1)), ..Default::default() });
    }

    let btn_y = by + box_h - 2;
    button(screen, state, bx + 2, btn_y, 10, "Random", ButtonOpts { id: "youRand".into(), z: 101, fg: Some(THEME.cyan), on_click: Some(HitAction::YouRandomize), ..Default::default() });
    button(screen, state, bx + 13, btn_y, 10, "Export", ButtonOpts { id: "youExp".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::YouExport), ..Default::default() });
    button(screen, state, bx + 24, btn_y, 10, "Import", ButtonOpts { id: "youImp".into(), z: 101, fg: Some(THEME.amber), on_click: Some(HitAction::YouImport), ..Default::default() });
    button(screen, state, bx + box_w - 10, btn_y, 8, "Done", ButtonOpts { id: "promptBtn-0".into(), z: 101, fg: Some(THEME.green), on_click: Some(HitAction::ClosePrompt), ..Default::default() });
}

/* ============================================================================
   6. CUSTOM SAVE/LOAD FILE MODAL
   ============================================================================ */

pub fn render_custom_modal(
    screen: &mut ScreenBuffer,
    state: &UiState,
    sprites: &mut SpriteAtlas,
) {
    let Some(ref m) = state.custom_modal else {
        return;
    };
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("customModalBg", 0, 0, sw, sh, 101);
    back.barrier = true;
    back.on_click = Some(HitAction::Noop);
    screen.add_hit(back);

    let box_w = (sw - 4).min(68);
    let box_h = 9;
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    dialog_framed(screen, sprites, state, bx, by, box_w, box_h, &m.title, "customModalX", Some(HitAction::CustomModalCancel), 103);

    let hint = if m.mode == "loadFile" {
        "Load a .txt or .cki save"
    } else {
        "Save a copy to a .txt or .cki file"
    };
    screen.draw_text(bx + 2, by + 2, hint, THEME.text_muted, None, 0, (box_w - 4) as usize);
    draw_text_input_box(screen, bx + 2, by + 3, box_w - 4, &m.value, m.cursor, "C:\\path\\to\\save.txt", true);
    if !m.error.is_empty() {
        screen.draw_text(bx + 2, by + 5, &m.error, THEME.red, None, ATTR_BOLD, (box_w - 4) as usize);
    }

    let btn_y = by + box_h - 2;
    let act_lbl = if m.mode == "saveFile" { "Save File" } else { "Load File" };
    button(screen, state, bx + 2, btn_y, 13, act_lbl, ButtonOpts { id: "customModalConfirm".into(), z: 103, fg: Some(THEME.green), on_click: Some(HitAction::CustomModalConfirm), ..Default::default() });
    if m.mode == "loadFile" && state.has_steam_save {
        let steam_y = if box_w < 49 { btn_y - 1 } else { btn_y };
        let sx = bx + 2 + if steam_y == btn_y { 14 } else { 0 };
        button(screen, state, sx, steam_y, 20, "Use Steam save.cki", ButtonOpts { id: "customModalSteam".into(), z: 103, fg: Some(THEME.amber), on_click: Some(HitAction::CustomModalUseSteam), ..Default::default() });
    }
    button(screen, state, bx + box_w - 12, btn_y, 10, "Cancel", ButtonOpts { id: "customModalCancel".into(), z: 103, fg: Some(THEME.text_muted), on_click: Some(HitAction::CustomModalCancel), ..Default::default() });
}

/* ============================================================================
   7. HELP & SHORTCUTS OVERLAY
   ============================================================================ */

pub fn render_help_overlay(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    sprites: &mut SpriteAtlas,
) {
    if !state.show_help {
        return;
    }
    let sw = screen.width as i32;
    let sh = screen.height as i32;
    let mut back = HitRegion::new("helpBg", 0, 0, sw, sh, 104);
    back.on_click = Some(HitAction::HelpClose);
    screen.add_hit(back);

    const TIPS: &[(&str, &str)] = &[
        ("Left Click", "Click Cookie, Golden/Wrath Cookies, Wrinklers, Store, Menus, Minigames"),
        ("Right Click", "Quick-sell 1 building in Store · Unslot spirit in Pantheon"),
        ("Shift + Click", "Buy or sell 100 · Vault an upgrade · Plant multiple seeds"),
        ("Ctrl + Click", "Buy or sell 10 · Harvest one species in the Garden"),
        ("Drag & Drop", "Drag spirits to sockets in Pantheon · Pan Ascension constellation"),
        ("Mouse Wheel", "Scroll panels/lists · Zoom Ascension · Click cookie (Trigger finger)"),
        ("Space / Enter", "Click the Big Cookie (or confirm focused Prompt button)"),
        ("Ctrl+S / S", "Save game immediately (autosaves every 60s)"),
        ("Ctrl+O / E", "Import Save (Ctrl+O) · Export Save (E / Ctrl+E)"),
        ("O / T / I / A", "Options · Stats (Tab cycles tabs) · Info · Legacy / Ascend"),
        ("N / G / U", "Rename Bakery · Pop active Golden Cookie/Reindeer · Harvest Lump"),
        ("B / C / M", "Toggle Buy/Sell · Toggle Store Cards/List · Mute/Unmute SFX"),
        ("1 / 2 / 3 / 4", "Toggle Garden / Stock Market / Pantheon / Grimoire (when Lv.1+)"),
        ("Up/Dn/PgUp/Dn", "Scroll active panel/menu/store (or pan Ascension map)"),
        ("Tab / Esc", "Cycle menu sections or prompt buttons · Close a menu"),
        ("F6", "Cycle the resolution for Full mode"),
        ("F7", "Toggle Full / Minimal display"),
        ("Ctrl+L", "Redraw screen. [ and ] scroll tooltips"),
        ("Hover X/V/Z", "Shift / Ctrl / both + click without holding keys"),
        ("? / F1 / Q", "Show help · Q saves and quits during play"),
    ];

    enum HelpRow {
        Sec(&'static str),
        Item(&'static str, RichLine),
    }

    let box_w = (sw - 4).min(78);
    let mut rows: Vec<HelpRow> = Vec::new();
    for (idx, &(key, desc)) in TIPS.iter().enumerate() {
        match idx {
            0 => rows.push(HelpRow::Sec("Mouse")),
            6 => rows.push(HelpRow::Sec("Bakery")),
            13 => rows.push(HelpRow::Sec("Navigation")),
            _ => {}
        }
        let lines = parse_rich_html(desc, (box_w - 21).max(12) as usize);
        for (i, ln) in lines.into_iter().enumerate() {
            rows.push(HelpRow::Item(if i == 0 { key } else { "" }, ln));
        }
    }

    let box_h = (sh - 2).min(rows.len() as i32 + 5);
    let bx = (sw - box_w) / 2;
    let by = (sh - box_h) / 2;
    let height = (box_h - 5).max(1) as usize;
    let limit = rows.len().saturating_sub(height);
    let cur = state.scroll_get("help").min(limit);
    state.scroll_set("help", cur);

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
            HelpRow::Sec(t) => section(screen, bx + 1, ry, box_w - 2, t, None),
            HelpRow::Item(k, ln) => {
                screen.draw_text(bx + 2, ry, k, if screen.minimal { THEME.gold } else { MENU.gold }, None, ATTR_BOLD, 14);
                draw_rich_lines(screen, std::slice::from_ref(ln), bx + 18, ry, box_w - 21, 1, None, 0);
            }
        }
    }
    screen.draw_scrollbar(bx + box_w - 2, by + 2, height as i32, cur, rows.len(), height);

    let y_btn = by + box_h - 2;
    if limit > 0 {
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

fn extract_price_span(html: &str) -> Option<(String, String, String)> {
    if html.contains("id=\"tooltipLevel\"") {
        return None;
    }
    let lower = html.to_lowercase();
    let mut off = 0;
    while let Some(pos) = lower[off..].find("<span ") {
        let start = off + pos;
        let rest = &html[start..];
        let Some(gt) = rest.find('>') else { break };
        let open = &rest[..=gt];
        if open.to_lowercase().contains("price") {
            let after_open = &rest[gt + 1..];
            if let Some(close) = after_open.to_lowercase().find("</span>") {
                let full_span = &rest[..gt + 1 + close + 7];
                let inner = strip_html(&after_open[..close]);
                return Some((open.to_lowercase(), inner, html.replacen(full_span, "", 1)));
            }
        }
        off = start + gt + 1;
    }
    None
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
                .into_iter()
                .filter(|a| a.w >= 12 && a.h >= 3)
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
    state.tooltip_rect = None;
    let mouse = state.mouse;
    if mouse.x < 0 || mouse.y < 0 {
        return;
    }
    let Some(hit) = screen.hits.hit_test(mouse.x, mouse.y, |r| r.tooltip.is_some()).cloned() else {
        return;
    };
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
    let indent = if icon.is_some() { 5usize } else { 0usize };

    let price_info = extract_price_span(&html);
    let (cost_str, price_color, price_icon, source) = match price_info {
        Some((cls, inner, stripped)) => {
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
            (Some(inner), col, icon_tex, stripped)
        }
        None => (None, 0, "", html),
    };
    let has_price_icon = !price_icon.is_empty() && (!screen.minimal || price_icon == "money.png");
    let price_w = cost_str
        .as_ref()
        .map(|c| display_width(c) + if has_price_icon { 2 } else { 0 })
        .unwrap_or(0);

    let head_w = max_w.saturating_sub(4 + indent).max(8);
    let mut lines = parse_rich_html(&source, head_w);
    if lines.is_empty() {
        return;
    }
    if indent > 0 {
        if let Some(split) = lines.iter().position(|l| matches!(l, RichLine::Divider)) {
            if split > 0 {
                let wide = parse_rich_html(&source, max_w.saturating_sub(4).max(8));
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

    let mut content_w = if icon.is_some() { 32 } else { 15 };
    for (i, l) in lines.iter().enumerate() {
        let lw = line_len(l)
            + if i < 2 { indent } else { 0 }
            + if price_line_idx == Some(i) { price_w + 2 } else { 0 };
        content_w = content_w.max(lw);
    }
    let box_w = max_w.min(content_w + 4) as i32;
    let visible = lines.len().max(if icon.is_some() { 2 } else { 1 }).min((area.h - 2).max(1) as usize);
    let box_h = visible as i32 + 2;

    let tx = if area.left {
        area.w - box_w
    } else {
        (mouse.x - box_w / 2).clamp(area.x, (area.x + area.w - box_w).max(area.x))
    };
    let ty = if area.above {
        area.h - box_h
    } else {
        (mouse.y - 1).clamp(area.y, (area.y + area.h - box_h).max(area.y))
    };

    state.tooltip_rect = Some(PanelRect { x: tx, y: ty, w: box_w, h: box_h });
    if state.tip_last_key != hit.id {
        state.tip_last_key = hit.id.clone();
        state.tip_scroll = 0;
    }
    state.tip_scroll = state.tip_scroll.min(lines.len().saturating_sub(visible));
    let start = state.tip_scroll;
    let bg = if screen.minimal { THEME.bg_deep } else { 0x130f0b };
    let has_px = screen.pixels.is_some();

    if screen.minimal {
        screen.draw_box(tx, ty, box_w, box_h, THEME.border_bright, bg, false, None, THEME.gold);
    } else if has_px {
        // REAL `#tooltip.framed` (`style.css:647-751`): `darkNoise.jpg` + `shadedBordersSoft.png` + 9-slice `frameBorder.png`
        screen.draw_framed_box(sprites, tx, ty, box_w, box_h);
    } else {
        screen.draw_box(tx, ty, box_w, box_h, 0xc49952, bg, true, None, MENU.gold);
    }
    if let Some(ref ic) = icon {
        if start == 0 {
            screen.blit_sprite(ic, (tx + 2) as f64, (ty + 1) as f64, &BlitOpts::default());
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
                    screen.draw_real_price_icon(sprites, price_icon, px, ly as f64);
                    screen.draw_overlay_text(px + 2.0, ly as f64, cost, price_color, (room - 2).max(1) as usize, 1.0);
                } else {
                    screen.draw_overlay_text(px, ly as f64, cost, price_color, room as usize, 1.0);
                }
            }
        }

        if screen.minimal {
            if index == 0 && has_name_class {
                screen.draw_text(lx, ly, &line_text(&lines[index]), THEME.gold, None, ATTR_BOLD, lw as usize);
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
                    let n = display_width(tag) as i32 + 2;
                    let tl = tag.to_lowercase();
                    let green = tl.contains("owned") || tl.contains("unlocked") || tl.contains("purchased");
                    screen.draw_plate(col as f64, ly as f64, n as usize, if green { 0x355539 } else { 0x544029 }, 0.92);
                    caption(screen, col as f64, ly as f64, n as f64, tag, if green { MENU.green } else { MENU.gold }, 0.87, 1.0, false);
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
            draw_rich_lines(
                screen,
                std::slice::from_ref(&one),
                lx,
                ly,
                lw,
                1,
                if has_px { None } else { Some(bg) },
                0,
            );
        }
    }

    if lines.len() > visible {
        let hint = "[ / ] scroll";
        screen.draw_overlay_text(
            (tx + box_w - 2 - hint.len() as i32) as f64,
            (ty + box_h - 1) as f64,
            hint,
            THEME.gold,
            hint.len(),
            1.0,
        );
    }
}
