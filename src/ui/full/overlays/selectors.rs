//! `#toggleBox`: the choice selectors opened by switch upgrades
//! (`Game.Upgrade.prototype.buy`, `main.js:9487`) and the jukebox.

use cookie_engine::data::{ALL_BGS, ALL_MILKS, JUKEBOX_SOUNDS, UPGRADES};
use cookie_engine::GameState;

use crate::tui::screen::{HitAction, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Family, Font};
use crate::ui::full::View;
use crate::ui::helpers::MUSIC_TRACKS;
use crate::ui::overlays::choice_selector_items;
use crate::ui::state::UiState;

use super::html::esc;
use super::modal::{self, crate_div, Modal, Pos};

const Z: i32 = 89;

fn choice_icon(name: &str, cid: i32) -> [u16; 2] {
    match name {
        "Milk selector" => ALL_MILKS.get(cid as usize).map_or([0, 7], |m| m.icon),
        "Background selector" => ALL_BGS.get(cid as usize).map_or([0, 7], |b| b.icon),
        _ => match cid {
            1 => [22, 6],
            2 => [27, 6],
            3 => [9, 10],
            4 => [8, 10],
            _ => [0, 7],
        },
    }
}

/// Index before which the selector draws a `.line` (`choices[n].div`).
fn divider(name: &str) -> i32 {
    match name {
        "Milk selector" => 11,
        "Background selector" => 13,
        _ => -1,
    }
}

