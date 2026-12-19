//! `#notes`: `Game.UpdateNotes` (`main.js:6200`) — up to five framed notes
//! stacked from the bottom center, newest last, each with an icon, title,
//! description and close "x", plus the "Close all" side note.

use cookie_engine::state::{achiev_id_by_name, Note};
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::state::UiState;

use super::html::{self, Ctx, Inh, Width};
use super::paint;

/// Note content width (`.note { width: 250px }`).
const NOTE_W: f64 = 250.0;

fn note_html(n: &Note) -> String {
    let pic = n.pic != [0, 0];
    let mut s = String::new();
    if pic {
        s.push_str(&format!(
            "<div class=\"icon\" style=\"float:left;margin-left:-4px;background-position:{}px {}px;\"></div>",
            -(n.pic[0] as i32) * 48,
            -(n.pic[1] as i32) * 48
        ));
    }
    let h3_style = match (pic, n.desc.is_empty()) {
        (true, true) => " style=\"margin-top:4px;text-align:center;\"",
        (true, false) => " style=\"margin-top:4px;\"",
        (false, true) => " style=\"text-align:center;\"",
        (false, false) => "",
    };
    s.push_str(&format!("<div class=\"text\"><h3{h3_style}>{}</h3>", n.title));
    if !n.desc.is_empty() {
        // Achievement notes: `<div class="title" style="font-size:18px;margin-top:-2px;">name</div>`.
        let desc = if n.tooltip.as_deref().is_some_and(|t| t.starts_with("achiev:")) && !n.desc.contains('<') {
            format!("<div class=\"title\" style=\"font-size:18px;margin-top:-2px;\">{}</div>", n.desc)
        } else {
            n.desc.clone()
        };
        s.push_str(&format!("<div class=\"line\"></div><h5>{desc}</h5>"));
    }
    s.push_str("</div>");
    s
}

fn note_tooltip(n: &Note) -> TooltipSource {
    let title = strip_html(&n.title);
    if let Some(ts) = &n.tooltip {
        if let Some(aid) = ts.strip_prefix("achiev:").and_then(|s| s.parse::<usize>().ok()) {
            return TooltipSource::Achiev(aid);
        }
        return TooltipSource::Static(ts.clone());
    }
    let desc: String = strip_html(&n.desc).split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(aid) = achiev_id_by_name(&desc) {
        return TooltipSource::Achiev(aid);
    }
    TooltipSource::Static(format!(
        "<div class=\"name\">{}</div><div class=\"line\"></div>{}",
        if title.is_empty() { "Notification" } else { &title },
        n.desc
    ))
}

pub fn render(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if g.notes.is_empty() {
        return;
    }
    let css = &v.css;
    // `#notes { left: 50%; margin-left: -125px; bottom: 0 }`, `.note { left: -18px }`.
    let notes_x = (css.vw / 2.0 - 125.0).floor();
    let note_x = notes_x - 18.0 + 4.0;
    let mut bottom = css.vh - 4.0;
    let shown = g.notes.len().min(5);
    let mut top_y = bottom;
    for n in g.notes.iter().take(shown) {
        let doc = html::layout_cached(&note_html(n), Ctx::Note, Inh::framed(), Width::Fixed(NOTE_W));
        // padding 4 16 8 8, 3px border
        let h = doc.h + 4.0 + 8.0 + 6.0;
        let r = PxRect::new(note_x, bottom - h, NOTE_W + 24.0 + 6.0, h);
        let alpha = if (n.quick > 0.0 || g.prefs.notifs) && n.life < 10.0 { (n.life / 10.0).clamp(0.0, 1.0) } else { 1.0 };
        if alpha >= screen.min_sprite_opacity() {
            paint::framed(screen, sprites, css, &r, alpha);
            html::paint(screen, sprites, css, state, &doc, r.x + 3.0 + 8.0, r.y + 3.0 + 4.0, &[], alpha);
            // `.framed .close`: top -5px, right 0, padding 4px.
            let cw = paint::close_w() + 8.0;
            let close = PxRect::new(r.right() - 3.0 - cw, r.y + 3.0 - 5.0, cw, 21.0);
            let hot = css.hover(state, &close);
            paint::close_x(screen, css, close.x + 4.0, close.y + 4.0, 13.0, hot, alpha);
            let mut chit = css.hit(format!("closeNote-{}", n.id), &close, 92);
            chit.on_click = Some(HitAction::CloseNote(n.id));
            screen.add_hit(chit);
            let mut bhit = css.hit(format!("noteBox-{}", n.id), &r, 90);
            bhit.barrier = true;
            bhit.on_click = Some(HitAction::CloseNote(n.id));
            bhit.tooltip = Some(note_tooltip(n));
            screen.add_hit(bhit);
        }
        top_y = r.y;
        bottom = r.y - 4.0;
    }
    let remaining = g.notes.len() - shown;
    if remaining > 0 {
        let text = format!("+{remaining} more notification{}.", if remaining == 1 { "" } else { "s" });
        let doc = html::layout_cached(&format!("<div class=\"remaining\">{text}</div>"), Ctx::Plain, Inh { color: 0xffffffff, ..Inh::framed() }, Width::Fixed(288.0));
        html::paint(screen, sprites, css, state, &doc, notes_x, top_y - 4.0 - doc.h, &[], 1.0);
    }
    if g.notes.len() > 1 {
        // `.framed.close.sidenote`: right -6px, bottom 6px of `#notes` (288 wide).
        let w = paint::close_w() + 16.0 + 6.0;
        let r = PxRect::new(notes_x + 288.0 + 6.0 - 4.0 - w, css.vh - 6.0 - 4.0 - 30.0, w, 30.0);
        let hot = css.hover(state, &r);
        paint::framed(screen, sprites, css, &r, 1.0);
        paint::close_x(screen, css, r.x + 3.0 + 8.0, r.y + 3.0 + 1.0, 16.0, hot, 1.0);
        let mut hit = css.hit("closeAllNotes", &r, 92);
        hit.on_click = Some(HitAction::CloseAllNotes);
        screen.add_hit(hit);
    }
}
