//! Framed boxes laid out from HTML: `#prompt` (`Game.Prompt`), `#toggleBox`
//! (choice selectors) and `#devConsole`, with clickable `data-hit` elements
//! and scrollable `data-scroll` boxes.

use crate::tui::screen::{HitAction, HitRegion, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::state::UiState;

use super::html::{self, Ctx, Doc, Inh, Width};
use super::paint;

/// Where the framed box sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pos {
    /// `#promptAnchor`: horizontally centered with the game's `-18px` nudge,
    /// vertically per `Game.UpdatePrompt`.
    Prompt,
    /// `#toggleBox`: `right: 318px; top: 100px`.
    ToggleBox,
    /// `#devConsole` at the top-left corner.
    TopLeft,
}

pub struct Modal {
    pub html: String,
    /// Content-box width.
    pub width: f64,
    pub pos: Pos,
    pub z: i32,
    /// `data-hit` id → click action and tooltip.
    pub actions: Vec<(String, HitAction, Option<TooltipSource>)>,
    /// `.close` "x" in the top-right corner.
    pub close: Option<(&'static str, HitAction)>,
    /// Hit id and scroll key used when the whole content must scroll.
    pub overflow: (&'static str, &'static str),
}

impl Modal {
    pub fn new(html: String, width: f64, pos: Pos, z: i32) -> Self {
        Modal { html, width, pos, z, actions: Vec::new(), close: None, overflow: ("promptScroll", "__prompt__") }
    }
    pub fn act(&mut self, id: impl Into<String>, a: HitAction) {
        self.actions.push((id.into(), a, None));
    }
    pub fn act_tip(&mut self, id: impl Into<String>, a: HitAction, tip: TooltipSource) {
        self.actions.push((id.into(), a, Some(tip)));
    }
}

/// Padding (top, right, bottom, left) and the content's vertical offset.
fn chrome(pos: Pos) -> ([f64; 4], f64) {
    match pos {
        // `#prompt { padding: 16px }`, `#promptContent { margin-top: -8px }`
        Pos::Prompt => ([16.0; 4], -8.0),
        Pos::ToggleBox | Pos::TopLeft => ([4.0, 8.0, 4.0, 8.0], 0.0),
    }
}

pub fn scroll_get(state: &UiState, key: &str) -> f64 {
    if key == "__prompt__" {
        state.prompt_input.scroll as f64
    } else {
        state.scroll_get(key) as f64
    }
}

/// The laid-out box: border box and content origin.
pub struct Placed {
    pub r: PxRect,
    pub ox: f64,
    pub oy: f64,
    pub doc: Doc,
}

pub fn place(m: &Modal, v: &View) -> Placed {
    let css = &v.css;
    let (pad, dy) = chrome(m.pos);
    // `#prompt`, `#toggleBox` and `#devConsole` all center their text.
    let root = Inh::framed().centered();
    let mut doc = html::layout_cached(&m.html, Ctx::Prompt, root, Width::Fixed(m.width));
    let frame_v = 6.0 + pad[0] + pad[2] + dy;
    let max_h = (css.vh - 8.0).max(60.0);
    if doc.h + frame_v > max_h {
        let (hit, key) = m.overflow;
        let wrapped = format!(
            "<div style=\"overflow-y:scroll;height:{}px;\" data-scroll=\"{hit}|{key}\">{}</div>",
            (max_h - frame_v).floor(),
            m.html
        );
        doc = html::layout_cached(&wrapped, Ctx::Prompt, root, Width::Fixed(m.width));
    }
    let bw = m.width + pad[1] + pad[3] + 6.0;
    let bh = doc.h + frame_v;
    let (x, y) = match m.pos {
        Pos::Prompt => {
            let half = (m.width / 2.0).floor();
            let top = ((css.vh - bh) / 2.0 - 16.0).floor().max(-4.0);
            ((css.vw / 2.0).floor() - half - 18.0, top + 4.0)
        }
        Pos::ToggleBox => (css.vw - 318.0 - 4.0 - bw, 104.0),
        Pos::TopLeft => (2.0, 2.0),
    };
    Placed { r: PxRect::new(x, y, bw, bh), ox: x + 3.0 + pad[3], oy: y + 3.0 + pad[0] + dy, doc }
}

/// Draw `m` and register its hits. Returns the placed box.
pub fn render(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, v: &View, m: &Modal) -> Placed {
    let css = &v.css;
    let p = place(m, v);
    // Offsets are clamped on read; the wheel hits carry the maximum.
    let scroll: Vec<f64> = html::scroll_offsets(&p.doc, |k| scroll_get(state, k.split('|').nth(1).unwrap_or(k)));
    paint::framed(screen, sprites, css, &p.r, 1.0);
    html::paint(screen, sprites, css, state, &p.doc, p.ox, p.oy, &scroll, 1.0);
    for s in &p.doc.scrollers {
        let (hit_id, key) = s.key.split_once('|').unwrap_or((s.key.as_str(), s.key.as_str()));
        let max = (s.content_h - s.view.h).max(0.0) as usize;
        if max == 0 {
            continue;
        }
        let mut h = css.hit(hit_id.to_string(), &s.view.offset(p.ox, p.oy), m.z - 1);
        h.on_wheel = Some(WheelAction::Scroll { key: key.to_string(), step: 60, max });
        screen.add_hit(h);
    }
    for (id, r) in html::hit_boxes(&p.doc, p.ox, p.oy, &scroll) {
        if let Some((_, act, tip)) = m.actions.iter().find(|(a, _, _)| a == id) {
            let mut h = css.hit(id.to_string(), &r, m.z);
            h.on_click = Some(act.clone());
            h.tooltip = tip.clone();
            screen.add_hit(h);
        }
    }
    if let Some((id, act)) = &m.close {
        // `.framed .close { position:absolute; top:-5px; right:0; padding:4px }`
        // in the padding box; Comic Sans 16px with `line-height:100%`.
        let cw = paint::close_w() + 8.0;
        let r = PxRect::new(p.r.right() - 3.0 - cw, p.r.y + 3.0 - 5.0, cw, 24.0);
        paint::close_x(screen, css, r.x + 4.0, r.y + 4.0, 16.0, css.hover(state, &r), 1.0);
        let mut h = css.hit(*id, &r, m.z);
        h.on_click = Some(act.clone());
        screen.add_hit(h);
    }
    p
}

/// A hit covering the whole viewport (the prompt's `#darken`).
pub fn backdrop(screen: &ScreenBuffer, id: &str, z: i32, act: HitAction, barrier: bool) -> HitRegion {
    let mut h = HitRegion::new(id, 0, 0, screen.width as i32, screen.height as i32, z);
    h.on_click = Some(act);
    h.barrier = barrier;
    h
}

/// The hovered `data-hit` id among `prefix`-ed ones, if any.
pub fn hovered<'a>(state: &UiState, v: &View, m: &'a Modal, prefix: &str) -> Option<&'a str> {
    let p = place(m, v);
    let scroll: Vec<f64> = html::scroll_offsets(&p.doc, |k| scroll_get(state, k.split('|').nth(1).unwrap_or(k)));
    let found = html::hit_boxes(&p.doc, p.ox, p.oy, &scroll).find(|(id, r)| id.starts_with(prefix) && v.css.hover(state, r)).map(|(id, _)| id.to_string())?;
    m.actions.iter().find(|(a, _, _)| *a == found).map(|(a, _, _)| a.as_str())
}

/// `<a class="option">` markup.
pub fn option(id: &str, label: &str, extra_class: &str, focused: bool) -> String {
    format!(
        "<a class=\"option{}{}\" data-hit=\"{id}\">{}</a>",
        if extra_class.is_empty() { String::new() } else { format!(" {extra_class}") },
        if focused { " focused" } else { "" },
        label
    )
}

/// `tinyIcon(icon)`.
pub fn tiny_icon(icon: [u16; 2]) -> String {
    format!(
        "<div class=\"icon tinyIcon\" style=\"vertical-align:middle;display:inline-block;background-position:{}px {}px;transform:scale(0.5);margin:-16px;\"></div>",
        -(icon[0] as i32) * 48,
        -(icon[1] as i32) * 48
    )
}

/// A crate showing `icon` (from `icons.png`).
pub fn crate_div(id: &str, icon: [u16; 2], classes: &str, style: &str) -> String {
    format!(
        "<div class=\"crate {classes}\" style=\"{style}background-position:{}px {}px;\" data-hit=\"{id}\"></div>",
        -(icon[0] as i32) * 48,
        -(icon[1] as i32) * 48
    )
}
