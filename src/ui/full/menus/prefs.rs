//! Options (`Game.onMenu == "prefs"`): the Steam build's General, Settings
//! and Mods blocks, then a Terminal block with this port's own settings.

use cookie_engine::loc::LANGS;
use cookie_engine::state::upgrade_id_by_name;
use cookie_engine::GameState;

use super::flow::{Deco, Inl, Sty, Vert};
use super::{draw_button, paint, tahoma, Atom, Btn, Ctx, Op, Page};
use crate::tui::screen::{DisplayMode, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{measure, Align, Family, Font, PxRect};
use crate::ui::helpers::fmt;
use crate::ui::middle_panel::{active_display_mode, display_mode_tip};
use crate::ui::state::UiState;

/// `.listing label`.
const LABEL: Sty = Sty::new(Font::new(Family::Tahoma, 11.0), 0x80ffffff).deco(Deco::Label);

fn label(items: &mut Vec<Inl>, text: &str) {
    items.push(Inl::Pad(8.0, LABEL));
    items.push(Inl::text(text, LABEL));
    items.push(Inl::Pad(8.0, LABEL));
}

fn button(page: &mut Page, items: &mut Vec<Inl>, b: Btn) {
    let inl = b.inl(page.atoms.len(), &tahoma(13.0));
    page.atom(Atom::Button(b));
    items.push(inl);
}

fn pref(page: &mut Page, items: &mut Vec<Inl>, key: &str, name: &str, on: bool, desc: Option<&str>) {
    let text = format!("{name} {}", if on { "ON" } else { "OFF" });
    button(page, items, Btn::pref(&text, on, format!("optToggle-{key}"), HitAction::TogglePref(key.to_string())));
    if let Some(d) = desc {
        label(items, &format!("({d})"));
    }
    items.push(Inl::Br);
}

/// `WritePrefButton` with `invert`: the button reads OFF and looks off while
/// the pref is set.
fn pref_inverted(page: &mut Page, items: &mut Vec<Inl>, key: &str, name: &str, set: bool, desc: Option<&str>) {
    let text = format!("{name} {}", if set { "OFF" } else { "ON" });
    button(page, items, Btn::pref(&text, !set, format!("optToggle-{key}"), HitAction::TogglePref(key.to_string())));
    if let Some(d) = desc {
        label(items, &format!("({d})"));
    }
    items.push(Inl::Br);
}

/// `.block` around one `.subsection` with `padding: 0`. `body` lays out the
/// listings from `y` and returns where they end.
fn block(page: &mut Page, y: &mut f64, mx: f64, mw: f64, title: &str, body: impl FnOnce(&mut Page, f64, f64, f64) -> f64) {
    let top = *y;
    let slot = page.ops.len();
    page.ops.push(Op::Block(PxRect::default()));
    let (sx, sw) = (mx + 5.0, mw - 10.0);
    let title_y = top + 1.0 + 6.0;
    let th = page.title(sx, title_y, sw, title, 0xffffff, false);
    let end = body(page, title_y, sx, sw).max(title_y + th + 8.0);
    let r = PxRect::new(mx + 4.0, top, mw - 8.0, end + 1.0 - top);
    page.ops[slot] = Op::Block(r);
    *y = r.bottom();
}

pub(super) fn build(state: &mut UiState, g: &GameState, mx: f64, mw: f64) -> Page {
    let mut page = Page::default();
    page.ops.push(Op::Section { y: 12.0, title: "Options" });
    let mut y = 54.0 + 12.0;
    let lang = LANGS.iter().find(|l| l.code == state.lang_code).map(|l| l.name_native).unwrap_or("English");
    let mut anchors: Vec<(String, usize)> = vec![("save".into(), 0)];

    // General (main.js `Game.UpdateMenu`, prefs).
    block(&mut page, &mut y, mx, mw, "General", |page, title_y, sx, sw| {
        if g.has("Wrapping paper") && g.ascension_mode == 0 {
            let can = g.cookies >= 1e9 && g.has_buff("Gifted out").is_none();
            let tip = |title: &str| {
                let mut s = format!("<b>{title}</b>");
                if g.has_buff("Gifted out").is_some() {
                    s.push_str("<br>You've already sent or redeemed a gift recently.");
                }
                if g.cookies < 1e9 {
                    s.push_str(&format!("<br>You need at least {} cookies in bank to send and receive gifts.", fmt(g, 1e9, 0)));
                }
                s
            };
            page.ops.push(Op::Gift {
                r: PxRect::new(sx, title_y + 7.0 - 32.0, sw, 96.0),
                can,
                tip_send: tip("Send a gift"),
                tip_redeem: tip("Redeem a gift"),
            });
        }
        let mut y = title_y + 36.0 + 8.0;
        let strut = tahoma(13.0);

        // Language: centered tag, globe and button, then a 2px clearing div.
        let mut items = Vec::new();
        let tag_w = 16.0 + measure(&paint::fancy(12.0), "Language: ", 0.0) + measure(&paint::fancy(12.0), lang, 0.0);
        let k = page.atom(Atom::LangTag(lang.to_string()));
        items.push(Inl::Atom { key: k, w: tag_w, v: Vert::middle(16.0, &strut) });
        let k = page.atom(Atom::Globe);
        items.push(Inl::Atom { key: k, w: 24.0, v: Vert::middle(16.0, &strut) });
        let change = Btn::auto("Change language", paint::fancy(15.0), 130.0, "changeLanguageOption", HitAction::ShowLangSelection).tooltip(Some(
            TooltipSource::Static(format!("<div class=\"name\">Change language</div><div class=\"line\"></div>Current: <b>{lang}</b>")),
        ));
        button(page, &mut items, change);
        y += 3.0;
        let laid = super::flow::layout(&items, super::flow::Bx::new(sx + 16.0, y, sw - 32.0, strut).align(Align::Center));
        y += laid.h + 2.0 + 3.0;
        page.ops.push(Op::Flow(laid));

        let mut items = Vec::new();
        button(page, &mut items, Btn::fancy("Save & Quit", "optBtn-saveQuit", HitAction::SaveAndQuit));
        page.listing(&mut y, sx, sw, &items, Align::Left);

        let mut items = Vec::new();
        let save = Btn::fancy("Save", "optBtn-save", HitAction::SaveNow)
            .tooltip(Some(TooltipSource::Static(format!("<b>Save file</b><br><small>{}</small>", state.save_path_display))));
        button(page, &mut items, save);
        label(&mut items, "Save manually (the game autosaves every 60 seconds; shortcut: ctrl+S)");
        page.listing(&mut y, sx, sw, &items, Align::Left);

        let mut items = Vec::new();
        button(page, &mut items, Btn::fancy("Export save", "optBtn-export", HitAction::ExportSave));
        button(page, &mut items, Btn::fancy("Import save", "optBtn-import", HitAction::ImportSave));
        label(&mut items, "You can use this to backup your save or to transfer it to another computer (shortcut for import: ctrl+O)");
        page.listing(&mut y, sx, sw, &items, Align::Left);

        let mut items = Vec::new();
        label(&mut items, "Delete all your progress, including your achievements");
        button(page, &mut items, Btn { warning: true, ..Btn::fancy("Wipe save", "optBtn-wipe", HitAction::TriggerHardReset) });
        page.listing(&mut y, sx, sw, &items, Align::Right);
        y
    });

    // Settings.
    y += 8.0;
    anchors.push(("audio".into(), y.round() as usize));
    let mut play_y = 0.0;
    block(&mut page, &mut y, mx, mw, "Settings", |page, title_y, sx, sw| {
        let mut y = title_y + 36.0 + 8.0;
        // Steam.writeCloudUI: the pref, then the "no access" note pulled up 8px.
        let mut items = Vec::new();
        pref(page, &mut items, "cloudSave", "Cloud saving", g.prefs.cloud_save, Some("allow use of Steam Cloud for save backups"));
        items.pop();
        page.listing(&mut y, sx, sw, &items, Align::Left);
        y -= 8.0;
        let note = Sty::new(tahoma(11.0), 0xffcc0000);
        let laid = super::flow::layout(
            &[Inl::text("No Cloud access at the moment.", note)],
            super::flow::Bx::new(sx + 12.0 + 16.0, y + 3.0, sw, tahoma(11.0)),
        );
        y += 3.0 + laid.h + 3.0;
        page.ops.push(Op::Flow(laid));

        let mut items = Vec::new();
        for music in [false, true] {
            let k = page.atom(Atom::Slider { music });
            items.push(Inl::Atom { key: k, w: 220.0, v: Vert::baseline(41.0, 41.0) });
        }
        items.push(Inl::Br);
        let p = &g.prefs;
        pref(page, &mut items, "bgMusic", "Music in background", p.bg_music, Some("music will keep playing even when the game window isn't focused"));
        pref(page, &mut items, "fullscreen", "Fullscreen", p.fullscreen, None);
        pref(page, &mut items, "fancy", "Fancy graphics", p.fancy, Some("visual improvements; disabling may improve performance"));
        pref(page, &mut items, "filters", "CSS filters", p.filters, Some("cutting-edge visual improvements; disabling may improve performance"));
        pref(page, &mut items, "particles", "Particles", p.particles, Some("cookies falling down, etc; disabling may improve performance"));
        pref(page, &mut items, "numbers", "Numbers", p.numbers, Some("numbers that pop up when clicking the cookie"));
        pref(page, &mut items, "milk", "Milk", p.milk, Some("only appears with enough achievements"));
        pref(page, &mut items, "cursors", "Cursors", p.cursors, Some("visual display of your cursors"));
        pref(page, &mut items, "wobbly", "Wobbly cookie", p.wobbly, Some("your cookie will react when you click it"));
        pref(page, &mut items, "cookiesound", "Alt cookie sound", p.cookiesound, Some("how your cookie sounds when you click on it"));
        pref(page, &mut items, "crates", "Icon crates", p.crates, Some("display boxes around upgrades and achievements in Stats"));
        pref(page, &mut items, "monospace", "Alt font", p.monospace, Some("your cookies are displayed using a monospace font"));
        pref_inverted(page, &mut items, "format", "Short numbers", p.format, Some("shorten big numbers"));
        pref(page, &mut items, "notifs", "Fast notes", p.notifs, Some("notifications disappear much faster"));
        pref(page, &mut items, "extraButtons", "Extra buttons", p.extra_buttons, Some("add options on buildings like Mute"));
        pref(page, &mut items, "askLumps", "Lump confirmation", p.ask_lumps, Some("the game will ask you to confirm before spending sugar lumps"));
        pref_inverted(page, &mut items, "notScary", "Scary stuff", p.not_scary, None);
        pref(page, &mut items, "timeout", "Sleep mode timeout", p.timeout, Some("on slower computers, the game will put itself in sleep mode when it's inactive and starts to lag out; offline CpS production kicks in during sleep mode"));
        pref(page, &mut items, "screenreader", "Screen reader mode", p.screenreader, Some("allows optimizations for screen readers; game will reload"));
        play_y = y;
        page.listing(&mut y, sx, sw, &items, Align::Left);
        y
    });
    anchors.push(("play".into(), play_y.round() as usize));

    // Mods (Steam.writeModUI): the port supports checking mod data.
    y += 8.0;
    block(&mut page, &mut y, mx, mw, "Mods", |page, title_y, sx, sw| {
        let y = title_y + 36.0 + 8.0;
        let mut items = Vec::new();
        let b = Btn { margin: [4.0; 4], align: Align::Center, ..Btn::fancy("Check mod data", "optBtn-modData", HitAction::CheckModData) };
        items.push(b.inl(page.atoms.len(), &tahoma(14.0)));
        page.atom(Atom::Button(b));
        let laid = super::flow::layout(&items, super::flow::Bx::new(sx, y, sw, tahoma(14.0)).align(Align::Center));
        let end = y + laid.h;
        page.ops.push(Op::Flow(laid));
        end
    });

    // Terminal: this port's own settings in the same style.
    y += 8.0;
    anchors.push(("view".into(), y.round() as usize));
    block(&mut page, &mut y, mx, mw, "Terminal", |page, title_y, sx, sw| {
        let mut y = title_y + 36.0 + 8.0;
        let mut items = Vec::new();
        let active = active_display_mode(state);
        for mode in DisplayMode::ALL {
            let disabled = mode == DisplayMode::Full && state.full_status.is_disabled();
            let on = mode == active;
            let (tip, _) = display_mode_tip(state, mode);
            let b = Btn {
                light: Some(on),
                off: !on,
                disabled,
                ..Btn::auto(mode.label(), paint::fancy(12.0), 0.0, format!("displayMode-{}", mode.as_str()), HitAction::SetDisplayMode(mode))
            };
            button(page, &mut items, b.tooltip(Some(TooltipSource::Static(tip))));
        }
        label(&mut items, "(display mode; F7 cycles)");
        items.push(Inl::Br);
        let toggle = |page: &mut Page, items: &mut Vec<Inl>, id: &str, name: &str, on: bool, action: HitAction, desc: &str| {
            let text = format!("{name} {}", if on { "ON" } else { "OFF" });
            button(page, items, Btn::pref(&text, on, id, action));
            label(items, &format!("({desc})"));
            items.push(Inl::Br);
        };
        toggle(page, &mut items, "optToggle-eco", "Eco mode", state.eco, HitAction::ToggleEco, "8 FPS cap with normal game speed");
        toggle(
            page,
            &mut items,
            "optToggle-updateCheck",
            "Update check",
            state.update_check_enabled,
            HitAction::ToggleUpdateCheck,
            "check GitHub Releases for a newer version on startup",
        );
        let p = &g.prefs;
        pref(page, &mut items, "warn", "Closing warning", p.warn, Some("the game will ask you to confirm when you quit"));
        pref(page, &mut items, "customGrandmas", "Custom grandmas", p.custom_grandmas, Some("some grandmas will be named after Patreon supporters"));
        pref(page, &mut items, "autosave", "Autosave", p.autosave, Some("the game saves every 60 seconds"));
        pref(page, &mut items, "showBackupWarning", "Backup reminders", p.show_backup_warning, Some("remind you to back up your save when it's due"));
        page.listing(&mut y, sx, sw, &items, Align::Left);

        let mut items = Vec::new();
        button(page, &mut items, Btn::fancy("Save to file", "optBtn-saveFile", HitAction::OpenSaveFileModal));
        button(page, &mut items, Btn::fancy("Load from file", "optBtn-loadFile", HitAction::OpenLoadFileModal));
        label(&mut items, "Use this to keep backups on your computer");
        page.listing(&mut y, sx, sw, &items, Align::Left);

        if state.has_steam_save {
            let mut items = Vec::new();
            let b = Btn { color: 0xece2b6, ..Btn::fancy("Import Steam save", "optBtn-importSteam", HitAction::ImportSteamSave) };
            button(page, &mut items, b.tooltip(Some(TooltipSource::Static(format!(
                "<div class=\"name\">Import Steam save.cki</div><div class=\"line\"></div>Reads your Steam save (read-only) into this TUI.<br><small>{}</small>",
                state.steam_save_display
            )))));
            label(&mut items, "Load your Steam bakery into this terminal game");
            page.listing(&mut y, sx, sw, &items, Align::Left);
        }

        let mut items = Vec::new();
        let update_label = match &state.available_update {
            Some(v) => format!("Update to v{v}"),
            None => "Check for updates".to_string(),
        };
        let upd = Btn {
            disabled: state.update_in_progress,
            color: if state.available_update.is_some() { 0xece2b6 } else { 0xcccccc },
            ..Btn::fancy(&update_label, "optBtn-update", HitAction::CheckForUpdates)
        };
        button(page, &mut items, upd.tooltip(Some(TooltipSource::Static(format!(
            "<div class=\"name\">Cookie Clicker TUI v{}</div><div class=\"line\"></div>Check GitHub Releases for a newer version and update in-place.",
            crate::updater::CURRENT_VERSION
        )))));
        button(page, &mut items, Btn::fancy("Hotkeys", "optBtn-hotkeys", HitAction::ToggleHelp));
        page.listing(&mut y, sx, sw, &items, Align::Left);

        // The save file, with its full path as a tooltip.
        let path_sty = Sty::new(tahoma(11.0), 0x80ffffff);
        let mut items = Vec::new();
        items.push(Inl::text(format!("Save file: {}", state.save_path_display), path_sty));
        let top = y;
        page.listing(&mut y, sx, sw, &items, Align::Left);
        page.ops.push(Op::Hit {
            r: PxRect::new(sx + 16.0, top, sw - 32.0, y - top),
            id: "profilePath".into(),
            tip: format!("<b>TUI save</b><br>{}", state.save_path_display),
        });

        let mut owned = Vec::new();
        for (uname, lbl) in [
            ("Milk selector", "Milk selector"),
            ("Background selector", "Background selector"),
            ("Golden cookie sound selector", "Golden cookie sound"),
            ("Jukebox", "Jukebox"),
        ] {
            if let Some(uid) = upgrade_id_by_name(uname).filter(|&u| g.upgrades[u].unlocked) {
                owned.push(Btn { color: 0xece2b6, ..Btn::fancy(lbl, format!("optBtn-selector-{uid}"), HitAction::ClickUpgradeStore(uid)) });
            }
        }
        if !owned.is_empty() {
            let mut items = Vec::new();
            for b in owned {
                button(page, &mut items, b);
            }
            page.listing(&mut y, sx, sw, &items, Align::Left);
        }

        if g.sesame {
            let mut items = Vec::new();
            button(page, &mut items, Btn::fancy("Debug panel", "optBtn-sesamePanel", HitAction::ToggleSesamePanel));
            button(page, &mut items, Btn::fancy("x1000 cookies", "optBtn-sesameX1000", HitAction::SesameAction("x1000".into())));
            button(page, &mut items, Btn::fancy("Golden cookie", "optBtn-sesameGolden", HitAction::SpawnSesameGolden));
            button(page, &mut items, Btn { warning: true, ..Btn::fancy("Ruin the fun", "optBtn-sesameRuin", HitAction::SesameAction("ruin".into())) });
            page.listing(&mut y, sx, sw, &items, Align::Left);
        }
        y
    });

    // `<div style="height:128px;"></div>` after the last block's margin.
    page.h = y + 8.0 + 128.0;
    state.options_anchors = anchors;
    page
}

/// `#giftStuff`: the gift icon and Send/Redeem options floated right in the
/// General title (`r` starts 32px above the title's text line).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_gift(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, ctx: &Ctx, r: &PxRect, can: bool, tip_send: &str, tip_redeem: &str) {
    let c = &ctx.c;
    let alpha = if can { 1.0 } else { 0.5 };
    let icon = PxRect::new(r.right() - 48.0 + 4.0, r.y - 4.0, 48.0, 48.0);
    paint::shadowed(screen, sprites, c, "icons.png", paint::icon_src([34, 6]), &icon, alpha);
    let font = Font::new(Family::Merriweather, 12.0);
    let mut y = r.y + 40.0;
    for (label, id, action, tip) in [
        ("Send", "optBtn-giftSend", HitAction::OpenGiftSend, tip_send),
        ("Redeem", "optBtn-giftRedeem", HitAction::OpenGiftRedeem, tip_redeem),
    ] {
        let b = Btn {
            margin: [0.0, 0.0, 2.0, 0.0],
            disabled: !can,
            ..Btn::auto(label, font, 0.0, id, action)
        }
        .tooltip(Some(TooltipSource::Static(format!("<div style=\"min-width:200px;text-align:center;font-size:11px;\">{tip}</div>"))));
        let br = PxRect::new(r.right() - b.border_w(), y, b.border_w(), b.border_h());
        draw_button(screen, state, sprites, c, &b, &br);
        y += b.border_h() + 2.0;
    }
}
