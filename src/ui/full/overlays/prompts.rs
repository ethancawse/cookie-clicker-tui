//! `Game.Prompt` dialogs in Full mode, built as the original's HTML.

use cookie_engine::data::{Pool, BUILDINGS, DRAGON_AURAS, GIFT_BOX_DESIGNS, UPGRADES};
use cookie_engine::loc::LANGS;
use cookie_engine::state::PromptState;
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::full::View;
use crate::ui::helpers::ASCENSION_MODES;
use crate::ui::overlays::sync_prompt_input_state;
use crate::ui::state::UiState;

use super::html::esc;
use super::modal::{self, crate_div, option, tiny_icon, Modal, Pos};

const W: f64 = 250.0;
const WIDE: f64 = 500.0;
const Z: i32 = 101;

fn icon_pos(icon: [u16; 2]) -> String {
    format!("background-position:{}px {}px;", -(icon[0] as i32) * 48, -(icon[1] as i32) * 48)
}

/// Split `<h3>Title</h3>body` and wrap a bare body in a `.block` like the
/// game's prompts.
fn title_and_body(prompt: &PromptState) -> (String, String) {
    let raw = prompt.raw_content.trim();
    let lower = raw.to_ascii_lowercase();
    let (title, body) = match (lower.find("<h3"), lower.find("</h3>")) {
        (Some(a), Some(b)) if a < b => {
            let open_end = raw[a..].find('>').map(|i| a + i + 1).unwrap_or(a);
            (raw[open_end..b].to_string(), format!("{}{}", &raw[..a], &raw[b + 5..]))
        }
        _ => ((if prompt.id == "SpendLump" { "Spend sugar lumps" } else { "Confirm" }).to_string(), raw.to_string()),
    };
    let body = body.trim();
    let body = if body.is_empty() || body.starts_with("<div") { body.to_string() } else { format!("<div class=\"block\">{body}</div>") };
    (title, body)
}

fn options_html(m: &mut Modal, opts: &[(String, HitAction)], focus: usize) -> String {
    let mut s = String::from("<div class=\"optionBox\">");
    for (i, (label, act)) in opts.iter().enumerate() {
        let id = format!("promptBtn-{i}");
        s.push_str(&option(&id, label, "", i == focus));
        m.act(id, act.clone());
    }
    s.push_str("</div>");
    s
}

fn input(value: &str, cursor: usize, placeholder: &str, focused: bool, extra: &str) -> String {
    format!(
        "<input type=\"text\" style=\"text-align:center;width:100%;margin-left:-3px;{extra}\" value=\"{}\" placeholder=\"{}\"{}/>",
        esc(value),
        esc(placeholder),
        if focused { format!(" data-caret=\"{cursor}\"") } else { String::new() }
    )
}

fn textarea(value: &str, height: f64, caret: Option<usize>, readonly: bool) -> String {
    format!(
        "<textarea style=\"width:100%;height:{height}px;margin-left:-3px;\"{}{}>{}</textarea>",
        if readonly { " readonly" } else { "" },
        caret.map(|c| format!(" data-caret=\"{c}\"")).unwrap_or_default(),
        esc(value)
    )
}

fn warning(text: &str) -> String {
    format!("<div class=\"warning\" style=\"font-weight:bold;font-size:11px;\">{}</div>", esc(text))
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &mut GameState, sprites: &mut SpriteAtlas, v: &View) {
    if !g.prompt_on {
        return;
    }
    let Some(prompt) = g.active_prompt.clone() else {
        return;
    };
    sync_prompt_input_state(state, g);
    screen.add_hit(modal::backdrop(screen, "promptBackdrop", 98, HitAction::Noop, true));
    let g: &GameState = g;
    let m = match prompt.id.as_str() {
        "PickPermaUpgrade" => perma(state, g, &prompt),
        "PickDragonAura" => {
            let base = aura(g, &prompt, None);
            let hov = modal::hovered(state, v, &base, "auraPick-").and_then(|id| id.strip_prefix("auraPick-")?.parse().ok());
            if hov.is_some() { aura(g, &prompt, hov) } else { base }
        }
        "PickChallengeMode" => {
            let base = challenge(g, None);
            let hov = modal::hovered(state, v, &base, "challengePick-").and_then(|id| id.strip_prefix("challengePick-")?.parse().ok());
            if hov.is_some() { challenge(g, hov) } else { base }
        }
        "ChangeLanguage" => language(state, &prompt),
        "CustomizeYou" => customize(g),
        "GiftSend" => gift_send(state),
        "GiftSendReady" => gift_ready(state),
        "GiftRedeem" => gift_redeem(state, g),
        "ModData" => mod_data(g),
        _ => generic(state, g, &prompt),
    };
    let placed = modal::render(screen, state, sprites, v, &m);
    if prompt.id == "CustomizeYou" {
        draw_clone(screen, sprites, g, v, &placed);
    }
}

