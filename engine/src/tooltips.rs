//! Exact Cookie Clicker HTML tooltip generators (`crateTooltip`, `buildingTooltip`,
//! `levelTooltip`, `lumpTooltip`, `ascendTooltip`) for 1:1 TUI rich-text & sprite icon rendering.

use crate::data::{
    AchievPool, Pool, TierId, ACHIEVEMENTS, ALL_BGS, ALL_MILKS, BUILDINGS, EASTER_EGGS,
    GOLDEN_COOKIE_UPGRADE_IDS, GRANDMA_SYNERGIES, HALLOWEEN_DROPS, HEART_DROPS, SANTA_DROPS, TIERS,
    UNSHACKLE_TIER_IDS, UPGRADES,
};
use crate::format::{beautify, js_round, say_time};
use crate::gains::{how_many_cookies_reset, how_much_prestige};
use crate::prng::SeedRng;
use crate::state::GameState;

/// Port of `BeautifyInText(str)` (`main.js:244`): formats large integers and scientific-notation
/// numbers embedded in upgrade/achievement descriptions using `beautify(...)` while respecting
/// the player's `prefs.format` (Short Numbers) setting.
fn beautify_in_text(input: &str, raw_format: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len() + 16);
    let mut i = 0;
    let mut in_tag = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'<' {
            in_tag = true;
            out.push('<');
            i += 1;
            continue;
        }
        if b == b'>' {
            in_tag = false;
            out.push('>');
            i += 1;
            continue;
        }
        if !in_tag && b.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            // Support comma-separated thousands groups like "1,000,000" (`BeautifyInText`)
            while i + 3 < bytes.len()
                && bytes[i] == b','
                && bytes[i + 1..i + 4].iter().all(|c| c.is_ascii_digit())
                && (i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit())
            {
                i += 4;
            }
            if i < bytes.len() && bytes[i] == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let mut j = i + 1;
                if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                    j += 1;
                }
                let exp_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > exp_start {
                    i = j;
                }
            }
            let tok = &input[start..i];
            let clean_tok = if tok.contains(',') {
                tok.replace(',', "")
            } else {
                String::new()
            };
            let parse_src = if clean_tok.is_empty() { tok } else { &clean_tok };
            if let Ok(num) = parse_src.parse::<f64>() {
                if num >= 1000.0 && num.is_finite() {
                    out.push_str(&beautify(num, 0, raw_format));
                    continue;
                }
            }
            out.push_str(tok);
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn unshackle_tier_uid(tier: TierId) -> Option<usize> {
    let idx = match tier {
        TierId::Num(n) if (1..=15).contains(&n) => n as usize,
        _ => return None,
    };
    UNSHACKLE_TIER_IDS.get(idx).copied().flatten().map(|v| v as usize)
}

const REINDEER_DROPS: &[&str] = &[
    "Christmas tree biscuits",
    "Snowflake biscuits",
    "Snowman biscuits",
    "Holly biscuits",
    "Candy cane biscuits",
    "Bell biscuits",
    "Present biscuits",
];

const CHIME_NAMES: &[&str] = &["No sound", "Chime", "Fortune", "Cymbal", "Squeak"];

impl GameState {
    fn say_season_switch_uses(&self) -> String {
        match self.season_uses {
            0 => self.loc.t("You haven't switched seasons this ascension yet."),
            1 => "You've switched seasons <b>once</b> this ascension.".to_string(),
            2 => "You've switched seasons <b>twice</b> this ascension.".to_string(),
            n => format!("You've switched seasons <b>{n} times</b> this ascension."),
        }
    }

    pub fn cost_details_html(&self, cost: f64) -> String {
        if !self.has("Genius accounting") || cost <= 0.0 {
            return String::new();
        }
        let cps = self.cookies_ps * (1.0 - self.cps_sucked);
        if cps <= 0.0 {
            return String::new();
        }
        let mut s = String::new();
        if cost > self.cookies {
            let t = say_time(
                ((cost - self.cookies) / cps + 1.0) * self.fps,
                0,
                self.fps,
                &self.loc,
                self.prefs.format,
            );
            s.push_str(&self.loc.fmt("in %1", &[&t]));
            s.push_str("<br>");
        }
        let worth = say_time((cost / cps + 1.0) * self.fps, 0, self.fps, &self.loc, self.prefs.format);
        s.push_str(&self.loc.fmt("%1 worth", &[&worth]));
        s.push_str("<br>");
        if self.cookies > 0.0 {
            let pct = beautify((cost / self.cookies) * 100.0, 1, self.prefs.format);
            s.push_str(&self.loc.fmt("%1% of bank", &[&pct]));
            s.push_str("<br>");
        }
        format!("<div style=\"font-size:80%;opacity:0.7;line-height:90%;\" class=\"costDetails\">{s}</div>")
    }

