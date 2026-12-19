//! The sleep screen (`#offGameMessageWrap`), the dev tools (`#devConsole`),
//! and the TUI's own dialogs (file save/load, help) drawn as the game's
//! framed prompts.

use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, HitAction, HitRegion, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, PxRect};
use crate::ui::full::View;
use crate::ui::overlays::{sesame_actions, HELP_TIPS};
use crate::ui::state::UiState;

use super::html::{self, esc, Ctx, Inh, Width};
use super::modal::{self, option, Modal, Pos};

/// `Game.Timeout` (`main.js:1937`): the opaque sleep screen.
pub fn sleep(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if !g.timedout {
        return;
    }
    let css = &v.css;
    let full = PxRect::new(0.0, 0.0, css.vw, css.vh);
    // `background: #111 url(shadedBorders.png) left top / 100% 100%, #111 url(darkNoise.jpg)`
    css::fill(screen, css, &full, 0xff111111);
    css::tiled(screen, sprites, css, "darkNoise.jpg", &full, (0.0, 0.0), (true, true), &BlitOpts::default());
    css::image(screen, sprites, css, "shadedBorders.png", None, &full, &BlitOpts::default());
    let title = if g.has("Twin Gates of Transcendence") {
        "Cookie Clicker is in sleep mode and generating offline cookies."
    } else {
        "Cookie Clicker is in sleep mode."
    };
    let markup = format!(
        "<div class=\"title\">{title}</div><a data-hit=\"sleepResumeBtn\">Click here</a> to resume from your save file.<br>\
<div style=\"font-style:italic;font-size:65%;line-height:110%;opacity:0.75;\">(this happens when too many frames are skipped at once,<br>usually when the game has been running in the background for a while)<br>(you can turn this feature off in the settings menu)</div>"
    );
    // `#offGameMessageWrap { font-size: 20px; line-height: 150% }`, white body text.
    let mut root = Inh::framed().centered();
    root.font.size = 20.0;
    root.lh = 30.0;
    root.color = 0xffffffff;
    root.shadows = &[];
    let doc = html::layout_cached(&markup, Ctx::Plain, root, Width::Fixed(css.vw));
    let oy = ((css.vh - doc.h) / 2.0).max(0.0);
    html::paint(screen, sprites, css, state, &doc, 0.0, oy, &[], 1.0);
    let mut back = HitRegion::new("sleepBackdrop", 0, 0, screen.width as i32, screen.height as i32, 97);
    back.on_click = Some(HitAction::ResumeSleep);
    screen.add_hit(back);
    for (id, r) in html::hit_boxes(&doc, 0.0, oy, &[]) {
        let mut h = css.hit(id.to_string(), &r, 98);
        h.on_click = Some(HitAction::ResumeSleep);
        screen.add_hit(h);
    }
}

/// `Game.OpenSesame` (`main.js:15971`): `#devConsole` as it looks hovered.
pub fn sesame(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if !g.sesame || !state.show_sesame {
        return;
    }
    let tab = state.sesame_tab.clone();
    let mut m = Modal::new(String::new(), 192.0, Pos::TopLeft, 96);
    m.overflow = ("sesameScroll", "sesame");
    let mut s = String::from("<div class=\"title\" style=\"font-size:14px;margin:6px;\">Dev tools</div>");
    for (key, label) in [("general", "General Tools"), ("golden", "Golden Cookie FX")] {
        let id = format!("sesameTab-{key}");
        s.push_str(&option(&id, label, if tab == key { "neato" } else { "off" }, false));
        m.act(id, HitAction::SesameTab(key.to_string()));
    }
    s.push_str("<div class=\"line\"></div>");
    for (i, (label, key)) in sesame_actions(&tab).into_iter().enumerate() {
        let id = format!("sesameAct-{tab}-{i}");
        let class = if label == "Wipe" || label == "Ruin The Fun" { "warning" } else { "neato" };
        s.push_str(&option(&id, &esc(&label), class, false));
        m.act(id, HitAction::SesameAction(key));
    }
    m.html = s;
    m.close = Some(("sesameClose", HitAction::SesameClose));
    let p = modal::render(screen, state, sprites, v, &m);
    let mut bg = v.css.hit("sesameBg", &p.r, 94);
    bg.barrier = true;
    bg.on_click = Some(HitAction::Noop);
    screen.add_hit(bg);
}

