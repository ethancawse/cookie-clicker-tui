//! Statistics (`Game.onMenu == "stats"`): General, Special, Prestige,
//! Upgrades and Achievements on one scrolling page, as `Game.UpdateMenu`.

use std::sync::LazyLock;

use cookie_engine::data::{AchievPool, Pool, ACHIEVEMENTS, DRAGON_LEVELS, MILKS, SANTA_LEVELS, SEASONS, UPGRADES};
use cookie_engine::format::say_time;
use cookie_engine::state::GAME_FPS;
use cookie_engine::GameState;

use super::flow::{self, Bx, Inl, Sty, Vert};
use super::{paint, sty_b, sty_n, tahoma, Atom, Crates, Ctx, Op, Page, Trophies, Trophy};
use crate::tui::richtext::strip_html;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, measure, Align, Family, Font, PxRect, SHADOW_SOFT};
use crate::ui::helpers::{fmt, get_milk_visual};
use crate::ui::state::UiState;

/// `Game.ascensionModes`: display name, icon and description.
const MODES: [(&str, [u16; 2], &str); 3] = [
    ("None", [10, 0], "No special modifiers."),
    (
        "Born again",
        [2, 7],
        "This run will behave as if you'd just started the game from scratch. Prestige levels and heavenly upgrades will have no effect, as will sugar lumps and building levels. Perma-upgrades and minigames will be unavailable.<div class=\"line\"></div>Some achievements are only available in this mode.",
    ),
    (
        "Trigger finger",
        [12, 0],
        "In this run, scrolling your mouse wheel on the cookie counts as clicking it. Some upgrades introduce new clicking behaviors.<br>No clicking achievements may be obtained in this mode.<div class=\"line\"></div>Reaching 1 quadrillion cookies in this mode unlocks a special heavenly upgrade.",
    ),
];

/// Upgrades and achievements sorted by `order` (stable, like `Array.sort`).
static SORTED: LazyLock<(Vec<usize>, Vec<usize>)> = LazyLock::new(|| {
    let mut u: Vec<usize> = (0..UPGRADES.len()).collect();
    u.sort_by(|&a, &b| UPGRADES[a].order.partial_cmp(&UPGRADES[b].order).unwrap_or(std::cmp::Ordering::Equal));
    let mut a: Vec<usize> = (0..ACHIEVEMENTS.len()).collect();
    a.sort_by(|&x, &y| ACHIEVEMENTS[x].order.partial_cmp(&ACHIEVEMENTS[y].order).unwrap_or(std::cmp::Ordering::Equal));
    (u, a)
});

fn say(g: &GameState, frames: f64) -> String {
    strip_html(&say_time(frames, -1, GAME_FPS, &g.loc, g.prefs.format))
}