    pub fn upgrade_tooltip(&self, uid: usize, context: &str) -> String {
        let u = &UPGRADES[uid];
        let st = &self.upgrades[uid];
        let mut tags: Vec<(String, &'static str)> = Vec::new();
        match u.pool {
            Pool::Prestige => tags.push(("Heavenly".to_string(), "#efa438")),
            Pool::Tech => tags.push(("Tech".to_string(), "#36a4ff")),
            Pool::Cookie => tags.push(("Cookie".to_string(), "#fff")),
            Pool::Debug => tags.push(("Debug".to_string(), "#00c462")),
            Pool::Toggle => tags.push(("Switch".to_string(), "#fff")),
            Pool::Normal => tags.push(("Upgrade".to_string(), "#fff")),
        }
        if self.has("Label printer") {
            if u.tier != TierId::Num(0) {
                if let Some(tdef) = TIERS.iter().find(|t| t.id == u.tier) {
                    tags.push((format!("Tier: {}", tdef.name), tdef.color));
                }
            }
            if u.name == "Label printer" || u.name == "This upgrade" {
                tags.push(("Tier: Self-referential".to_string(), "#ff00ea"));
            }
        }
        if self.is_vaulted(uid) {
            tags.push(("Vaulted".to_string(), "#4e7566"));
        }
        if st.bought {
            if u.pool == Pool::Tech {
                tags.push(("Researched".to_string(), "#fff"));
            } else if u.kitten {
                tags.push(("Purrchased".to_string(), "#fff"));
            } else {
                tags.push(("Purchased".to_string(), "#fff"));
            }
        }
        if matches!(uid, 470..=476) && st.unlocked {
            tags.push((self.loc.t("Unlocked forever"), "#f2ff87"));
        }
        if context == "stats" && (self.has("Neuromancy") || (self.sesame && u.pool == Pool::Debug)) {
            if !st.bought {
                tags.push((self.loc.t("Click to learn!"), "#00c462"));
            } else {
                tags.push((self.loc.t("Click to unlearn!"), "#00c462"));
            }
        }
        let mut tags_str = String::new();
        for (label, col) in &tags {
            tags_str.push_str(&format!(
                "<div class=\"tag\" style=\"background-color:{col};\">{label}</div>"
            ));
        }

        let cost = if uid == 452 {
            1.0
        } else {
            self.upgrade_price(uid)
        };
        let can_buy = if context == "store" {
            self.upgrade_can_buy(uid)
        } else {
            true
        };
        let price_html = if cost == 0.0 || (st.bought && context == "store") {
            String::new()
        } else {
            let cls = format!(
                "price{}{}{}",
                if uid == 452 { " lump" } else { "" },
                if u.pool == Pool::Prestige {
                    if st.bought || self.heavenly_chips >= cost {
                        " heavenly"
                    } else {
                        " heavenly disabled"
                    }
                } else {
                    ""
                },
                if context == "store" && !can_buy {
                    " disabled"
                } else {
                    ""
                }
            );
            let details = if u.pool != Pool::Prestige && uid != 452 {
                self.cost_details_html(cost)
            } else {
                String::new()
            };
            format!(
                "<div style=\"float:right;text-align:right;\"><span class=\"{cls}\">{}</span>{details}</div>",
                beautify(js_round(cost), 0, self.prefs.format)
            )
        };

        let mut icon = u.icon;
        if let Some(slot) = match uid {
            264 => Some(0usize),
            265 => Some(1),
            266 => Some(2),
            267 => Some(3),
            268 => Some(4),
            _ => None,
        } {
            let pid = self.permanent_upgrades[slot];
            if pid >= 0 && (pid as usize) < UPGRADES.len() {
                icon = UPGRADES[pid as usize].icon;
            }
        }
        let bg_pos = format!("background-position:{}px {}px;", -(icon[0] as i32) * 48, -(icon[1] as i32) * 48);
        let is_selector = matches!(
            u.name,
            "Milk selector" | "Background selector" | "Golden cookie sound selector" | "Jukebox"
        );
        let tip = if context == "store" {
            if u.pool != Pool::Toggle && u.pool != Pool::Tech {
                let pword = if u.kitten { "purrchase" } else { "purchase" };
                if self.has("Inspired checklist") {
                    if self.is_vaulted(uid) {
                        format!("Upgrade is vaulted and will not be auto-{pword}d.<br>Click to {pword}. Shift-click to unvault.")
                    } else {
                        format!("Click to {pword}. Shift-click to vault.")
                    }
                } else {
                    format!("Click to {pword}.")
                }
            } else if u.pool == Pool::Toggle && is_selector {
                self.loc.t("Click to open selector.")
            } else if u.pool == Pool::Toggle {
                self.loc.t("Click to toggle.")
            } else {
                self.loc.t("Click to research.")
            }
        } else {
            String::new()
        };

        let mut desc_fmt = beautify_in_text(u.base_desc, self.prefs.format);

        // Dynamic `descFunc` parity (`main.js:9852, 10088, 10405, 10523, 10680, 10699, 10780, 10903, 11189, 11205, 11232, 11275, 12422-12426`)
        match u.name {
            "Elder Pledge" => {
                let p_line = if self.pledges == 0 {
                    self.loc.t("You haven't pledged to the elders yet.")
                } else {
                    let s = beautify(self.pledges as f64, 0, self.prefs.format);
                    self.loc.fmt("You've pledged to the elders <b>%1 times</b>.", &[&s])
                };
                desc_fmt = format!("<div style=\"text-align:center;\">{p_line}<div class=\"line\"></div></div>{desc_fmt}");
            }
            "Festive biscuit" => {
                let santa_owned = self.get_how_many_santa_drops();
                let reindeer_owned = REINDEER_DROPS.iter().filter(|&&n| self.has(n)).count();
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">You've purchased <b>{}/{}</b> of Santa's gifts.<div class=\"line\"></div>You've purchased <b>{}/{}</b> reindeer cookies.<div class=\"line\"></div>{}<div class=\"line\"></div></div>{desc_fmt}",
                    santa_owned,
                    SANTA_DROPS.len(),
                    reindeer_owned,
                    REINDEER_DROPS.len(),
                    self.say_season_switch_uses()
                );
            }
            "Bunny biscuit" => {
                let eggs_owned = self.get_how_many_eggs();
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">You've purchased <b>{}/{}</b> eggs.<div class=\"line\"></div>{}<div class=\"line\"></div></div>{desc_fmt}",
                    eggs_owned,
                    EASTER_EGGS.len(),
                    self.say_season_switch_uses()
                );
            }
            "Ghostly biscuit" => {
                let hallo_owned = self.get_how_many_halloween_drops();
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">You've purchased <b>{}/{}</b> halloween cookies.<div class=\"line\"></div>{}<div class=\"line\"></div></div>{desc_fmt}",
                    hallo_owned,
                    HALLOWEEN_DROPS.len(),
                    self.say_season_switch_uses()
                );
            }
            "Lovesick biscuit" => {
                let heart_owned = self.get_how_many_heart_drops();
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">You've purchased <b>{}/{}</b> heart biscuits.<div class=\"line\"></div>{}<div class=\"line\"></div></div>{desc_fmt}",
                    heart_owned,
                    HEART_DROPS.len(),
                    self.say_season_switch_uses()
                );
            }
            "Fool's biscuit" => {
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">{}<div class=\"line\"></div></div>{desc_fmt}",
                    self.say_season_switch_uses()
                );
            }
            "Golden switch [off]" | "Golden switch [on]" => {
                if self.has("Residual luck") {
                    let bonus = GOLDEN_COOKIE_UPGRADE_IDS
                        .iter()
                        .filter(|&&gid| self.has_id(gid as usize))
                        .count();
                    let eff_pct = beautify(js_round(50.0 + bonus as f64 * 10.0), 0, self.prefs.format);
                    desc_fmt = format!(
                        "<div style=\"text-align:center;\">The effective boost is <b>+{eff_pct}%</b><br>thanks to residual luck<br>and your <b>{bonus}</b> golden cookie upgrade{}.</div><div class=\"line\"></div>{desc_fmt}",
                        if bonus == 1 { "" } else { "s" }
                    );
                }
            }
            "Shimmering veil [off]" | "Shimmering veil [on]" => {
                let boost = self.get_veil_boost();
                let resist = self.get_veil_defense();
                let boost_s = beautify(boost * 100.0, 0, self.prefs.format);
                let dur_s = say_time(24.0 * 60.0 * 60.0 * self.fps, 2, self.fps, &self.loc, self.prefs.format);
                let mut body = String::new();
                if u.name == "Shimmering veil [on]" {
                    body.push_str(&format!("<div style=\"text-align:center;\">{}</div><div class=\"line\"></div>", self.loc.t("Active.")));
                }
                body.push_str(&self.loc.fmt(
                    "Boosts your cookie production by <b>%1%</b> when active.<br>The veil is very fragile and will break if you click the big cookie or any golden cookies or reindeer.<br><br>Once broken, turning the veil back on costs %2 of unbuffed CpS.",
                    &[&boost_s, &dur_s],
                ));
                if resist > 0.0 {
                    let res_s = beautify(resist * 100.0, 0, self.prefs.format);
                    body.push_str(&format!(
                        "<br><br>{}",
                        self.loc.fmt("Has a <b>%1%</b> chance to not break.", &[&res_s])
                    ));
                }
                desc_fmt = body;
            }
            "Milk selector" => {
                let mname = ALL_MILKS
                    .get(self.milk_type)
                    .or_else(|| ALL_MILKS.first())
                    .map(|m| m.name)
                    .unwrap_or("Automatic");
                desc_fmt = format!("<div style=\"text-align:center;\">Current: <b>{mname}</b></div><div class=\"line\"></div>{desc_fmt}");
            }
            "Background selector" => {
                let bname = ALL_BGS
                    .get(self.bg_type)
                    .or_else(|| ALL_BGS.first())
                    .map(|b| b.name)
                    .unwrap_or("Automatic");
                desc_fmt = format!("<div style=\"text-align:center;\">Current: <b>{bname}</b></div><div class=\"line\"></div>{desc_fmt}");
            }
            "Golden cookie sound selector" => {
                let cname = CHIME_NAMES.get(self.chime_type).copied().unwrap_or("No sound");
                desc_fmt = format!("<div style=\"text-align:center;\">Current: <b>{cname}</b></div><div class=\"line\"></div>{desc_fmt}");
            }
            "Century egg" => {
                let now = self.current_time_ms();
                let day = (((now - self.start_date) / 1000.0 / 10.0).floor() * 10.0 / 60.0 / 60.0 / 24.0)
                    .clamp(0.0, 100.0);
                let n = (1.0 - (1.0 - day / 100.0).powi(3)) * 0.1;
                let pct = beautify(n * 100.0, 1, self.prefs.format);
                desc_fmt = format!("<div style=\"text-align:center;\">Current boost: <b>+{pct}%</b></div><div class=\"line\"></div>{desc_fmt}");
            }
            "Sugar crystal cookies" => {
                let n = 5 + self.buildings.iter().filter(|b| b.level >= 10).count();
                let ns = beautify(n as f64, 0, self.prefs.format);
                desc_fmt = format!("<div style=\"text-align:center;\">Current: <b>+{ns}%</b><div class=\"line\"></div></div>{desc_fmt}");
            }
            "Permanent upgrade slot I"
            | "Permanent upgrade slot II"
            | "Permanent upgrade slot III"
            | "Permanent upgrade slot IV"
            | "Permanent upgrade slot V" => {
                let slot = uid.saturating_sub(264).min(4);
                let pid = self.permanent_upgrades[slot];
                if pid >= 0 && (pid as usize) < UPGRADES.len() {
                    let pname = UPGRADES[pid as usize].name;
                    desc_fmt = format!("<div style=\"text-align:center;\">Current: <b>{pname}</b><div class=\"line\"></div></div>{desc_fmt}");
                }
                if context != "stats" {
                    desc_fmt.push_str("<br><b>Click to activate.</b>");
                }
            }
            "Endless book of prose" => {
                let text = format!(
                    "\"There once was a baker named {}. One day, there was a knock at the door; {} opened it and was suddenly face-to-face with a strange and menacing old grandma. The grandma opened her mouth and, in a strange little voice, started reciting this strange little tale : ",
                    self.bakery_name, self.bakery_name
                );
                let chars: Vec<char> = text.chars().collect();
                if !chars.is_empty() {
                    let idx = ((self.t as f64) * 0.1).floor() as usize % chars.len();
                    let mut excerpt = String::with_capacity(35);
                    for k in 0..35 {
                        excerpt.push(chars[(idx + k) % chars.len()]);
                    }
                    desc_fmt.push_str(&format!("<q>{excerpt}</q>"));
                }
            }
            "Mice clicking mice" => {
                let mut rng = SeedRng::from_seed(&format!("{}-blasphemouse", self.seed));
                if rng.next_f64() < 0.3 {
                    desc_fmt.push_str("<q>Absolutely blasphemouse!</q>");
                } else {
                    desc_fmt.push_str("<q>Absolutely blasphemous!</q>");
                }
            }
            _ => {
                // Unshackled tiered upgrade notice (`main.js:9852-9854`)
                if self.ascension_mode != 1 && !matches!(u.tier, TierId::Fortune | TierId::Synergy1 | TierId::Synergy2 | TierId::Num(0)) {
                    if let (Some(bid), Some(t_unsh)) = (u.building_tie, unshackle_tier_uid(u.tier)) {
                        let b_unsh = BUILDINGS[bid as usize].unshackle_upgrade.map(|v| v as usize);
                        if b_unsh.is_some_and(|bu| self.has_id(bu)) && self.has_id(t_unsh) {
                            let extra = if bid == 1 { 50 } else { (20 - bid as i32) * 10 };
                            desc_fmt = format!(
                                "<div style=\"font-size:80%;text-align:center;\">Unshackled! <b>+{extra}%</b> extra production.</div><div class=\"line\"></div>{desc_fmt}"
                            );
                        }
                    }
                }
            }
        }

        // `displayFuncWhenOwned` (`main.js:3917, 10084, 12495`)
        if st.bought && context == "store" {
            if u.name == "Elder Pledge" {
                let rem = say_time(self.pledge_t, -1, self.fps, &self.loc, self.prefs.format);
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">Time remaining until pledge runs out:<br><b>{rem}</b></div><div class=\"line\"></div>{desc_fmt}"
                );
            } else if matches!(
                u.name,
                "Festive biscuit" | "Ghostly biscuit" | "Lovesick biscuit" | "Fool's biscuit" | "Bunny biscuit"
            ) {
                let rem = if self.has("Eternal seasons") {
                    self.loc.t("forever")
                } else {
                    say_time(self.season_t, -1, self.fps, &self.loc, self.prefs.format)
                };
                desc_fmt = format!(
                    "<div style=\"text-align:center;\">Time remaining:<br><b>{rem}</b><div style=\"font-size:80%;\">(Click again to cancel season)</div></div><div class=\"line\"></div>{desc_fmt}"
                );
            }
        }

        if let Some(req_id) = u.unlock_req_upgrade {
            if let Some(req) = UPGRADES.get(req_id as usize) {
                desc_fmt = format!(
                    "<div style=\"font-size:80%;text-align:center;\">From <b>{}</b></div><div class=\"line\"></div>{desc_fmt}",
                    req.name
                );
            }
        }
        format!(
            "<div style=\"z-index:10;padding:8px 4px;min-width:350px;position:relative;\" id=\"tooltipCrate\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg_pos}\"></div>{price_html}<div class=\"name\">{}</div>{tags_str}<div class=\"line\"></div><div class=\"description\">{desc_fmt}</div></div>{}",
            u.name,
            if tip.is_empty() {
                String::new()
            } else {
                format!("<div class=\"line\"></div><div class=\"crateTip\">{tip}</div>")
            }
        )
    }

    pub fn achiev_tooltip(&self, aid: usize) -> String {
        let a = &ACHIEVEMENTS[aid];
        let won = self.achievements[aid].won;
        let pool_tag = if a.pool == AchievPool::Shadow {
            "<div class=\"tag\" style=\"background-color:#9700cf;\">Shadow Achievement</div>"
        } else {
            "<div class=\"tag\" style=\"background-color:#fff;\">Achievement</div>"
        };
        let state_tag = if won {
            "<div class=\"tag\" style=\"background-color:#fff;\">Unlocked</div>"
        } else {
            "<div class=\"tag\" style=\"background-color:#fff;\">Locked</div>"
        };
        let icon = if won { a.icon } else { [0, 7] };
        let bg_pos = format!("background-position:{}px {}px;", -(icon[0] as i32) * 48, -(icon[1] as i32) * 48);
        let name = if won { a.name } else { "???" };
        let desc = if won {
            beautify_in_text(a.base_desc, self.prefs.format)
        } else {
            "???".to_string()
        };
        format!(
            "<div style=\"z-index:10;padding:8px 4px;min-width:350px;position:relative;\" id=\"tooltipCrate\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg_pos}\"></div><div class=\"name\">{name}</div>{pool_tag}{state_tag}<div class=\"line\"></div><div class=\"description\">{desc}</div></div>"
        )
    }

    pub fn building_tooltip(&self, bid: usize) -> String {
        let def = &BUILDINGS[bid];
        let b = &self.buildings[bid];
        let locked = !b.unlocked;
        let (name, desc, icon) = if locked {
            ("???", "???", [0u16, 7u16])
        } else if self.season == "fools" && !def.fool_name.is_empty() {
            (def.fool_name, def.fool_desc, [crate::buffs::BUILDING_ICON_COLS[bid], 0])
        } else {
            (def.name, def.desc, [crate::buffs::BUILDING_ICON_COLS[bid], 0])
        };
        let price = b.bulk_price;
        let can_buy = (self.buy_mode == 1 && self.cookies >= price)
            || (self.buy_mode == -1 && b.amount > 0);
        let bg_pos = format!("background-position:{}px {}px;", -(icon[0] as i32) * 48, -(icon[1] as i32) * 48);
        let mut stats = String::new();
        if b.total_cookies > 0.0 || b.amount > 0 {
            stats.push_str("<div class=\"line\"></div>");
            if b.amount > 0 {
                let each = (b.stored_total_cps / b.amount as f64) * self.global_cps_mult;
                let s = beautify(each, 1, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", each, &s);
                stats.push_str(&format!(
                    "<div class=\"descriptionBlock\">each {} produces <b>{pl}</b> per second</div>",
                    def.single
                ));
            }
            let tot_cps = b.stored_total_cps * self.global_cps_mult;
            let s = beautify(tot_cps, 1, self.prefs.format);
            let pl = self.loc.plural("%1 cookie", tot_cps, &s);
            let pct = if self.cookies_ps > 0.0 {
                (tot_cps / self.cookies_ps) * 100.0
            } else {
                0.0
            };
            stats.push_str(&format!(
                "<div class=\"descriptionBlock\">{} {} producing <b>{pl}</b> per second (<b>{}%</b> of total CpS)</div>",
                beautify(b.amount as f64, 0, self.prefs.format),
                if b.amount == 1 { def.single } else { def.plural },
                beautify(pct, 1, self.prefs.format)
            ));
            // Building synergy boosts (`main.js:8015-8069`)
            if b.amount > 0 {
                let mut synergies_with: Vec<(&'static str, f64)> = Vec::new();
                let mut synergy_boost = 0.0;
                let mut add_syn = |plural: &'static str, frac: f64| {
                    if let Some(entry) = synergies_with.iter_mut().find(|(p, _)| *p == plural) {
                        entry.1 += frac;
                    } else {
                        synergies_with.push((plural, frac));
                    }
                };
                if bid == 1 {
                    for &gname in GRANDMA_SYNERGIES {
                        if self.has(gname) {
                            if let Some(uid) = crate::state::upgrade_id_by_name(gname) {
                                if let Some(other_id) = UPGRADES[uid].building_tie {
                                    let oid = other_id as usize;
                                    if oid > 1 && oid < self.buildings.len() {
                                        let mult = b.amount as f64 * 0.01 * (1.0 / (oid as f64 - 1.0));
                                        let ocps = self.buildings[oid].stored_total_cps * self.global_cps_mult;
                                        let boost = ocps - ocps / (1.0 + mult);
                                        synergy_boost += boost;
                                        add_syn(BUILDINGS[oid].plural, mult);
                                    }
                                }
                            }
                        }
                    }
                } else if bid == 10 && self.has("Elder Pact") {
                    let ocps = self.buildings[1].stored_total_cps * self.global_cps_mult;
                    let boost = (b.amount as f64 * 0.05 * self.buildings[1].amount as f64) * self.global_cps_mult;
                    synergy_boost += boost;
                    if ocps > 0.0 {
                        add_syn(BUILDINGS[1].plural, boost / ocps);
                    }
                }
                for &(uid_u16, t1_u8, t2_u8) in def.synergies {
                    if self.has_id(uid_u16 as usize) {
                        let (weight, other_id) = if t1_u8 as usize == bid {
                            (0.001, t2_u8 as usize)
                        } else {
                            (0.05, t1_u8 as usize)
                        };
                        if other_id < self.buildings.len() {
                            let ocps = self.buildings[other_id].stored_total_cps * self.global_cps_mult;
                            let frac = b.amount as f64 * weight;
                            let boost = ocps - ocps / (1.0 + frac);
                            synergy_boost += boost;
                            add_syn(BUILDINGS[other_id].plural, frac);
                        }
                    }
                }
                if synergy_boost > 0.0 {
                    let syn_list: String = synergies_with
                        .iter()
                        .map(|&(pl_name, frac)| {
                            format!(
                                "<b>{pl_name} +{}%</b>",
                                beautify(frac * 100.0, 1, self.prefs.format)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let sb_str = beautify(synergy_boost, 1, self.prefs.format);
                    let sb_pl = self.loc.plural("%1 cookie", synergy_boost, &sb_str);
                    let sb_pct = if self.cookies_ps > 0.0 {
                        beautify((synergy_boost / self.cookies_ps) * 100.0, 1, self.prefs.format)
                    } else {
                        "0".to_string()
                    };
                    stats.push_str(&format!(
                        "<div class=\"descriptionBlock\">...also boosting some other buildings: {syn_list} - all combined, these boosts account for <b>{sb_pl}</b> per second (<b>{sb_pct}%</b> of total CpS)</div>"
                    ));
                }
            }
            stats.push_str(&format!(
                "<div class=\"descriptionBlock\"><b>{}</b> {} {} so far</div>",
                beautify(b.total_cookies, 0, self.prefs.format),
                if b.total_cookies.floor() == 1.0 { "cookie" } else { "cookies" },
                def.action_name
            ));
        }
        format!(
            "<div style=\"z-index:10;min-width:350px;padding:8px;position:relative;\" id=\"tooltipBuilding\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg_pos}\"></div><div style=\"float:right;text-align:right;\"><span class=\"price{}\">{}</span>{}</div><div class=\"name\">{name}</div><small><div class=\"tag\">owned: {}</div>{}</small><div class=\"line\"></div><div class=\"description\"><q>{desc}</q></div>{stats}</div>",
            if can_buy { "" } else { " disabled" },
            beautify(js_round(price), 0, self.prefs.format),
            self.cost_details_html(price),
            b.amount,
            if b.free > 0 {
                format!("<div class=\"tag\">free: {}!</div>", b.free)
            } else {
                String::new()
            }
        )
    }

    pub fn level_tooltip(&self, bid: usize) -> String {
        let def = &BUILDINGS[bid];
        let b = &self.buildings[bid];
        let cost = (b.level + 1) as f64;
        let can = self.lumps >= cost;
        let mg_note = if b.level == 0 && !def.minigame_name.is_empty() {
            "<div class=\"line\"></div><b>Levelling up this building unlocks a minigame.</b>"
        } else {
            ""
        };
        let lvl_str = beautify(b.level as f64, 0, self.prefs.format);
        let next_cost_str = beautify((b.level + 1) as f64, 0, self.prefs.format);
        let lump_pl = self.loc.plural("%1 sugar lump", (b.level + 1) as f64, &next_cost_str);
        format!(
            "<div style=\"width:280px;padding:8px;\" id=\"tooltipLevel\"><b>Level {lvl_str} {}</b><div class=\"line\"></div>Granting <b>+{lvl_str}% {} CpS</b>.<div class=\"line\"></div>Click to level up for <span class=\"price lump{}\">{lump_pl}</span>.{mg_note}</div>",
            def.plural,
            def.name,
            if can { "" } else { " disabled" },
        )
    }

    pub fn lump_tooltip(&self) -> String {
        let now = self.current_time_ms();
        let age = now - self.lump_t;
        let lump_s = beautify(self.lumps.max(0.0), 0, self.prefs.format);
        let lump_pl = self.loc.plural("%1 sugar lump", self.lumps.max(0.0), &lump_s);
        let status = if age < 0.0 {
            let t = say_time(((self.lump_mature_age - age) / 1000.0 + 1.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!("This sugar lump has been exposed to time travel shenanigans and will take an excruciating <b>{t}</b> to reach maturity.")
        } else if age < self.lump_mature_age {
            let t = say_time(((self.lump_mature_age - age) / 1000.0 + 1.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!("This sugar lump is still growing and will take <b>{t}</b> to reach maturity.")
        } else if age < self.lump_ripe_age {
            let t = say_time(((self.lump_ripe_age - age) / 1000.0 + 1.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!("This sugar lump is mature and will be ripe in <b>{t}</b>.<br>You may <b>click it to harvest it now</b>, but there is a <b>50% chance you won't get anything</b>.")
        } else if age < self.lump_overripe_age {
            let t = say_time(((self.lump_overripe_age - age) / 1000.0 + 1.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!("<b>This sugar lump is ripe! Click it to harvest it.</b><br>If you do nothing, it will auto-harvest in <b>{t}</b>.")
        } else {
            "<b>This sugar lump is ripe! Click it to harvest it.</b>".to_string()
        };
        let phase = (age / self.lump_overripe_age) * 7.0;
        let type_str = if phase >= 3.0 {
            match self.lump_current_type {
                1 => "<div class=\"line\"></div>This sugar lump grew to be <b>bifurcated</b>; harvesting it has a 50% chance of yielding two lumps.",
                2 => "<div class=\"line\"></div>This sugar lump grew to be <b>golden</b>; harvesting it will yield 2 to 7 lumps, your current cookies will be doubled (capped to a gain of 24 hours of your CpS), and you will find 10% more golden cookies for the next 24 hours.",
                3 => "<div class=\"line\"></div>This sugar lump was affected by the elders and grew to be <b>meaty</b>; harvesting it will yield between 0 and 2 lumps.",
                4 => "<div class=\"line\"></div>This sugar lump is <b>caramelized</b>, its stickiness binding it to unexpected things; harvesting it will yield between 1 and 3 lumps and will refill your sugar lump cooldowns.",
                _ => "",
            }
        } else {
            ""
        };
        let mt = say_time((self.lump_mature_age / 1000.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        let rt = say_time((self.lump_ripe_age / 1000.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        let ot = say_time((self.lump_overripe_age / 1000.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        format!(
            "<div style=\"padding:8px;width:400px;font-size:11px;text-align:center;\" id=\"tooltipLumps\">You have <span class=\"price lump\">{lump_pl}</span>.<div class=\"line\"></div>A <b>sugar lump</b> is coalescing here, attracted by your accomplishments.<div class=\"line\"></div>{status}{type_str}<div class=\"line\"></div>Your sugar lumps mature after <b>{mt}</b>,<br>ripen after <b>{rt}</b>,<br>and fall after <b>{ot}</b>.<div class=\"line\"></div>&bull; Sugar lumps can be harvested when mature, though if left alone beyond that point they will start ripening (increasing the chance of harvesting them) and will eventually fall and be auto-harvested after some time.<br>&bull; Sugar lumps are delicious and may be used as currency for all sorts of things.<br>&bull; Once a sugar lump is harvested, another one will start growing in its place.<br>&bull; Note that sugar lumps keep growing when the game is closed.</div>"
        )
    }

    pub fn ascend_tooltip(&self) -> String {
        let now = self.current_time_ms();
        let secs = ((now - self.start_date) / 1000.0).max(0.0);
        let dur = say_time(secs * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        let chips_owned = how_much_prestige(self.cookies_reset);
        let ascend_now = how_much_prestige(self.cookies_reset + self.cookies_earned).floor();
        let gain = ascend_now - chips_owned.floor();
        let to_next = how_many_cookies_reset(ascend_now + 1.0) - (self.cookies_earned + self.cookies_reset);
        let mut s = format!(
            "You've been on this run for <b>{}</b>.<br><div class=\"line\"></div>",
            if dur.is_empty() { "not very long" } else { &dur }
        );
        if self.prestige > 0.0 {
            let p = beautify(self.prestige, 0, self.prefs.format);
            s.push_str(&format!(
                "Your prestige level is currently <b>{p}</b>.<br>(CpS +{p}%)<div class=\"line\"></div>"
            ));
        }
        if gain < 1.0 {
            s.push_str("Ascending now would grant you no prestige.");
        } else if gain < 2.0 {
            s.push_str("Ascending now would grant you<br><b>1 prestige level</b> (+1% CpS)<br>and <b>1 heavenly chip</b> to spend.");
        } else {
            let g = beautify(gain, 0, self.prefs.format);
            s.push_str(&format!(
                "Ascending now would grant you<br><b>{g} prestige levels</b> (+{g}% CpS)<br>and <b>{g} heavenly chips</b> to spend."
            ));
        }
        if to_next >= 0.0 {
            s.push_str(&format!(
                "<div class=\"line\"></div>You need <b>{} more cookies</b> for the next level.",
                beautify(to_next, 0, self.prefs.format)
            ));
        }
        s
    }

    pub fn muted_building_tooltip(&self, bid: usize) -> String {
        let def = &BUILDINGS[bid];
        let b = &self.buildings[bid];
        let name = if self.season == "fools" {
            def.fool_name
        } else {
            def.name
        };
        let cps = b.stored_total_cps * self.global_cps_mult;
        let pct = if self.cookies_ps > 0.0 {
            (cps / self.cookies_ps) * 100.0
        } else {
            0.0
        };
        format!(
            "<div style=\"padding:8px;min-width:260px;\"><div class=\"name\">{name} (muted)</div><div class=\"line\"></div><div>Owned: <b>{}</b> · Level <b>{}</b></div><div>Producing <b>{}</b> CpS (<b>{}%</b>)</div><div class=\"line\"></div><small>Click to unmute this building row.</small></div>",
            b.amount,
            b.level,
            beautify(cps, 1, self.prefs.format),
            beautify(pct, 1, self.prefs.format)
        )
    }
}