/// The file save/load dialog, as a `Game.Prompt` with an input.
pub fn custom_modal(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, v: &View) {
    let Some(cm) = state.custom_modal.clone() else { return };
    let mut back = HitRegion::new("customModalBg", 0, 0, screen.width as i32, screen.height as i32, 101);
    back.barrier = true;
    back.on_click = Some(HitAction::Noop);
    screen.add_hit(back);
    let hint = if cm.mode == "loadFile" { "Load a .txt or .cki save" } else { "Save a copy to a .txt or .cki file" };
    let mut m = Modal::new(String::new(), 250.0, Pos::Prompt, 103);
    m.act("customModalConfirm", HitAction::CustomModalConfirm);
    m.act("customModalSteam", HitAction::CustomModalUseSteam);
    m.act("customModalCancel", HitAction::CustomModalCancel);
    let steam = if cm.mode == "loadFile" && state.has_steam_save { option("customModalSteam", "Use Steam save.cki", "", false) } else { String::new() };
    m.html = format!(
        "<h3>{}</h3><div class=\"block\">{}<div class=\"line\"></div><input type=\"text\" style=\"text-align:center;width:100%;margin-left:-3px;\" value=\"{}\" placeholder=\"C:\\path\\to\\save.txt\" data-caret=\"{}\"/>{}</div>\
<div class=\"optionBox\">{}{steam}{}</div>",
        esc(&cm.title),
        esc(hint),
        esc(&cm.value),
        cm.cursor,
        if cm.error.is_empty() { String::new() } else { format!("<div class=\"warning\" style=\"font-weight:bold;font-size:11px;\">{}</div>", esc(&cm.error)) },
        option("customModalConfirm", if cm.mode == "saveFile" { "Save file" } else { "Load file" }, "", true),
        option("customModalCancel", "Cancel", "", false),
    );
    m.close = Some(("customModalX", HitAction::CustomModalCancel));
    modal::render(screen, state, sprites, v, &m);
}

/// Controls and hotkeys, as a wide framed prompt.
pub fn help(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, v: &View) {
    if !state.show_help {
        return;
    }
    let mut back = HitRegion::new("helpBg", 0, 0, screen.width as i32, screen.height as i32, 104);
    back.on_click = Some(HitAction::HelpClose);
    screen.add_hit(back);
    let mut m = Modal::new(String::new(), 500.0, Pos::Prompt, 106);
    m.overflow = ("helpScroll", "help");
    m.act("helpClose", HitAction::HelpClose);
    let mut s = String::from("<h3>Controls &amp; hotkeys</h3>");
    for (i, (key, desc)) in HELP_TIPS.iter().enumerate() {
        let sec = match i {
            0 => Some("Mouse"),
            6 => Some("Bakery"),
            13 => Some("Navigation"),
            _ => None,
        };
        if let Some(t) = sec {
            s.push_str(&format!("<div class=\"line\"></div><h4>{t}</h4><div class=\"line\"></div>"));
        }
        s.push_str(&format!(
            "<div style=\"text-align:left;margin:3px 0px;\"><b style=\"display:inline-block;width:120px;\">{}</b>{}</div>",
            esc(key),
            esc(desc)
        ));
    }
    s.push_str(&format!("<div class=\"optionBox\">{}</div>", option("helpClose", "Close", "", true)));
    m.html = s;
    m.close = Some(("helpX", HitAction::HelpClose));
    let p = modal::render(screen, state, sprites, v, &m);
    let mut bg = v.css.hit("helpBox", &p.r, 105);
    bg.barrier = true;
    bg.on_click = Some(HitAction::Noop);
    screen.add_hit(bg);
}