fn selector(g: &GameState, uid: usize, hover: Option<i32>) -> Modal {
    let name = UPGRADES[uid].name;
    let mut items = choice_selector_items(g, uid);
    if name == "Background selector" {
        // `choices.sort(sortMap)` by `order`.
        items.sort_by(|a, b| {
            let o = |c: i32| ALL_BGS.get(c as usize).map_or(c as f64, |d| if d.order != 0.0 { d.order } else { c as f64 });
            o(a.0).partial_cmp(&o(b.0)).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let mut m = Modal::new(String::new(), 300.0, Pos::ToggleBox, Z);
    m.overflow = ("choiceSelScroll", "choiceSel");
    let selected = g.choice_selector_selected;
    let shown = hover.unwrap_or(selected);
    let shown_name = items.iter().find(|(c, _)| *c == shown).or_else(|| items.first()).map_or("", |(_, n)| n.as_str());
    let mut crates = String::new();
    for (cid, _) in &items {
        if *cid == divider(name) {
            crates.push_str("<div class=\"line\"></div>");
        }
        let id = format!("choicePick-{cid}");
        crates.push_str(&crate_div(
            &id,
            choice_icon(name, *cid),
            if *cid == selected { "noFrame enabled highlighted" } else { "noFrame enabled" },
            "opacity:1;float:none;display:inline-block;",
        ));
        m.act(id, HitAction::ChoicePick(uid, *cid));
    }
    m.html = format!("<h3>{name}</h3><div class=\"line\"></div><h4>{}</h4><div class=\"line\"></div>{crates}", esc(shown_name));
    m.close = Some(("choiceSelClose", HitAction::CloseChoiceSelector));
    m
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A closed Chrome `<select>` showing `value`, as wide as its longest option.
fn select(id: &str, value: &str, options: impl Iterator<Item = String>) -> String {
    // `select, option { font-weight: bold; font-size: 11px }`
    let font = Font::new(Family::Arial, 11.0).bold();
    let w = options.map(|o| css::measure(&font, &o, 0.0)).fold(0.0, f64::max).ceil() + 20.0;
    format!("<input type=\"text\" class=\"select\" data-hit=\"{id}\" style=\"width:{w}px;\" value=\"{}\"/>", esc(value))
}

/// A Chrome range input at `value` in 0..=1.
fn slider(value: f64) -> String {
    let left = (value.clamp(0.0, 1.0) * (129.0 - 16.0)).round();
    format!(
        "<div style=\"position:relative;width:129px;height:16px;margin:2px auto;\">\
<div style=\"position:absolute;left:0px;top:6px;width:129px;height:4px;background:#efefef;border-radius:2px;\"></div>\
<div style=\"position:absolute;left:{left}px;top:0px;width:16px;height:16px;background:#0075ff;border-radius:8px;\"></div></div>"
    )
}

fn jukebox(state: &UiState, g: &GameState) -> Modal {
    let jb = &g.jukebox;
    let n = JUKEBOX_SOUNDS.len();
    let cur = jb.on_sound.min(n.saturating_sub(1));
    let track = jb.on_track.min(MUSIC_TRACKS.len() - 1);
    let stem = |f: &str| f.trim_end_matches(".mp3").to_string();
    let mut m = Modal::new(String::new(), 300.0, Pos::ToggleBox, Z);
    m.overflow = ("jukeboxScroll", "jukebox");
    m.act("jbSfxPrev", HitAction::JukeboxSetSound(cur as i32 - 1));
    m.act("jbSfxPlay", HitAction::JukeboxSetSound(cur as i32));
    m.act("jbSfxNext", HitAction::JukeboxSetSound(cur as i32 + 1));
    m.act("jbSfxSelect", HitAction::JukeboxSetSound(cur as i32 + 1));
    m.act("jbSfxRand", HitAction::JukeboxRandomSound);
    m.act("jbTrackPlay", HitAction::JukeboxTogglePause);
    m.act("jbTrackLoop", HitAction::JukeboxToggleLoop);
    m.act("jbTrackAuto", HitAction::JukeboxToggleAuto);
    m.act("jbTrackNext", HitAction::JukeboxTrackDelta(1));
    let off = |on: bool| if on { "" } else { " off" };
    m.html = format!(
        "<h3>Jukebox</h3><div class=\"line\"></div>\
<div class=\"icon\" style=\"display:block;margin:auto;width:48px;height:48px;background-position:{}px {}px;\"></div>\
<div style=\"font-size:11px;opacity:0.7;margin-bottom:-4px;\">{}/{n}</div>\
<div class=\"fancyText\" style=\"font-variant:normal;padding:8px;font-size:18px;\">&bull; {} &bull;</div>\
<div style=\"width:100%;text-align:center;\"><a class=\"option fancyText\" data-hit=\"jbSfxPrev\">&#xab;</a><a class=\"option fancyText\" data-hit=\"jbSfxPlay\">Play</a><a class=\"option fancyText\" data-hit=\"jbSfxNext\">&#xbb;</a></div>\
{}<a class=\"option\" data-hit=\"jbSfxRand\">Random</a>\
<div class=\"line\"></div>\
<div class=\"fancyText\" style=\"font-style:italic;padding:8px;font-size:18px;\">&bull; {} &bull;</div>\
<div style=\"font-size:11px;opacity:0.7;margin-top:-4px;\">C418</div>\
<div style=\"margin:4px 0px;font-size:11px;\"> | <a class=\"option fancyText\" data-hit=\"jbTrackPlay\">{}</a><a class=\"option fancyText prefButton{}\" data-hit=\"jbTrackLoop\">Loop</a>| </div>\
{}<a class=\"option fancyText prefButton{}\" data-hit=\"jbTrackAuto\">Auto</a>{}",
        -31 * 48,
        -12 * 48,
        cur + 1,
        esc(JUKEBOX_SOUNDS.get(cur).copied().unwrap_or("tick")),
        select("jbSfxSelect", JUKEBOX_SOUNDS.get(cur).copied().unwrap_or("tick"), JUKEBOX_SOUNDS.iter().map(|s| s.to_string())),
        esc(&cap(&stem(MUSIC_TRACKS[track].0))),
        if state.jukebox_paused { "Play" } else { "Pause" },
        off(jb.track_looped),
        slider(0.0),
        off(jb.track_auto),
        select("jbTrackNext", &stem(MUSIC_TRACKS[track].0), MUSIC_TRACKS.iter().map(|t| stem(t.0))),
    );
    m.close = Some(("choiceSelClose", HitAction::CloseChoiceSelector));
    m
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if g.choice_selector_on < 0 {
        return;
    }
    let uid = g.choice_selector_on as usize;
    let Some(upg) = UPGRADES.get(uid) else { return };
    let m = if upg.name == "Jukebox" {
        jukebox(state, g)
    } else {
        let base = selector(g, uid, None);
        let hov = modal::hovered(state, v, &base, "choicePick-").and_then(|id| id.strip_prefix("choicePick-")?.parse().ok());
        if hov.is_some() { selector(g, uid, hov) } else { base }
    };
    let p = modal::render(screen, state, sprites, v, &m);
    let mut bg = v.css.hit("choiceSelBg", &p.r, Z - 2);
    bg.barrier = true;
    bg.on_click = Some(HitAction::Noop);
    screen.add_hit(bg);
}
