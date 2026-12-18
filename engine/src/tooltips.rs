//! Exact Cookie Clicker HTML tooltip generators (`crateTooltip`, `buildingTooltip`,
//! `levelTooltip`, `lumpTooltip`, `ascendTooltip`) for 1:1 TUI rich-text & sprite icon rendering.

use crate::data::{AchievPool, Pool, TierId, ACHIEVEMENTS, BUILDINGS, TIERS, UPGRADES};
use crate::format::{beautify, js_round, say_time};
use crate::gains::{how_many_cookies_reset, how_much_prestige};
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
            if let Ok(num) = tok.parse::<f64>() {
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

impl GameState {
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
        if self.has("Label printer") && u.tier != TierId::Num(0) {
            if let Some(tdef) = TIERS.iter().find(|t| t.id == u.tier) {
                tags.push((format!("Tier: {}", tdef.name), tdef.color));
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

        let icon = u.icon;
        let bg_pos = format!("background-position:{}px {}px;", -(icon[0] as i32) * 48, -(icon[1] as i32) * 48);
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
            } else if u.pool == Pool::Toggle {
                "Click to toggle.".to_string()
            } else {
                "Click to research.".to_string()
            }
        } else {
            String::new()
        };

        let desc_fmt = beautify_in_text(u.base_desc, self.prefs.format);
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
        format!(
            "<div style=\"width:280px;padding:8px;\" id=\"tooltipLevel\"><b>Level {} {}</b><div class=\"line\"></div>Granting <b>+{}% {} CpS</b>.<div class=\"line\"></div>Click to level up for <span class=\"price lump{}\">{} sugar lump{}</span>.{mg_note}</div>",
            b.level,
            def.plural,
            b.level,
            def.name,
            if can { "" } else { " disabled" },
            b.level + 1,
            if b.level + 1 == 1 { "" } else { "s" }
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
        } else {
            let t = say_time(((self.lump_overripe_age - age) / 1000.0 + 1.0) * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!("<b>This sugar lump is ripe! Click it to harvest it.</b><br>If you do nothing, it will auto-harvest in <b>{t}</b>.")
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
            "<div style=\"padding:8px;width:400px;font-size:11px;text-align:center;\" id=\"tooltipLumps\">You have <span class=\"price lump\">{lump_pl}</span>.<div class=\"line\"></div>A <b>sugar lump</b> is coalescing here, attracted by your accomplishments.<div class=\"line\"></div>{status}{type_str}<div class=\"line\"></div>Your sugar lumps mature after <b>{mt}</b>,<br>ripen after <b>{rt}</b>,<br>and fall after <b>{ot}</b>.</div>"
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