/// Builds the page and returns the content y of the Upgrades and
/// Achievements titles, for `state.stats_tab` jumps.
pub(super) fn build(g: &GameState, mx: f64, mw: f64) -> (Page, (f64, f64)) {
    let mut page = Page::default();
    let b = sty_b(13.0);
    let n = sty_n(13.0);
    let small = Sty::new(tahoma(11.0), 0xffffffff).opacity(0.9);
    page.ops.push(Op::Section { y: 12.0, title: "Statistics" });
    // `.subsection` (padding 8px 0) after the section's 12px margin.
    let mut y = 54.0 + 12.0;
    let begin = |page: &mut Page, y: &mut f64, title: &str| -> f64 {
        *y += 8.0 + 6.0;
        let t = *y;
        *y += page.title(mx, t, mw, title, 0xffffff, false) + 8.0;
        t
    };
    let listing = |page: &mut Page, y: &mut f64, items: &[Inl]| {
        page.listing(y, mx, mw, items, Align::Left);
    };
    let price = |page: &mut Page, items: &mut Vec<Inl>, icon: &'static str, text: String, tiny: Option<String>| {
        let font = tahoma(13.0).bold();
        let w = 18.0 + measure(&font, &text, 0.0);
        let k = page.atom(Atom::Price { icon, text, tiny });
        items.push(Inl::Atom { key: k, w, v: Vert::text(&font) });
    };

    // General.
    begin(&mut page, &mut y, "General");
    let tiny = !g.has_achiev("Tiny cookie");
    let mut tiny_n = 0;
    let mut tiny_id = || {
        tiny_n += 1;
        tiny.then(|| if tiny_n == 1 { "tinyCookieEasterEgg".to_string() } else { format!("tinyCookieEasterEgg-{tiny_n}") })
    };
    let cookie_row = |page: &mut Page, y: &mut f64, label: &str, v: f64, id: Option<String>| {
        let mut items = vec![Inl::text(label, b), Inl::text(" ", n)];
        price(page, &mut items, "money.png", fmt(g, v, 0), id);
        listing(page, y, &items);
    };
    cookie_row(&mut page, &mut y, "Cookies in bank:", g.cookies, tiny_id());
    cookie_row(&mut page, &mut y, "Cookies baked (this ascension):", g.cookies_earned, tiny_id());
    cookie_row(&mut page, &mut y, "Cookies baked (all time):", g.cookies_earned + g.cookies_reset, tiny_id());
    if g.cookies_reset > 0.0 {
        cookie_row(&mut page, &mut y, "Cookies forfeited by ascending:", g.cookies_reset, tiny_id());
    }
    let now = g.current_time_ms();
    let run_secs = ((now - g.start_date) / 1000.0).max(0.0);
    if g.resets > 0 {
        let full = say(g, ((now - g.full_date) / 1000.0).max(0.0) * g.fps);
        let full = if g.full_date == 0.0 || full.is_empty() { "a long while".to_string() } else { full };
        let text = format!(" {full} ago, with {} ascension{}", fmt(g, g.resets as f64, 0), if g.resets == 1 { "" } else { "s" });
        listing(&mut page, &mut y, &[Inl::text("Legacy started:", b), Inl::text(text, n)]);
    }
    let start = say(g, run_secs * g.fps);
    let start = if start.is_empty() { " just now".to_string() } else { format!(" {start} ago") };
    listing(&mut page, &mut y, &[Inl::text("Run started:", b), Inl::text(start, n)]);
    listing(&mut page, &mut y, &[Inl::text("Buildings owned:", b), Inl::text(format!(" {}", fmt(g, g.buildings_owned as f64, 0)), n)]);
    let mut items = vec![
        Inl::text("Cookies per second:", b),
        Inl::text(format!(" {} ", fmt(g, g.cookies_ps, 1)), n),
        Inl::text(format!("(multiplier: {}%)", fmt(g, (g.global_cps_mult * 100.0).round(), 1)), small),
    ];
    if g.cps_sucked > 0.0 {
        items.push(Inl::text(" ", small));
        items.push(Inl::text(format!("(withered: {}%)", fmt(g, (g.cps_sucked * 100.0).round(), 1)), Sty { color: 0xffcc0000, ..small }));
    }
    listing(&mut page, &mut y, &items);
    listing(
        &mut page,
        &mut y,
        &[
            Inl::text("Raw cookies per second:", b),
            Inl::text(format!(" {} ", fmt(g, g.cookies_ps_raw, 1)), n),
            Inl::text(format!("(highest this ascension: {})", fmt(g, g.cookies_ps_raw_highest, 1)), small),
        ],
    );
    listing(&mut page, &mut y, &[Inl::text("Cookies per click:", b), Inl::text(format!(" {}", fmt(g, g.computed_mouse_cps, 1)), n)]);
    listing(&mut page, &mut y, &[Inl::text("Cookie clicks:", b), Inl::text(format!(" {}", fmt(g, g.cookie_clicks as f64, 0)), n)]);
    listing(&mut page, &mut y, &[Inl::text("Hand-made cookies:", b), Inl::text(format!(" {}", fmt(g, g.handmade_cookies, 0)), n)]);
    listing(
        &mut page,
        &mut y,
        &[
            Inl::text("Golden cookie clicks:", b),
            Inl::text(format!(" {} ", fmt(g, g.golden_clicks_local as f64, 0)), n),
            Inl::text(format!("(all time: {})", fmt(g, g.golden_clicks as f64, 0)), small),
        ],
    );
    let drop = g.drop_rate_mult();
    if drop != 1.0 {
        listing(&mut page, &mut y, &[Inl::text("Random drop multiplier:", b), Inl::text(" ", n), Inl::text("x", small), Inl::text(fmt(g, drop, 2), n)]);
    }
    if g.cookies_sent > 0 || g.cookies_received > 0 {
        let mut items = Vec::new();
        if g.cookies_sent > 0 {
            items.push(Inl::text("Cookies gifted:", b));
            items.push(Inl::text(format!(" {}", fmt(g, g.cookies_sent as f64, 0)), n));
        }
        if g.cookies_received > 0 {
            if g.cookies_sent > 0 {
                items.push(Inl::text(" / ", b));
            }
            items.push(Inl::text("Cookies received:", b));
            items.push(Inl::text(format!(" {}", fmt(g, g.cookies_received as f64, 0)), n));
        }
        listing(&mut page, &mut y, &items);
    }
    // `<br>` in the 14px subsection, then the version.
    y += 14.0;
    listing(&mut page, &mut y, &[Inl::text("Running version:", b), Inl::text(format!(" {}", g.version), n)]);
    y += 8.0;

    // Special.
    let research = say(g, g.research_t);
    let pledge = say(g, g.pledge_t);
    let season = say(g, g.season_t);
    let wrath = match g.elder_wrath {
        1 => "awoken",
        2 => "displeased",
        3 => "angered",
        0 if g.pledges > 0 => "appeased",
        _ => "",
    };
    let santa = g.has("A festive hat");
    let dragon = g.has("A crumbly egg");
    if !research.is_empty() || !wrath.is_empty() || !pledge.is_empty() || santa || dragon || !g.season.is_empty() || g.resets > 0 || g.can_lumps() {
        begin(&mut page, &mut y, "Special");
        if g.resets > 0 {
            let (name, icon, desc) = MODES[(g.ascension_mode as usize).min(2)];
            let k = page.atom(Atom::Mode {
                icon,
                text_w: measure(&tahoma(13.0), name, 0.0),
                tip: format!("<div style=\"min-width:200px;text-align:center;font-size:11px;\">{desc}</div>"),
            });
            listing(
                &mut page,
                &mut y,
                &[Inl::text("Challenge mode:", b), Inl::Atom { key: k, w: 24.0, v: Vert::baseline(5.0, 5.0) }, Inl::text(name, n)],
            );
        }
        if !g.season.is_empty() {
            let name = SEASONS.iter().find(|s| s.key == g.season).map_or(g.season.as_str(), |s| s.name);
            let mut items = vec![Inl::text("Seasonal event:", b), Inl::text(format!(" {name}"), n)];
            if !season.is_empty() {
                items.push(Inl::text(" ", n));
                items.push(Inl::text(format!("({season} remaining)"), small));
            }
            listing(&mut page, &mut y, &items);
            if g.season == "fools" {
                listing(
                    &mut page,
                    &mut y,
                    &[Inl::text("Money made from selling cookies :", b), Inl::text(format!(" {} cookie dollars", fmt(g, g.cookies_earned * 0.08, 2)), n)],
                );
                if g.buildings[17].highest > 0 {
                    let tv = ((run_secs / 60.0 / 60.0) * (g.buildings[17].highest as f64 * 0.13) + 1.0).floor();
                    listing(&mut page, &mut y, &[Inl::text("TV show seasons produced :", b), Inl::text(format!(" {}", fmt(g, tv, 0)), n)]);
                }
            }
        }
        if !research.is_empty() {
            listing(&mut page, &mut y, &[Inl::text("Research:", b), Inl::text(format!(" {research} remaining"), n)]);
        }
        if !wrath.is_empty() {
            listing(&mut page, &mut y, &[Inl::text("Grandmatriarchs status:", b), Inl::text(format!(" {wrath}"), n)]);
        }
        if !pledge.is_empty() {
            listing(&mut page, &mut y, &[Inl::text("Pledge:", b), Inl::text(format!(" {pledge} remaining"), n)]);
        }
        if g.wrinklers_popped > 0 {
            listing(&mut page, &mut y, &[Inl::text("Wrinklers popped:", b), Inl::text(format!(" {}", fmt(g, g.wrinklers_popped as f64, 0)), n)]);
        }
        if g.can_lumps() && g.lumps_total > -1.0 {
            let mut items = vec![Inl::text("Sugar lumps harvested:", b), Inl::text(" ", n)];
            price(&mut page, &mut items, "sugarLump.png", fmt(g, g.lumps_total, 0), None);
            listing(&mut page, &mut y, &items);
        }
        if g.reindeer_clicked > 0 {
            listing(&mut page, &mut y, &[Inl::text("Reindeer found:", b), Inl::text(format!(" {}", fmt(g, g.reindeer_clicked as f64, 0)), n)]);
        }
        let trophies = |page: &mut Page, y: &mut f64, step_x: f64, items: Vec<Trophy>| {
            let cols = ((mw / step_x).floor() as usize).max(1);
            let rows = items.len().div_ceil(cols);
            page.ops.push(Op::Trophies(Trophies { x: mx + (step_x - 48.0) / 2.0, y: *y + 2.0, step_x, cols, items }));
            *y += rows as f64 * 52.0;
        };
        if santa {
            listing(&mut page, &mut y, &[Inl::text("Santa stages unlocked:", b)]);
            let items = (0..=g.santa_level.min(SANTA_LEVELS.len() - 1))
                .map(|i| Trophy {
                    file: "santa.png",
                    src: [i as f64 * 96.0, 0.0, 96.0, 96.0],
                    id: format!("santaStage-{i}"),
                    tip: format!("<div class=\"name\">{}</div><div class=\"line\"></div>Santa stage {i}/14.", SANTA_LEVELS[i]),
                })
                .collect();
            trophies(&mut page, &mut y, 52.0, items);
        }
        if dragon {
            listing(&mut page, &mut y, &[Inl::text("Dragon training:", b)]);
            let n = DRAGON_LEVELS.len();
            let items = [0, 4, 8, n - 3, n - 2, n - 1]
                .into_iter()
                .filter(|&lv| g.dragon_level >= lv)
                .map(|lv| Trophy {
                    file: "dragon.png",
                    src: [DRAGON_LEVELS[lv].pic as f64 * 96.0, 0.0, 96.0, 96.0],
                    id: format!("dragonStage-{lv}"),
                    tip: format!("<div class=\"name\">{}</div><div class=\"line\"></div>Dragon training stage {lv}.", DRAGON_LEVELS[lv].name),
                })
                .collect();
            trophies(&mut page, &mut y, 52.0, items);
        }
        y += 8.0;
    }

    // Upgrades by pool, in `order`.
    let (order_u, order_a) = &*SORTED;
    let neuromancy = g.has("Neuromancy");
    let shown = |id: usize| g.upgrades[id].bought || neuromancy || (g.sesame && UPGRADES[id].pool == Pool::Debug);
    let (mut prestige, mut normal, mut cookie, mut debug) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut prestige_total, mut prestige_owned, mut upgrades_total) = (0usize, 0usize, 0usize);
    for &id in order_u {
        let pool = UPGRADES[id].pool;
        match pool {
            Pool::Prestige => {
                prestige_total += 1;
                prestige_owned += g.upgrades[id].bought as usize;
            }
            Pool::Normal | Pool::Cookie | Pool::Tech => upgrades_total += 1,
            _ => {}
        }
        if !shown(id) {
            continue;
        }
        match pool {
            Pool::Debug => debug.push(id),
            Pool::Prestige => prestige.push(id),
            Pool::Cookie => cookie.push(id),
            Pool::Toggle => {}
            _ => normal.push(id),
        }
    }
    let crates_on = g.prefs.crates;
    let crate_box = |page: &mut Page, y: &mut f64, upgrade: bool, mode: &'static str, heavenly: bool, ids: Vec<usize>| {
        let margin = if heavenly { 12.0 } else if crates_on { 6.0 } else { 2.0 };
        let step = 48.0 + margin * 2.0;
        let cols = (((mw - 32.0) / step).floor() as usize).max(1);
        let rows = ids.len().div_ceil(cols);
        page.ops.push(Op::Crates(Crates { x: mx + 16.0 + margin, y: *y + 3.0 + margin, step, cols, upgrade, mode, ids }));
        // padding 3px 16px 12px, margin-bottom -12px.
        *y += 3.0 + rows as f64 * step + 12.0 - 12.0;
    };

    if g.prestige > 0.0 || !prestige.is_empty() {
        begin(&mut page, &mut y, "Prestige");
        let top = y;
        let content = mx + 16.0;
        page.ops.push(Op::Icon { r: PxRect::new(content + 4.0, top + 3.0, 48.0, 48.0), icon: [19, 7] });
        let heavenly = g.get_heavenly_multiplier();
        let title = Sty::new(Font::new(Family::Merriweather, 22.0), 0xffffffff).shadows(SHADOW_SOFT);
        let items = [
            Inl::text(format!("Prestige level: {}", fmt(g, g.prestige, 0)), title),
            Inl::text(format!(" at {}% of its potential ", fmt(g, heavenly * 100.0, 1)), n),
            Inl::text(format!("(+{}% CpS)", fmt(g, g.prestige * g.heavenly_power * heavenly, 1)), b),
            Inl::Br,
            Inl::text("Heavenly chips: ", n),
            Inl::text(fmt(g, g.heavenly_chips, 0), b),
        ];
        let float_bottom = top + 3.0 + 48.0;
        let mut bx = Bx::new(content, top + 3.0 + 8.0, mw - 32.0, tahoma(13.0));
        bx.float = Some((56.0, float_bottom));
        let laid = flow::layout(&items, bx);
        y = (top + 3.0 + 8.0 + laid.h + 3.0).max(float_bottom);
        page.ops.push(Op::Flow(laid));
        if !prestige.is_empty() {
            let pct = (prestige_owned * 100) / prestige_total.max(1);
            listing(&mut page, &mut y, &[Inl::text("Prestige upgrades unlocked:", b), Inl::text(format!(" {prestige_owned}/{prestige_total} ({pct}%)"), n)]);
            crate_box(&mut page, &mut y, true, "prestige", true, prestige);
        }
        y += 8.0;
    }

    let upgrades_y = {
        let t = begin(&mut page, &mut y, "Upgrades");
        if !debug.is_empty() {
            listing(&mut page, &mut y, &[Inl::text("Debug", b)]);
            crate_box(&mut page, &mut y, true, "debug", false, debug);
        }
        let pct = (g.upgrades_owned as usize * 100) / upgrades_total.max(1);
        listing(&mut page, &mut y, &[Inl::text("Upgrades unlocked:", b), Inl::text(format!(" {}/{upgrades_total} ({pct}%)", g.upgrades_owned), n)]);
        crate_box(&mut page, &mut y, true, "upgrades", false, normal);
        if !cookie.is_empty() {
            listing(&mut page, &mut y, &[Inl::text("Cookies", b)]);
            crate_box(&mut page, &mut y, true, "cookie", false, cookie);
        }
        y += 8.0;
        t
    };

    let achievs_y = begin(&mut page, &mut y, "Achievements");
    let (mut total, mut other) = (0usize, 0usize);
    let mut normal_a = Vec::new();
    let mut shadow_a = Vec::new();
    for &id in order_a {
        match ACHIEVEMENTS[id].pool {
            AchievPool::Normal => {
                total += 1;
                normal_a.push(id);
            }
            AchievPool::Shadow if g.achievements[id].won => {
                other += 1;
                shadow_a.push(id);
            }
            _ => other += g.achievements[id].won as usize,
        }
    }
    let pct = (g.achievements_owned as usize * 100) / total.max(1);
    let mut items = vec![Inl::text("Achievements unlocked:", b), Inl::text(format!(" {}/{total} ({pct}%)", g.achievements_owned), n)];
    if other > 0 {
        items.push(Inl::text(format!(" (+{other})"), Sty::new(tahoma(10.0).bold(), 0xff7700aa)));
    }
    listing(&mut page, &mut y, &items);
    if g.kitten_mult > 1.0 {
        listing(&mut page, &mut y, &[Inl::text("Kitten multiplier:", b), Inl::text(format!(" {}%", fmt(g, g.kitten_mult * 100.0, 0)), n)]);
    }
    listing(&mut page, &mut y, &[Inl::text("Milk:", b), Inl::text(format!(" {}", get_milk_visual(g).name), n)]);
    listing(&mut page, &mut y, &[Inl::text("Milk flavors unlocked:", b)]);
    let milks: Vec<Trophy> = MILKS
        .iter()
        .enumerate()
        .take_while(|(i, _)| g.milk_progress >= *i as f64)
        .map(|(i, m)| {
            let req = if i == 0 { "starter milk".to_string() } else { format!("for {} achievements", fmt(g, (i * 25) as f64, 0)) };
            Trophy {
                file: "icons.png",
                src: paint::icon_src(m.icon),
                id: format!("milkRank-{i}"),
                tip: format!("<div class=\"name\">Rank {} - {}</div><div class=\"line\"></div><small>({req})</small>", i + 1, m.name),
            }
        })
        .collect();
    {
        let cols = ((mw / 48.0).floor() as usize).max(1);
        let rows = milks.len().div_ceil(cols);
        page.ops.push(Op::Trophies(Trophies { x: mx, y: y + 2.0, step_x: 48.0, cols, items: milks }));
        y += rows as f64 * 52.0;
    }
    listing(
        &mut page,
        &mut y,
        &[Inl::text("(Milk is gained with each achievement. It can unlock unique upgrades over time.)", Sty::new(tahoma(11.0), 0xffffffff).opacity(0.75))],
    );
    crate_box(&mut page, &mut y, false, "achievs", false, normal_a);
    if !shadow_a.is_empty() {
        listing(
            &mut page,
            &mut y,
            &[
                Inl::text("Shadow achievements", b),
                Inl::text(" ", n),
                Inl::text("(These are feats that are either unfair or difficult to attain. They do not give milk.)", small),
            ],
        );
        crate_box(&mut page, &mut y, false, "shadow", false, shadow_a);
    }
    y += 8.0;
    page.h = y + 128.0;
    (page, (upgrades_y, achievs_y))
}