fn generic(state: &UiState, g: &GameState, prompt: &PromptState) -> Modal {
    let (title, body) = title_and_body(prompt);
    let p = &state.prompt_input;
    let mut extra = String::new();
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    match prompt.id.as_str() {
        "NameBakery" => extra = format!("<div class=\"block\">{}</div>", input(&p.value, p.cursor, "", true, "")),
        "ImportSave" => {
            extra = format!(
                "<div class=\"block\">{}{}<div>{}{}{}</div></div>",
                if p.error.is_empty() { String::new() } else { warning(&p.error) },
                textarea(&p.value, 128.0, Some(p.cursor), false),
                option("importPasteClip", "Paste clipboard", "", false),
                option("importLoadFile", "Load file...", "", false),
                if state.has_steam_save { option("importSteamBtn", "Steam save", "", false) } else { String::new() },
            );
            m.act("importPasteClip", HitAction::ImportPasteClip);
            m.act("importLoadFile", HitAction::ImportLoadFile);
            m.act("importSteamBtn", HitAction::ImportSteamFromPrompt);
        }
        "ExportSave" => {
            extra = format!(
                "<div class=\"block\">{}<div>{}{}</div></div>",
                textarea(&p.value, 128.0, None, true),
                option("exportCopyClip", "Copy to clipboard", "", false),
                option("exportSaveFile", "Save to file...", "", false),
            );
            m.act("exportCopyClip", HitAction::ExportCopyClip);
            m.act("exportSaveFile", HitAction::ExportSaveFile);
        }
        "YouExport" => {
            extra = format!("<div class=\"block\">{}<div>{}</div></div>", textarea(&p.value, 32.0, None, true), option("copyGenes", "Copy genes", "", false));
            m.act("copyGenes", HitAction::YouCopyGenes);
        }
        _ if p.editable => {
            extra = format!(
                "<div class=\"block\">{}{}</div>",
                if p.error.is_empty() { String::new() } else { warning(&p.error) },
                textarea(&p.value, 32.0, Some(p.cursor), false)
            );
        }
        _ => {}
    }
    let opts: Vec<(String, HitAction)> = match prompt.id.as_str() {
        "TuiQuit" => vec![("Cancel".into(), HitAction::ClosePrompt), ("Save and quit".into(), HitAction::SaveAndQuit)],
        "NameBakery" => vec![
            ("Confirm".into(), HitAction::NameBakeryConfirm),
            ("Random".into(), HitAction::NameBakeryRandom),
            ("Cancel".into(), HitAction::ClosePrompt),
        ],
        "ImportSave" => vec![("Load".into(), HitAction::ImportSaveSubmit), ("Nevermind".into(), HitAction::ClosePrompt)],
        "Ascend" => vec![("Yes".into(), HitAction::AscendConfirm), ("No".into(), HitAction::ClosePrompt)],
        "UpdateProgress" => Vec::new(),
        _ => {
            let mut v: Vec<(String, HitAction)> = prompt
                .options
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let l = strip_html(&o.label);
                    (if l.is_empty() { "OK".into() } else { o.label.clone() }, HitAction::PromptOption(i))
                })
                .collect();
            if v.is_empty() {
                v.push(("OK".into(), HitAction::ClosePrompt));
            }
            v
        }
    };
    let focus = g.prompt_option_focus.min(opts.len().saturating_sub(1));
    let opts_html = options_html(&mut m, &opts, focus);
    m.html = format!("<h3>{title}</h3>{body}{extra}{opts_html}");
    if !prompt.no_close {
        m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    }
    m
}