pub(super) fn draw_trophies(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, ctx: &Ctx, t: &Trophies) {
    let c = &ctx.c;
    for (i, tr) in t.items.iter().enumerate() {
        let (col, row) = (i % t.cols, i / t.cols);
        let mut r = PxRect::new(t.x + col as f64 * t.step_x, t.y + row as f64 * 52.0 + ctx.dy, 48.0, 48.0);
        if !ctx.visible(r.y - ctx.dy, r.bottom() + 6.0 - ctx.dy) {
            continue;
        }
        if c.hover(state, &r) {
            r.y -= 1.0;
        }
        paint::shadowed(screen, sprites, c, tr.file, tr.src, &r, 1.0);
        let mut hit = c.hit(tr.id.clone(), &r, 18);
        hit.tooltip = Some(TooltipSource::Static(tr.tip.clone()));
        screen.add_hit(hit);
    }
}

/// `Game.crate(me, 'stats')` for each id of a crate box.
pub(super) fn draw_crates(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, ctx: &Ctx, cr: &Crates) {
    let c = &ctx.c;
    let rows = cr.ids.len().div_ceil(cr.cols);
    // Only the rows inside the view.
    let first = (((ctx.view.y - ctx.dy - cr.y - 48.0) / cr.step).floor().max(0.0)) as usize;
    let last = ((((ctx.view.bottom() - ctx.dy - cr.y + 20.0) / cr.step).ceil()).max(0.0) as usize).min(rows);
    let frames = g.prefs.crates;
    for row in first..last {
        for col in 0..cr.cols {
            let Some(&id) = cr.ids.get(row * cr.cols + col) else {
                break;
            };
            let mut r = PxRect::new(cr.x + col as f64 * cr.step, cr.y + row as f64 * cr.step + ctx.dy, 48.0, 48.0);
            let hover = c.hover(state, &r);
            let heavenly = cr.upgrade && UPGRADES[id].pool == Pool::Prestige;
            let shadow = !cr.upgrade && ACHIEVEMENTS[id].pool == AchievPool::Shadow;
            let enabled = if cr.upgrade { g.upgrades[id].bought } else { g.achievements[id].won };
            let icon = if cr.upgrade {
                UPGRADES[id].icon
            } else if enabled {
                ACHIEVEMENTS[id].icon
            } else {
                [0, 7]
            };
            let alpha = if enabled || hover {
                1.0
            } else if heavenly {
                0.8
            } else if !frames {
                0.3
            } else {
                1.0
            };
            if hover {
                r.y -= 1.0;
            }
            // The crate box's drop-shadow, under everything.
            let frame = if heavenly {
                let tile = if hover { 88.0 } else if enabled { 0.0 } else { 176.0 };
                Some(("ascendSlot.png", [tile, 0.0, 88.0, 88.0], r.inset(-20.0, -20.0, -20.0, -20.0)))
            } else if frames {
                let tx = if enabled && hover { 120.0 } else if enabled { 0.0 } else { 60.0 };
                let ty = if shadow { 60.0 } else { 0.0 };
                Some(("upgradeFrame.png", [tx, ty, 60.0, 60.0], r.inset(-6.0, -6.0, -6.0, -6.0)))
            } else {
                None
            };
            if let Some((file, src, fr)) = &frame {
                paint::drop_shadow(screen, sprites, c, file, *src, fr, alpha);
            }
            paint::drop_shadow(screen, sprites, c, "icons.png", paint::icon_src(icon), &r, alpha);
            if frames && !heavenly {
                css::fill(screen, c, &r, 0x40000000);
            }
            css::image(screen, sprites, c, "icons.png", Some(paint::icon_src(icon)), &r, &BlitOpts { alpha_scale: alpha, ..Default::default() });
            if let Some((file, src, fr)) = &frame {
                css::image(screen, sprites, c, file, Some(*src), fr, &BlitOpts { alpha_scale: alpha, ..Default::default() });
            }
            let mut hit = c.hit(format!("crate-{}-{id}", cr.mode), &r, 16);
            hit.on_click = Some(if cr.upgrade { HitAction::ClickUpgradeCrate(id) } else { HitAction::ClickAchievCrate(id) });
            hit.tooltip = Some(if cr.upgrade { TooltipSource::Upgrade(id, "stats") } else { TooltipSource::Achiev(id) });
            screen.add_hit(hit);
        }
    }
}