fn aura(g: &GameState, prompt: &PromptState, hover: Option<usize>) -> Modal {
    let slot: usize = prompt.options.first().and_then(|o| o.action.strip_prefix("aura:")).and_then(|s| s.parse().ok()).unwrap_or(0).min(1);
    let other = if slot == 0 { g.dragon_aura2 } else { g.dragon_aura };
    let selected = g.selecting_dragon_aura.min(DRAGON_AURAS.len() - 1);
    let mut m = Modal::new(String::new(), WIDE, Pos::Prompt, Z);
    let mut crates = String::new();
    for (id, a) in DRAGON_AURAS.iter().enumerate() {
        if g.dragon_level >= id + 4 && (id == 0 || id != other) {
            let hid = format!("auraPick-{id}");
            crates.push_str(&crate_div(&hid, a.pic, if id == selected { "enabled highlighted" } else { "enabled" }, "opacity:1;float:none;display:inline-block;"));
            m.act(hid, HitAction::AuraPick(id, slot));
        }
    }
    let shown = &DRAGON_AURAS[hover.unwrap_or(selected).min(DRAGON_AURAS.len() - 1)];
    let cost = match g.buildings.iter().rposition(|b| b.amount > 0) {
        None => "Switching your aura is <b>free</b> because you own no buildings.".to_string(),
        Some(bid) => {
            let b = &BUILDINGS[bid];
            let single = if g.season == "fools" && !b.fool_name.is_empty() { b.fool_name } else { b.single };
            format!("The cost of switching your aura is <b>1 {single}</b>.<br>This will affect your CpS!")
        }
    };
    let title = if slot == 1 { "Set your dragon's secondary aura" } else { "Set your dragon's aura" };
    let opts = options_html(&mut m, &[("Confirm".into(), HitAction::AuraConfirm(slot)), ("Cancel".into(), HitAction::ClosePrompt)], g.prompt_option_focus.min(1));
    m.html = format!(
        "<h3>{title}</h3><div class=\"line\"></div><div style=\"min-height:80px;\"><div style=\"min-width:200px;text-align:center;\"><h4>{}</h4><div class=\"line\"></div>{}</div></div><div style=\"text-align:center;\">{crates}</div><div class=\"line\"></div><div style=\"text-align:center;margin-bottom:8px;\">{cost}</div>{opts}",
        shown.name, shown.desc
    );
    m.close = Some(("auraCloseX", HitAction::ClosePrompt));
    m
}

fn perma(state: &UiState, g: &GameState, prompt: &PromptState) -> Modal {
    let slot: usize = prompt.options.first().and_then(|o| o.action.strip_prefix("perma:")).and_then(|s| s.parse().ok()).unwrap_or(0).min(4);
    let mut list: Vec<usize> = (0..UPGRADES.len())
        .filter(|&id| {
            let u = &UPGRADES[id];
            let st = &g.upgrades[id];
            st.bought
                && st.unlocked
                && !u.no_perm
                && matches!(u.pool, Pool::Normal | Pool::Cookie)
                && !g.permanent_upgrades.iter().enumerate().any(|(s, &v)| s != slot && v == id as i32)
        })
        .collect();
    list.sort_by(|&a, &b| UPGRADES[a].order.partial_cmp(&UPGRADES[b].order).unwrap_or(std::cmp::Ordering::Equal));
    let mut m = Modal::new(String::new(), WIDE, Pos::Prompt, Z);
    let mut crates = String::new();
    for uid in list {
        let hid = format!("permaPick-{uid}");
        crates.push_str(&crate_div(&hid, UPGRADES[uid].icon, "upgrade enabled", ""));
        m.act_tip(hid, HitAction::PermaPick(uid, slot), TooltipSource::Upgrade(uid, "stats"));
    }
    let sel = g.selecting_permanent_upgrade;
    let sel_icon = if sel >= 0 && (sel as usize) < UPGRADES.len() { UPGRADES[sel as usize].icon } else { [0, 7] };
    let _ = state;
    let opts = options_html(
        &mut m,
        &[("Confirm".into(), HitAction::PermaConfirm(slot)), ("Clear".into(), HitAction::PermaClear(slot)), ("Cancel".into(), HitAction::ClosePrompt)],
        g.prompt_option_focus.min(2),
    );
    m.html = format!(
        "<h3>Pick an upgrade to make permanent</h3><div class=\"line\"></div><div style=\"margin:4px auto;clear:both;width:120px;\"><div class=\"crate upgrade enabled\" style=\"{}\"></div><div class=\"crate upgrade enabled\" style=\"{}\"></div></div>\
<div class=\"block crateBox\" style=\"overflow-y:scroll;float:left;clear:left;width:317px;padding:0px;height:250px;\" data-scroll=\"permaScroll|__prompt__\">{crates}</div>\
<div class=\"block\" style=\"float:right;width:152px;clear:right;height:234px;\">Here are all the upgrades you've purchased last playthrough.<div class=\"line\"></div>Pick one to permanently gain its effects!<div class=\"line\"></div>You can reassign this slot anytime you ascend.</div>{opts}",
        icon_pos([slot as u16, 10]),
        icon_pos(sel_icon)
    );
    m.close = Some(("permaCloseX", HitAction::ClosePrompt));
    m
}

fn challenge(g: &GameState, hover: Option<usize>) -> Modal {
    let mut m = Modal::new(String::new(), WIDE, Pos::Prompt, Z);
    let mut crates = String::new();
    for (i, _) in ASCENSION_MODES.iter().enumerate() {
        let hid = format!("challengePick-{i}");
        let icon = if i == 1 { [2, 7] } else { [10, 0] };
        crates.push_str(&crate_div(&hid, icon, if i == g.next_ascension_mode as usize { "enabled highlighted" } else { "enabled" }, "opacity:1;float:none;display:inline-block;"));
        m.act(hid, HitAction::ChallengeModePick(i as u8));
    }
    let (name, desc) = ASCENSION_MODES[hover.unwrap_or(g.next_ascension_mode as usize).min(ASCENSION_MODES.len() - 1)];
    let opts = options_html(&mut m, &[("Confirm".into(), HitAction::ClosePrompt)], 0);
    m.html = format!(
        "<h3>Select a challenge mode</h3><div class=\"line\"></div><div class=\"crateBox\">{crates}</div><h4>{name}</h4><div class=\"line\"></div><div style=\"min-height:128px;\">{desc}</div><div class=\"line\"></div>{opts}"
    );
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

fn language(state: &UiState, prompt: &PromptState) -> Modal {
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    m.overflow = ("languageScroll", "__prompt__");
    let mut list = String::new();
    for l in LANGS {
        let hid = format!("langPick-{}", l.code);
        list.push_str(&format!(
            "<div class=\"langSelectButton title{}\" style=\"padding:4px;\" data-hit=\"{hid}\">{}</div>",
            if state.lang_code == l.code { " selected" } else { "" },
            l.name_native
        ));
        m.act(hid, HitAction::LangPick(l.code.to_string()));
    }
    let (note, opts) = if prompt.no_close {
        (String::new(), String::new())
    } else {
        (
            "<div style=\"font-size:11px;opacity:0.5;margin-bottom:12px;\">(note: this will save and reload your game)</div>".to_string(),
            options_html(&mut m, &[("Cancel".into(), HitAction::ClosePrompt)], 0),
        )
    };
    m.html = format!("<h3>Change language</h3><div class=\"line\"></div>{note}{list}{opts}");
    if !prompt.no_close {
        m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    }
    m
}

const GENES: [&str; 7] = ["Hair", "Hair color", "Skin color", "Head shape", "Face", "Extra-A", "Extra-B"];

fn customize(g: &GameState) -> Modal {
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    let mut sel = String::new();
    for (i, label) in GENES.iter().enumerate() {
        let (l, r) = (format!("youGeneL-{i}"), format!("youGeneR-{i}"));
        sel.push_str(&format!(
            "<div style=\"clear:both;width:100%;margin-bottom:6px;\"><a class=\"framed smallFancyButton\" style=\"float:left;margin-top:-4px;padding:2px 4px;\" data-hit=\"{l}\">&lt;</a>{label} <div style=\"display:inline;\">{}</div><a class=\"framed smallFancyButton\" style=\"float:right;margin-top:-4px;padding:2px 4px;\" data-hit=\"{r}\">&gt;</a></div>",
            g.you_customizer.genes[i] + 1
        ));
        m.act(l, HitAction::YouGeneStep(i, -1));
        m.act(r, HitAction::YouGeneStep(i, 1));
    }
    m.act("youImp", HitAction::YouImport);
    m.act("youExp", HitAction::YouExport);
    m.act("youRand", HitAction::YouRandomize);
    let opts = options_html(&mut m, &[("Done".into(), HitAction::ClosePrompt)], 0);
    m.html = format!(
        "<h3>Customize your clones</h3><div class=\"block\" style=\"text-align:center;font-size:11px;\">Sprung from your very DNA. Shape them in your image!</div>\
<div class=\"block\" style=\"position:relative;\"><a style=\"position:absolute;left:4px;top:2px;font-size:10px;padding:2px 6px;\" class=\"option\" data-hit=\"youImp\">Import</a><a style=\"position:absolute;right:0px;top:2px;font-size:10px;padding:2px 6px;\" class=\"option\" data-hit=\"youExp\">Export</a>\
<div style=\"width:64px;height:64px;margin:0px auto 8px auto;\" data-hit=\"youPreview\"></div>\
<div style=\"text-align:center;clear:both;font-weight:bold;font-size:11px;\" class=\"titleFont\">{}<br>{sel}</div></div>{opts}",
        option("youRand", "Random", "", false)
    );
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

/// The clone portrait in the customizer's 64x64 preview box.
fn draw_clone(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, g: &GameState, v: &View, p: &modal::Placed) {
    let Some(h) = p.doc.hit("youPreview") else { return };
    let r = h.r.offset(p.ox, p.oy);
    let css = &v.css;
    let (cw, ch) = (css.cx(r.w), css.cy(r.h));
    if let Some(sp) = sprites.get_clone(g, cw, ch) {
        screen.blit_sprite(&sp, css.cx(r.x), css.cy(r.y), &Default::default());
    }
}

fn gift_send(state: &UiState) -> Modal {
    let p = &state.prompt_input;
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    let design = p.box_idx % GIFT_BOX_DESIGNS.len();
    m.act("giftAmountFocus", HitAction::GiftSendField(0));
    m.act("giftMsgFocus", HitAction::GiftSendField(1));
    m.act("giftBoxPrev", HitAction::GiftBoxStep(-1));
    m.act("giftBoxNext", HitAction::GiftBoxStep(1));
    m.act("promptBtn-0", HitAction::GiftSendWrap);
    m.act("promptBtn-1", HitAction::ClosePrompt);
    m.html = format!(
        "<h3>Send a gift</h3><div class=\"block\" style=\"font-size:11px;\">{}<div class=\"line\"></div>\
<div><div style=\"display:inline-block;vertical-align:middle;width:55%;margin-right:8px;\">You may put between 1 and 1000 cookies in the gift box.</div><div style=\"display:inline-block;vertical-align:middle;width:38%;\"><div class=\"price plain\" style=\"display:inline-block;font-weight:bold;\">Cookies</div><span data-hit=\"giftAmountFocus\">{}</span></div></div>\
<div class=\"line\"></div><div>{}{}{}</div>\
<div style=\"margin:4px 0px;\">Message ({}/100):</div><div data-hit=\"giftMsgFocus\">{}</div>\
<div class=\"line\"></div><div class=\"optionBox\" style=\"margin:4px;\"><a class=\"option smallFancyButton\" style=\"width:auto;text-align:center;\" data-hit=\"promptBtn-0\">Wrap</a></div>{}\
<div style=\"opacity:0.7;\">Clicking \"Wrap\" will generate a text code you can send to others. Gift codes can be redeemed multiple times by anyone but expire after a day or two. You can only generate one gift code per hour. Your game will save after sending.</div></div>\
<div class=\"optionBox\"><a class=\"option\" style=\"float:right;\" data-hit=\"promptBtn-1\">Cancel</a></div>",
        tiny_icon([34, 6]),
        input(&p.amount, p.cursor, "1..1000", p.field == 0, ""),
        option("giftBoxPrev", "&lt;", "", false),
        crate_div("giftBox", GIFT_BOX_DESIGNS[design], "noFrame enabled", "float:none;display:inline-block;vertical-align:middle;"),
        option("giftBoxNext", "&gt;", "", false),
        p.message.chars().count(),
        textarea(&p.message, 48.0, (p.field == 1).then_some(p.cursor), false),
        if p.error.is_empty() { String::new() } else { warning(&p.error) },
    );
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

fn gift_ready(state: &UiState) -> Modal {
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    m.act("giftCopyCode", HitAction::GiftCopyCode);
    m.act("promptBtn-0", HitAction::ClosePrompt);
    m.html = format!(
        "<h3>Send a gift</h3><div class=\"block\" style=\"font-size:11px;\">{}<div class=\"line\"></div><div>Here's your gift code!<br>Make sure to copy it so you can share it.</div>{}<div>{}</div></div><div class=\"optionBox\">{}</div>",
        crate_div("giftWrapped", [34, 6], "noFrame upgrade enabled", "float:none;"),
        textarea(&state.prompt_input.value, 64.0, None, true),
        option("giftCopyCode", "Copy code", "", false),
        option("promptBtn-0", "Done", "", true),
    );
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

fn gift_redeem(state: &UiState, g: &GameState) -> Modal {
    let p = &state.prompt_input;
    let valid = !p.value.trim().is_empty() && g.decode_gift_code(&p.value).is_ok();
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    m.act("giftPasteClip", HitAction::GiftRedeemPaste);
    if valid {
        m.act("promptBtn-0", HitAction::GiftRedeemSubmit);
    }
    m.act("promptBtn-1", HitAction::ClosePrompt);
    let msg = if !p.error.is_empty() {
        warning(&p.error)
    } else if valid {
        "<div class=\"green\" style=\"font-weight:bold;\">Valid gift code!</div>".to_string()
    } else {
        String::new()
    };
    m.html = format!(
        "<h3>Redeem a gift</h3><div class=\"block\" style=\"font-size:11px;\">{}<div class=\"line\"></div>{}\
<div class=\"optionBox\" style=\"margin:4px;\"><a class=\"option smallFancyButton{}\" style=\"width:auto;text-align:center;\" data-hit=\"promptBtn-0\">Redeem</a>{}</div>\
<div style=\"height:24px;\">{msg}</div><div style=\"opacity:0.7;\">Once you redeem a gift, you will have to wait an hour before you can redeem another. Your game will save after redeeming.</div></div>\
<div class=\"optionBox\"><a class=\"option\" style=\"float:right;\" data-hit=\"promptBtn-1\">Cancel</a></div>",
        tiny_icon([34, 6]),
        input(&p.value, p.cursor, "paste code...", true, "padding:4px 8px;margin:8px 3px;"),
        if valid { "" } else { " disabled" },
        option("giftPasteClip", "Paste", "", false),
    );
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

fn mod_data(g: &GameState) -> Modal {
    let mut m = Modal::new(String::new(), W, Pos::Prompt, Z);
    let mut list = String::new();
    let keys: Vec<&String> = g.mod_save_data.keys().collect();
    for (i, k) in keys.iter().enumerate() {
        let hid = format!("modDel-{i}");
        let len = g.mod_save_data.get(*k).map_or(0, |s| s.len());
        list.push_str(&format!("<div style=\"text-align:left;\"><b>{}</b> ({len} chars) {}</div>", esc(k), option(&hid, "Delete", "warning", false)));
        m.act(hid, HitAction::ModDelete((*k).clone()));
    }
    if keys.is_empty() {
        list.push_str("<div>No mod data present.</div>");
    } else {
        list.push_str(&format!("<div class=\"line\"></div>{}", option("modDelAll", "Delete all", "warning", false)));
        m.act("modDelAll", HitAction::ModDeleteAll);
    }
    let opts = options_html(&mut m, &[("Back".into(), HitAction::ClosePrompt)], 0);
    m.html = format!(
        "<h3>Mod data</h3><div class=\"block\">{}<div></div>These are the mods present in your save data. You may delete some of this data to make your save file smaller.</div><div class=\"block\" style=\"font-size:11px;\">{list}</div>{opts}",
        tiny_icon([16, 5])
    );
    m.overflow = ("modScroll", "__prompt__");
    m.close = Some(("promptCloseX", HitAction::ClosePrompt));
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use cookie_engine::state::PromptOption;

    fn prompt(id: &str, raw: &str) -> PromptState {
        PromptState { id: id.into(), raw_content: raw.into(), options: vec![PromptOption { label: "Yes!".into(), action: "x".into() }], no_close: false, serial: 1, opened_at: 0.0 }
    }

    #[test]
    fn bare_prompt_bodies_get_the_games_block() {
        let (t, b) = title_and_body(&prompt("WipeSave", "<h3>Wipe save</h3>Do you <b>REALLY</b> want to?"));
        assert_eq!(t, "Wipe save");
        assert_eq!(b, "<div class=\"block\">Do you <b>REALLY</b> want to?</div>");
        let (t, _) = title_and_body(&prompt("SpendLump", "Spend 1 lump?"));
        assert_eq!(t, "Spend sugar lumps");
    }
}
