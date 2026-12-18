//! Wire-compatible Cookie Clicker v2.053 Save & Load (`main.js:2657-3454`)
//! plus atomic save file writer with strict read-only guard on Steam's `save.cki`.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::data::{
    Pool, ACHIEVEMENTS, ACHIEV_COUNT, ALL_MILKS, BUFF_TYPE_NAMES, BUILDINGS, DRAGON_LEVELS,
    SEASONS, UPGRADES, UPGRADE_COUNT,
};
use crate::format::{b64_to_utf8, beautify, js_escape, js_unescape, make_seed, random_bakery_name, say_time, utf8_to_b64};
use crate::gains::how_much_prestige;
use crate::state::{counts_as_achiev_owned, counts_as_upgrade_owned, GameState, ENGINE_VERSION};

fn fmt_js_float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_positive() {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if v == 0.0 {
        return "0".to_string();
    }
    // Match JS Number.prototype.toString() closely for integer/scientific ranges
    let abs = v.abs();
    if abs >= 1e21 || abs < 1e-6 {
        let s = format!("{v:e}");
        // Rust uses `e21` while JS uses `e+21`
        if let Some(pos) = s.find('e') {
            let (mant, exp) = s.split_at(pos);
            let exp_digits = &exp[1..];
            if exp_digits.starts_with('-') {
                return format!("{mant}e{exp_digits}");
            } else {
                return format!("{mant}e+{exp_digits}");
            }
        }
        s
    } else if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

fn parse_f64_or(s: Option<&str>, def: f64) -> f64 {
    s.and_then(|x| {
        let t = x.trim();
        if t.is_empty() {
            None
        } else {
            t.parse::<f64>().ok()
        }
    })
    .filter(|v| !v.is_nan())
    .unwrap_or(def)
}

fn parse_i64_or(s: Option<&str>, def: i64) -> i64 {
    s.and_then(|x| {
        let t = x.trim();
        if t.is_empty() {
            None
        } else {
            // JS parseInt parses integer prefix or float string
            t.parse::<i64>()
                .ok()
                .or_else(|| t.parse::<f64>().ok().map(|f| f as i64))
        }
    })
    .unwrap_or(def)
}

fn safe_save_string(s: &str) -> String {
    s.replace('|', "[P]")
        .replace(';', "[S]")
        .replace(',', "[C]")
}

fn safe_load_string(s: &str) -> String {
    s.replace("[P]", "|")
        .replace("[S]", ";")
        .replace("[C]", ",")
}

/// Legacy `unpack2` for saves older than v2.0046 (`main.js:685`).
fn unpack2(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let mut bits = format!("{:b}", ch as u32);
        while bits.len() < 16 {
            bits.insert(0, '0');
        }
        out.push_str(&bits);
    }
    out
}

/// Legacy `UncompressLargeBin` for saves from v1.035..v1.05 (`main.js:609-652`).
fn uncompress_large_bin(s: &str) -> String {
    let mut out = String::new();
    for chunk in s.split(';') {
        if let Ok(num) = chunk.trim().parse::<u64>() {
            let bin = format!("{num:b}");
            let rev: Vec<char> = bin.chars().rev().collect();
            if rev.len() >= 2 {
                for &ch in &rev[1..rev.len() - 1] {
                    out.push(ch);
                }
            }
        }
    }
    out
}

/// Legacy `unpack` for saves from v1.05..v1.0502 (`main.js:664-672`).
fn unpack_legacy(s: &str) -> String {
    let mut out = String::new();
    for u in s.encode_utf16() {
        let hi = (u >> 8) & 0xff;
        let lo = u & 0xff;
        out.push(if hi != 0 { '1' } else { '0' });
        out.push(if lo != 0 { '1' } else { '0' });
    }
    out
}

// Older versions omit fields and may use packed bitfields. For v2.053, check the
// complete layout before any of the legacy defaults can replace live progress.
fn validate_current_save(
    sections: &[&str],
    run: &[&str],
    misc: &[&str],
    buildings: &[&str],
) -> Result<(), String> {
    // Even with no buffs or mods, the writer includes both section delimiters.
    if sections.len() < 10 {
        return Err("Incomplete save: missing sections".to_string());
    }
    let is_number = |field: &str| field.trim().parse::<f64>().is_ok_and(f64::is_finite);
    if run.len() < 6 || run[..3].iter().any(|field| !is_number(field)) {
        return Err("Invalid or incomplete run details".to_string());
    }
    // The season and vault are text and can legitimately be empty.
    if misc.len() < 55 || misc[..55].iter().enumerate().any(|(i, field)| {
        !matches!(i, 22 | 47) && !is_number(field)
    }) {
        return Err("Invalid or incomplete game data".to_string());
    }
    if buildings.len() < BUILDINGS.len() {
        return Err("Incomplete save: missing buildings".to_string());
    }
    for entry in &buildings[..BUILDINGS.len()] {
        let mut fields = entry.split(',');
        for i in 0..7 {
            let field = fields.next().unwrap_or("");
            if i != 4 && !is_number(field) {
                return Err("Invalid or incomplete building data".to_string());
            }
        }
    }
    // Allow additional entries, but require every bit the engine will read.
    for (name, bits, required) in [
        ("preferences", sections[3], 27),
        ("upgrades", sections[6], UPGRADE_COUNT * 2),
        ("achievements", sections[7], ACHIEV_COUNT),
    ] {
        if bits.len() < required || !bits.bytes().all(|b| matches!(b, b'0' | b'1')) {
            return Err(format!("Invalid or incomplete {name} bitfield"));
        }
    }
    // Buff arguments vary by type; only ID and both timers are mandatory.
    for buff in sections[8].split(';').filter(|s| !s.is_empty()) {
        if buff.split(',').take(3).filter(|s| is_number(s)).count() < 3 {
            return Err("Invalid or incomplete buff data".to_string());
        }
    }
    Ok(())
}

impl GameState {
    pub fn save_wrinklers_summary(&self) -> (f64, u32, u32, f64) {
        let mut amount = 0.0;
        let mut number = 0u32;
        let mut shinies = 0u32;
        let mut amount_shinies = 0.0;
        for w in &self.wrinklers {
            if w.sucked > 0.0 {
                if w.kind == 1 {
                    amount_shinies += w.sucked;
                } else {
                    amount += w.sucked;
                }
            }
            if w.phase > 0 {
                if w.kind == 1 {
                    shinies += 1;
                } else {
                    number += 1;
                }
            }
        }
        (amount, number, shinies, amount_shinies)
    }

    pub fn load_wrinklers_summary(&mut self, amount: f64, number: u32, shinies: u32, amount_shinies: f64) {
        self.collect_wrinklers();
        let total = (number + shinies) as usize;
        let mut spawned_normal = 0u32;
        let mut spawned_shiny = 0u32;
        for i in 0..self.wrinklers.len().min(total) {
            let w = &mut self.wrinklers[i];
            w.phase = 2;
            w.close = 1.0;
            w.hp = self.wrinkler_hp;
            if spawned_shiny < shinies {
                w.kind = 1;
                w.sucked = if shinies > 0 {
                    amount_shinies / shinies as f64
                } else {
                    0.0
                };
                spawned_shiny += 1;
            } else if spawned_normal < number {
                w.kind = 0;
                w.sucked = if number > 0 {
                    amount / number as f64
                } else {
                    0.0
                };
                spawned_normal += 1;
            }
        }
    }

    /// Write Cookie Clicker v2.053 save string.
    /// `mode == 1`: encoded Base64 + `!END!` + `escape(...)` (standard `.txt`/`.cki` export format)
    /// `mode == 2`: raw uncompressed pipe-delimited string
    pub fn write_save(&mut self, mode: u8) -> String {
        self.to_save = false;
        self.last_date = self.current_time_ms().floor();
        let mut s = String::with_capacity(4096);

        // Section 0: version
        s.push_str(&format!("{}||", self.version));

        // Section 2: run details
        s.push_str(&format!(
            "{};{};{};{};{};{}|",
            self.start_date as i64,
            self.full_date as i64,
            self.last_date as i64,
            self.bakery_name,
            self.seed,
            self.you_customizer.save()
        ));

        // Section 3: prefs bitfield (27 bits)
        let p = &self.prefs;
        let bits = [
            p.particles,
            p.numbers,
            p.autosave,
            p.autoupdate,
            p.milk,
            p.fancy,
            p.warn,
            p.cursors,
            p.focus,
            p.format,
            p.notifs,
            p.wobbly,
            p.monospace,
            p.filters,
            p.cookiesound,
            p.crates,
            p.show_backup_warning,
            p.extra_buttons,
            p.ask_lumps,
            p.custom_grandmas,
            p.timeout,
            p.cloud_save,
            p.bg_music,
            p.not_scary,
            p.fullscreen,
            p.screenreader,
            p.discord_presence,
        ];
        for b in bits {
            s.push(if b { '1' } else { '0' });
        }
        s.push('|');

        // Section 4: misc game data (55 fields)
        let (w_amt, w_num, w_shinies, w_amt_shinies) = self.save_wrinklers_summary();
        let vault_str = self
            .vault
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",");

        let misc = [
            fmt_js_float(self.cookies),
            fmt_js_float(self.cookies_earned),
            self.cookie_clicks.to_string(),
            self.golden_clicks.to_string(),
            fmt_js_float(self.handmade_cookies),
            self.missed_golden_clicks.to_string(),
            self.bg_type.to_string(),
            self.milk_type.to_string(),
            fmt_js_float(self.cookies_reset),
            self.elder_wrath.to_string(),
            self.pledges.to_string(),
            (self.pledge_t.floor() as i64).to_string(),
            self.next_research.to_string(),
            (self.research_t.floor() as i64).to_string(),
            self.resets.to_string(),
            self.golden_clicks_local.to_string(),
            fmt_js_float(self.cookies_sucked),
            self.wrinklers_popped.to_string(),
            self.santa_level.to_string(),
            self.reindeer_clicked.to_string(),
            (self.season_t.floor() as i64).to_string(),
            self.season_uses.to_string(),
            self.season.clone(),
            fmt_js_float(w_amt.floor()),
            w_num.to_string(),
            fmt_js_float(self.prestige),
            fmt_js_float(self.heavenly_chips),
            fmt_js_float(self.heavenly_chips_spent),
            fmt_js_float(self.heavenly_cookies),
            self.ascension_mode.to_string(),
            self.permanent_upgrades[0].to_string(),
            self.permanent_upgrades[1].to_string(),
            self.permanent_upgrades[2].to_string(),
            self.permanent_upgrades[3].to_string(),
            self.permanent_upgrades[4].to_string(),
            self.dragon_level.to_string(),
            self.dragon_aura.to_string(),
            self.dragon_aura2.to_string(),
            self.chime_type.to_string(),
            (self.volume.floor() as i64).to_string(),
            w_shinies.to_string(),
            fmt_js_float(w_amt_shinies.floor()),
            fmt_js_float(self.lumps.floor()),
            fmt_js_float(self.lumps_total.floor()),
            fmt_js_float(self.lump_t.floor()),
            fmt_js_float(self.lump_refill.floor()),
            self.lump_current_type.to_string(),
            vault_str,
            (self.heralds as i64).to_string(),
            (if self.fortune_gc { 1 } else { 0 }).to_string(),
            (if self.fortune_cps { 1 } else { 0 }).to_string(),
            fmt_js_float(self.cookies_ps_raw_highest),
            (self.volume_music.floor() as i64).to_string(),
            self.cookies_sent.to_string(),
            self.cookies_received.to_string(),
        ];
        for f in &misc {
            s.push_str(f);
            s.push(';');
        }
        s.push('|');

        // Section 5: 20 buildings
        for i in 0..self.buildings.len() {
            let b = &self.buildings[i];
            // Born Again disables play, not persistence. As on load, building
            // level determines whether the runtime owns the minigame state.
            let mg = match (i, b.level) {
                (_, 0) => None,
                (2, _) => Some(self.garden_save()),
                (5, _) => Some(self.market_save()),
                (6, _) => Some(self.pantheon_save()),
                (7, _) => Some(self.grimoire_save()),
                _ => None,
            };
            s.push_str(&format!(
                "{},{},{},{},{},{},{};",
                b.amount,
                b.bought,
                fmt_js_float(b.total_cookies.floor()),
                b.level,
                mg.as_deref().unwrap_or(&b.minigame_save),
                if b.muted { 1 } else { 0 },
                b.highest
            ));
        }
        s.push('|');

        // Section 6: upgrades bitfield (875 * 2 bits)
        for u in &self.upgrades {
            s.push(if u.unlocked { '1' } else { '0' });
            s.push(if u.bought { '1' } else { '0' });
        }
        s.push('|');

        // Section 7: achievements bitfield (643 bits)
        for a in &self.achievements {
            s.push(if a.won { '1' } else { '0' });
        }
        s.push('|');

        // Section 8: buffs
        for b in self.buffs.values() {
            s.push_str(&format!(
                "{},{},{},{},{},{};",
                b.type_id,
                fmt_js_float(b.max_time),
                fmt_js_float(b.time),
                fmt_js_float(b.arg1),
                fmt_js_float(b.arg2),
                fmt_js_float(b.arg3)
            ));
        }
        s.push('|');

        // Section 9: modSaveData
        for (mod_id, data) in &self.mod_save_data {
            s.push_str(&format!("{}:{};", mod_id, safe_save_string(data)));
        }

        if mode == 2 || mode == 3 {
            s
        } else {
            let b64 = format!("{}!END!", utf8_to_b64(&s));
            js_escape(&b64)
        }
    }

    /// Exact port of `Game.LoadSave(data, ignoreVersionIssues)` (`main.js:2899-3454`).
    pub fn load_save(&mut self, data: &str, ignore_version_issues: bool) -> Result<(), String> {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return Err("Empty save string".to_string());
        }
        let unescaped = js_unescape(trimmed);
        let b64_part = unescaped.split("!END!").next().unwrap_or("");
        let decoded = b64_to_utf8(b64_part).ok_or_else(|| "Invalid Base64 or UTF-8 save data".to_string())?;
        if decoded.is_empty() {
            return Err("Empty decoded save".to_string());
        }
        let sections: Vec<&str> = decoded.split('|').collect();
        if sections.len() < 5 {
            return Err("Malformed save string (fewer than 5 sections)".to_string());
        }
        let version: f64 = sections[0]
            .trim()
            .parse()
            .map_err(|_| "Invalid version header".to_string())?;
        if !version.is_finite() {
            return Err("Invalid version header".to_string());
        }
        if version < 1.0 {
            let t = self.loc.t("Error importing save");
            let d = self
                .loc
                .t("Sorry, you can't import saves from the classic version.");
            self.notify(&t, &d, [0, 0], 6.0);
            return Err("Classic saves are not supported".to_string());
        }
        if version > ENGINE_VERSION && !ignore_version_issues {
            let t = self.loc.t("Error importing save");
            let d = self.loc.fmt(
                "You are attempting to load a save from a future version (v. %1; you are using v. %2).",
                &[&format!("{version}"), &format!("{ENGINE_VERSION}")],
            );
            self.notify(&t, &d, [0, 0], 6.0);
            return Err(format!("Future save version {version} > {ENGINE_VERSION}"));
        }

        let spl2: Vec<&str> = sections[2].split(';').collect();
        let s4: Vec<&str> = sections[4].split_terminator(';').collect();
        let s5: Vec<&str> = sections.get(5).copied().unwrap_or("").split_terminator(';').collect();
        if version >= 2.053 {
            validate_current_save(&sections, &spl2, &s4, &s5)?;
        }

        let now = self.current_time_ms();
        self.t = 0;
        // Old golden cookies must not boost offline CpS via Dragon's Fortune.
        self.shimmers.clear();

        // Section 2: run details
        self.start_date = parse_f64_or(spl2.first().copied(), now);
        self.full_date = parse_f64_or(spl2.get(1).copied(), now);
        self.last_date = parse_f64_or(spl2.get(2).copied(), now);
        let bakery_name = spl2
            .get(3)
            .copied()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| random_bakery_name(&mut self.rng));
        self.seed = spl2
            .get(4)
            .copied()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| make_seed(&mut self.rng));
        self.you_customizer = Default::default();
        self.you_customizer.load(spl2.get(5).copied().unwrap_or(""));

        // Section 3: prefs
        let pref_str = if version < 1.0503 {
            sections[3].to_string()
        } else if version < 2.0046 {
            unpack2(sections[3])
        } else {
            sections[3].to_string()
        };
        let pbytes: Vec<char> = pref_str.chars().collect();
        let bit = |idx: usize, def: bool| -> bool {
            pbytes
                .get(idx)
                .map(|&c| c == '1')
                .unwrap_or(def)
        };
        self.prefs.particles = bit(0, true);
        self.prefs.numbers = bit(1, true);
        self.prefs.autosave = bit(2, true);
        self.prefs.autoupdate = bit(3, true);
        self.prefs.milk = bit(4, true);
        self.prefs.fancy = bit(5, true);
        self.prefs.warn = bit(6, false);
        self.prefs.cursors = bit(7, false);
        self.prefs.focus = bit(8, false);
        self.prefs.format = bit(9, false);
        self.prefs.notifs = bit(10, false);
        self.prefs.wobbly = bit(11, false);
        self.prefs.monospace = bit(12, false);
        self.prefs.filters = bit(13, true);
        self.prefs.cookiesound = bit(14, true);
        self.prefs.crates = bit(15, false);
        self.prefs.show_backup_warning = bit(16, true);
        self.prefs.extra_buttons = bit(17, true);
        self.prefs.ask_lumps = bit(18, false);
        self.prefs.custom_grandmas = bit(19, true);
        self.prefs.timeout = bit(20, false);
        self.prefs.cloud_save = bit(21, true);
        self.prefs.bg_music = bit(22, true);
        self.prefs.not_scary = bit(23, false);
        self.prefs.fullscreen = bit(24, false);
        self.prefs.screenreader = bit(25, false);
        self.prefs.discord_presence = bit(26, true);

        // Section 4: misc game data
        self.cookies = parse_f64_or(s4.first().copied(), 0.0);
        self.cookies_earned = parse_f64_or(s4.get(1).copied(), 0.0);
        self.cookie_clicks = parse_i64_or(s4.get(2).copied(), 0).max(0) as u64;
        self.golden_clicks = parse_i64_or(s4.get(3).copied(), 0).max(0) as u64;
        self.handmade_cookies = parse_f64_or(s4.get(4).copied(), 0.0);
        self.missed_golden_clicks = parse_i64_or(s4.get(5).copied(), 0).max(0) as u64;
        self.bg_type = parse_i64_or(s4.get(6).copied(), 0).max(0) as usize;
        self.milk_type = parse_i64_or(s4.get(7).copied(), 0).max(0) as usize;
        self.cookies_reset = parse_f64_or(s4.get(8).copied(), 0.0);
        self.elder_wrath = parse_i64_or(s4.get(9).copied(), 0).clamp(0, 3) as u8;
        self.pledges = parse_i64_or(s4.get(10).copied(), 0).max(0) as u32;
        self.pledge_t = parse_f64_or(s4.get(11).copied(), 0.0);
        self.next_research = parse_i64_or(s4.get(12).copied(), 0) as i32;
        self.research_t = parse_f64_or(s4.get(13).copied(), 0.0);
        self.resets = parse_i64_or(s4.get(14).copied(), 0).max(0) as u32;
        self.golden_clicks_local = parse_i64_or(s4.get(15).copied(), 0).max(0) as u64;
        self.cookies_sucked = parse_f64_or(s4.get(16).copied(), 0.0);
        self.wrinklers_popped = parse_i64_or(s4.get(17).copied(), 0).max(0) as u64;
        self.santa_level = parse_i64_or(s4.get(18).copied(), 0).max(0) as usize;
        self.reindeer_clicked = parse_i64_or(s4.get(19).copied(), 0).max(0) as u64;
        self.season_t = parse_f64_or(s4.get(20).copied(), 0.0);
        self.season_uses = parse_i64_or(s4.get(21).copied(), 0).max(0) as u32;
        self.season = s4
            .get(22)
            .copied()
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .unwrap_or_else(|| self.base_season.clone());
        let w_amt = parse_f64_or(s4.get(23).copied(), 0.0);
        let w_num = parse_i64_or(s4.get(24).copied(), 0).max(0) as u32;
        self.prestige = parse_f64_or(s4.get(25).copied(), 0.0);
        self.heavenly_chips = parse_f64_or(s4.get(26).copied(), 0.0);
        self.heavenly_chips_spent = parse_f64_or(s4.get(27).copied(), 0.0);
        self.heavenly_cookies = parse_f64_or(s4.get(28).copied(), 0.0);
        self.ascension_mode = parse_i64_or(s4.get(29).copied(), 0).max(0) as u8;
        for slot in 0..5 {
            self.permanent_upgrades[slot] = parse_i64_or(s4.get(30 + slot).copied(), -1) as i32;
        }
        self.dragon_level = parse_i64_or(s4.get(35).copied(), 0).max(0) as usize;
        if version < 2.0041 && self.dragon_level == DRAGON_LEVELS.len() - 2 {
            self.dragon_level = DRAGON_LEVELS.len() - 1;
        }
        if self.milk_type >= ALL_MILKS.len() {
            self.milk_type = 0;
        }
        self.dragon_aura = parse_i64_or(s4.get(36).copied(), 0).max(0) as usize;
        self.dragon_aura2 = parse_i64_or(s4.get(37).copied(), 0).max(0) as usize;
        self.chime_type = parse_i64_or(s4.get(38).copied(), 0).max(0) as usize;
        self.volume = parse_f64_or(s4.get(39).copied(), 75.0);
        let w_shinies = parse_i64_or(s4.get(40).copied(), 0).max(0) as u32;
        let w_amt_shinies = parse_f64_or(s4.get(41).copied(), 0.0);
        self.lumps = parse_f64_or(s4.get(42).copied(), -1.0);
        self.lumps_total = parse_f64_or(s4.get(43).copied(), -1.0);
        self.lump_t = parse_f64_or(s4.get(44).copied(), now);
        self.lump_refill = parse_f64_or(s4.get(45).copied(), 0.0);
        if version < 2.022 {
            self.lump_refill = self.fps * 60.0;
        }
        self.lump_current_type = parse_i64_or(s4.get(46).copied(), 0).clamp(0, 4) as u8;
        self.vault = s4
            .get(47)
            .copied()
            .filter(|x| !x.is_empty())
            .map(|x| {
                x.split(',')
                    .filter_map(|n| n.trim().parse::<u16>().ok())
                    .collect()
            })
            .unwrap_or_default();
        let actual_heralds = self.heralds;
        self.heralds = parse_f64_or(s4.get(48).copied(), self.heralds);
        self.fortune_gc = parse_i64_or(s4.get(49).copied(), 0) != 0;
        self.fortune_cps = parse_i64_or(s4.get(50).copied(), 0) != 0;
        self.cookies_ps_raw_highest = parse_f64_or(s4.get(51).copied(), 0.0);
        self.volume_music = parse_f64_or(s4.get(52).copied(), 50.0);
        self.cookies_sent = parse_i64_or(s4.get(53).copied(), 0).max(0) as u64;
        self.cookies_received = parse_i64_or(s4.get(54).copied(), 0).max(0) as u64;

        // Section 5: buildings
        self.buildings_owned = 0;
        let mut mg_saves = [""; BUILDINGS.len()];
        for i in 0..self.buildings.len() {
            self.buildings[i].on_minigame = false;
            self.buildings[i].free = 0;
            if let Some(entry) = s5.get(i).copied().filter(|x| !x.is_empty()) {
                let f: Vec<&str> = entry.split(',').collect();
                let amt = parse_i64_or(f.first().copied(), 0).max(0) as u32;
                let bought = parse_i64_or(f.get(1).copied(), 0).max(0) as u32;
                let total_c = parse_f64_or(f.get(2).copied(), 0.0);
                let lvl = if version < 2.003 {
                    0
                } else {
                    parse_i64_or(f.get(3).copied(), 0).max(0) as u32
                };
                let mg = f.get(4).copied().unwrap_or("");
                let muted = parse_i64_or(f.get(5).copied(), 0) != 0;
                let highest = if version >= 2.024 {
                    parse_i64_or(f.get(6).copied(), amt as i64).max(0) as u32
                } else {
                    amt
                };
                let b = &mut self.buildings[i];
                b.amount = amt;
                b.bought = bought;
                b.total_cookies = total_c;
                b.level = lvl;
                b.highest = highest;
                b.muted = muted;
                b.unlocked = amt > 0 || bought > 0 || self.cookies_earned >= BUILDINGS[i].base_price;
                mg.clone_into(&mut b.minigame_save);
                mg_saves[i] = mg;
                self.buildings_owned += amt;
            } else {
                let b = &mut self.buildings[i];
                b.amount = 0;
                b.bought = 0;
                b.highest = 0;
                b.total_cookies = 0.0;
                b.level = 0;
                b.muted = false;
                b.unlocked = false;
                b.minigame_save.clear();
            }
        }

        // Section 6: upgrades bitfield
        let u_raw = sections.get(6).copied().unwrap_or("");
        self.upgrades_owned = 0;
        if version < 1.035 && (u_raw.contains(',') || u_raw.contains(';')) {
            let entries: Vec<&str> = u_raw.split(';').collect();
            for id in 0..UPGRADE_COUNT {
                let (unlocked, bought) = if let Some(entry) = entries.get(id).filter(|s| !s.is_empty()) {
                    let mut parts = entry.split(',');
                    let ul = parse_i64_or(parts.next(), 0) != 0;
                    let bt = parse_i64_or(parts.next(), 0) != 0;
                    (ul, bt)
                } else {
                    (false, false)
                };
                self.upgrades[id].unlocked = unlocked;
                self.upgrades[id].bought = bought;
                if bought && counts_as_upgrade_owned(UPGRADES[id].pool) {
                    self.upgrades_owned += 1;
                }
            }
        } else {
            let is_plain_bits = u_raw.bytes().all(|b| b == b'0' || b == b'1');
            let u_bits: Vec<char> = if is_plain_bits {
                u_raw.chars().collect()
            } else if version < 1.05 {
                uncompress_large_bin(u_raw).chars().collect()
            } else if version < 1.0502 {
                unpack_legacy(u_raw).chars().collect()
            } else if version < 2.0046 {
                unpack2(u_raw).chars().collect()
            } else {
                u_raw.chars().collect()
            };
            for id in 0..UPGRADE_COUNT {
                let unlocked = u_bits.get(id * 2).map(|&c| c == '1').unwrap_or(false);
                let bought = u_bits.get(id * 2 + 1).map(|&c| c == '1').unwrap_or(false);
                self.upgrades[id].unlocked = unlocked;
                self.upgrades[id].bought = bought;
                if bought && counts_as_upgrade_owned(UPGRADES[id].pool) {
                    self.upgrades_owned += 1;
                }
            }
        }

        // Section 7: achievements bitfield
        let a_raw = sections.get(7).copied().unwrap_or("");
        self.achievements_owned = 0;
        if version < 1.035 && (a_raw.contains(',') || a_raw.contains(';')) {
            let entries: Vec<&str> = a_raw.split(';').collect();
            for id in 0..ACHIEV_COUNT {
                let won = entries
                    .get(id)
                    .filter(|s| !s.is_empty())
                    .map(|s| parse_i64_or(s.split(',').next(), 0) != 0)
                    .unwrap_or(false);
                self.achievements[id].won = won;
                if won && counts_as_achiev_owned(ACHIEVEMENTS[id].pool) {
                    self.achievements_owned += 1;
                }
            }
        } else {
            let is_plain_bits = a_raw.bytes().all(|b| b == b'0' || b == b'1');
            let a_bits: Vec<char> = if is_plain_bits {
                a_raw.chars().collect()
            } else if version < 1.05 {
                uncompress_large_bin(a_raw).chars().collect()
            } else if version < 1.0502 {
                unpack_legacy(a_raw).chars().collect()
            } else if version < 2.0046 {
                unpack2(a_raw).chars().collect()
            } else {
                a_raw.chars().collect()
            };
            for id in 0..ACHIEV_COUNT {
                let won = a_bits.get(id).map(|&c| c == '1').unwrap_or(false);
                self.achievements[id].won = won;
                if won && counts_as_achiev_owned(ACHIEVEMENTS[id].pool) {
                    self.achievements_owned += 1;
                }
            }
        }

        // Load minigames AFTER buildings, upgrades & achievements (so Seedless to nay / Farm level apply!)
        self.garden_reset(true);
        if !mg_saves[2].is_empty() && self.buildings[2].level > 0 {
            self.garden_load(mg_saves[2]);
        }
        self.market_reset(true);
        if !mg_saves[5].is_empty() && self.buildings[5].level > 0 {
            self.market_load(mg_saves[5]);
        }
        self.pantheon_reset();
        if !mg_saves[6].is_empty() && self.buildings[6].level > 0 {
            self.pantheon_load(mg_saves[6]);
        }
        self.grimoire_reset();
        if !mg_saves[7].is_empty() && self.buildings[7].level > 0 {
            self.grimoire_load(mg_saves[7]);
        }

        // Section 8: buffs (collected now, applied AFTER offline CpS)
        self.kill_buffs();
        let mut buffs_to_load: Vec<Vec<String>> = Vec::new();
        if let Some(b_sec) = sections.get(8).copied() {
            for entry in b_sec.split(';') {
                if !entry.is_empty() {
                    buffs_to_load.push(entry.split(',').map(|x| x.to_string()).collect());
                }
            }
        }

        // Section 9: modSaveData
        self.mod_save_data.clear();
        if let Some(m_sec) = sections.get(9).copied() {
            for entry in m_sec.split(';') {
                if let Some((mod_id, rest)) = entry.split_once(':') {
                    if mod_id == "META" || mod_id.is_empty() {
                        continue;
                    }
                    self.mod_save_data
                        .insert(mod_id.to_string(), safe_load_string(rest));
                }
            }
        }

        // Run building buy functions & unlock checks
        for i in 0..self.buildings.len() {
            self.building_buy_function(i);
            self.refresh_building(i);
        }

        if version < 1.0503 {
            self.lock("Persistent memory");
            self.lock("Season switcher");
        }

        // Advance timers
        let frames_elapsed = (((now - self.last_date) / 1000.0) * self.fps).ceil();
        if self.pledge_t > 0.0 {
            self.pledge_t = (self.pledge_t - frames_elapsed).max(1.0);
        }
        if self.season_t > 0.0 {
            self.season_t = (self.season_t - frames_elapsed).max(1.0);
        }
        if self.research_t > 0.0 {
            self.research_t = (self.research_t - frames_elapsed).max(1.0);
        }

        self.load_wrinklers_summary(w_amt, w_num, w_shinies, w_amt_shinies);

        if self.has("Season switcher") {
            for s in SEASONS {
                self.unlock(s.trigger);
            }
        }

        self.prestige = how_much_prestige(self.cookies_reset).floor();
        if (version - 1.9).abs() < 1e-9 {
            for id in 0..UPGRADE_COUNT {
                if self.upgrades[id].bought && UPGRADES[id].pool == Pool::Prestige {
                    self.upgrades[id].unlocked = false;
                    self.upgrades[id].bought = false;
                }
            }
            self.heavenly_chips = self.prestige;
            self.heavenly_chips_spent = 0.0;
        }
        if version <= 1.0466 {
            self.heavenly_chips = self.prestige;
            self.heavenly_chips_spent = 0.0;
        }
        self.bakery_name_set(&bakery_name);

        if self.ascension_mode != 1 {
            if self.has("Starter kit") {
                self.buildings[0].free = 10;
            }
            if self.has("Starter kitchen") {
                self.buildings[1].free = 5;
            }
        }

        self.calculate_gains();

        // Offline CpS catch-up (`main.js:3328-3371`)
        let time_offline = (now - self.last_date) / 1000.0;
        if self.has("Perfect idling") || self.has("Twin Gates of Transcendence") {
            let (max_time, percent) = if self.has("Perfect idling") {
                (60.0 * 60.0 * 24.0 * 1_000_000_000.0, 100.0)
            } else {
                let mut mt = 60.0 * 60.0;
                for d in [
                    "Belphegor",
                    "Mammon",
                    "Abaddon",
                    "Satan",
                    "Asmodeus",
                    "Beelzebub",
                    "Lucifer",
                ] {
                    if self.has(d) {
                        mt *= 2.0;
                    }
                }
                let mut pct = 5.0;
                for a in [
                    "Angels",
                    "Archangels",
                    "Virtues",
                    "Dominions",
                    "Cherubim",
                    "Seraphim",
                    "God",
                ] {
                    if self.has(a) {
                        pct += 10.0;
                    }
                }
                if self.has("Chimera") {
                    mt += 60.0 * 60.0 * 24.0 * 2.0;
                    pct += 5.0;
                }
                if self.has("Fern tea") {
                    pct += 3.0;
                }
                if self.has("Ichor syrup") {
                    pct += 7.0;
                }
                if self.has("Fortune #102") {
                    pct += 1.0;
                }
                (mt, pct)
            };
            let optimal = time_offline.min(max_time).max(0.0);
            let reduced = (time_offline - optimal).max(0.0);
            let amount = (optimal + reduced * 0.1) * self.cookies_ps * (percent / 100.0);
            if amount > 0.0 {
                let amt_str = beautify(amount, 0, self.prefs.format);
                let cookie_pl = self.loc.plural("%1 cookie", amount, &amt_str);
                let opt_t = say_time(optimal * self.fps, -1, self.fps, &self.loc, self.prefs.format);
                let extra = if reduced > 0.0 {
                    let red_t = say_time(reduced * self.fps, -1, self.fps, &self.loc, self.prefs.format);
                    format!(", plus {red_t} at {}%", (percent * 10.0).floor() / 100.0)
                } else {
                    String::new()
                };
                let title = self.loc.t("Welcome back!");
                let desc = format!(
                    "{}<br>({} at {}% CpS{}.)",
                    self.loc
                        .fmt("You earned <b>%1</b> while you were away.", &[&cookie_pl]),
                    opt_t,
                    percent.floor() as i64,
                    extra
                );
                self.notify(&title, &desc, [0, 11], 0.0);
                self.earn(amount);
            }
        }

        // Apply saved buffs AFTER offline CpS
        for parts in buffs_to_load {
            let tid = parse_i64_or(parts.first().map(|s| s.as_str()), -1);
            if tid >= 0 && (tid as usize) < BUFF_TYPE_NAMES.len() {
                let tname = BUFF_TYPE_NAMES[tid as usize];
                let max_t = parse_f64_or(parts.get(1).map(|s| s.as_str()), 0.0);
                let cur_t = parse_f64_or(parts.get(2).map(|s| s.as_str()), max_t);
                let a1 = parse_f64_or(parts.get(3).map(|s| s.as_str()), 0.0);
                let a2 = parse_f64_or(parts.get(4).map(|s| s.as_str()), 0.0);
                let a3 = parse_f64_or(parts.get(5).map(|s| s.as_str()), 0.0);
                if let Some(bname) = self.gain_buff(tname, max_t / self.fps, a1, a2, a3) {
                    if let Some(b) = self.buffs.get_mut(&bname) {
                        b.time = cur_t;
                    }
                }
            }
        }

        self.load_lumps();

        // Check 100 prestige upgrades achievement
        let prestige_owned = self
            .upgrades
            .iter()
            .enumerate()
            .filter(|&(id, st)| st.bought && UPGRADES[id].pool == crate::data::Pool::Prestige)
            .count();
        if prestige_owned >= 100 {
            self.win("All the stars in heaven");
        }

        if !self.season.is_empty() && self.season == self.base_season {
            match self.season.as_str() {
                "valentines" => self.notify(
                    &self.loc.t("Valentine's Day!"),
                    &self.loc.t("It's <b>Valentine's season</b>!<br>Love's in the air and cookies are just that much sweeter!"),
                    [20, 3],
                    180.0,
                ),
                "fools" => self.notify(
                    &self.loc.t("Business Day!"),
                    &self.loc.t("It's <b>Business season</b>!<br>Don't panic! Things are gonna be looking a little more corporate for a few days."),
                    [17, 6],
                    180.0,
                ),
                "halloween" => self.notify(
                    &self.loc.t("Halloween!"),
                    &self.loc.t("It's <b>Halloween season</b>!<br>Everything is just a little bit spookier!"),
                    [13, 8],
                    180.0,
                ),
                "christmas" => self.notify(
                    &self.loc.t("Christmas time!"),
                    &self.loc.t("It's <b>Christmas season</b>!<br>Bring good cheer to all and you just may get cookies in your stockings!"),
                    [12, 10],
                    180.0,
                ),
                "easter" => self.notify(
                    &self.loc.t("Easter!"),
                    &self.loc.t("It's <b>Easter season</b>!<br>Keep an eye out and you just might click a rabbit or two!"),
                    [0, 12],
                    180.0,
                ),
                _ => {}
            }
        }

        self.heralds = actual_heralds;
        self.update_special_tabs();
        // Rebuild spawn intervals only after restoring upgrades, effects and buffs.
        self.kill_shimmers();
        self.special_tab.clear();
        self.buy_bulk = 1;
        self.buy_mode = 1;
        self.store_to_refresh = true;
        self.upgrades_to_rebuild = true;
        self.calculate_gains();
        self.milk_hd = self.milk_h;
        self.refresh_store();
        self.rebuild_upgrades();

        let loaded = self.loc.t("Game loaded");
        self.notify(&loaded, "", [0, 0], 1.0);
        Ok(())
    }
}

/* ============================================================================
   Read-Only Steam Save Guard + Atomic Save Writer (mirrors src/engine/save-file.js)
   ============================================================================ */

pub fn assert_safe_save_path(
    target_path: &Path,
    read_only_steam_path: Option<&Path>,
) -> Result<(), String> {
    let raw = target_path.to_string_lossy();
    let lower = raw.to_ascii_lowercase();
    // Block NTFS alternate data streams (anything with `:` after drive letter)
    let after_drive = if lower.len() >= 2 && lower.as_bytes()[1] == b':' {
        &lower[2..]
    } else {
        &lower
    };
    if after_drive.contains(':') {
        return Err(format!("Refusing to write to NTFS alternate stream: {raw}"));
    }
    // Windows normalizes trailing spaces and dots on ordinary file paths.
    if lower.trim_end_matches([' ', '.']).ends_with(".cki") {
        return Err(format!(
            "Refusing to write to Steam .cki save file (read-only guard): {raw}"
        ));
    }
    if let Some(ro) = read_only_steam_path {
        let canon_ro = fs::canonicalize(ro).unwrap_or_else(|_| PathBuf::from(ro));
        let canon_target = fs::canonicalize(target_path).unwrap_or_else(|_| PathBuf::from(target_path));
        if canon_ro.to_string_lossy().eq_ignore_ascii_case(&canon_target.to_string_lossy()) {
            return Err(format!(
                "Refusing to overwrite read-only Steam save: {}",
                ro.display()
            ));
        }
    }
    Ok(())
}

pub fn save_file_atomic(
    target_path: &Path,
    content: &str,
    read_only_steam_path: Option<&Path>,
) -> Result<(), String> {
    assert_safe_save_path(target_path, read_only_steam_path)?;
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    // Exclusive creation also protects existing links and leftovers from a crash.
    static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
    let target_name = target_path.file_name().ok_or("Missing save file name")?.to_string_lossy();
    let (tmp, mut file) = loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let name = format!(".cookie-save-{}-{id}.tmp", std::process::id());
        if target_name.trim_end_matches([' ', '.']).eq_ignore_ascii_case(&name) {
            continue;
        }
        let tmp = target_path.with_file_name(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("create temp save failed: {e}")),
        }
    };
    let written = file.write_all(content.as_bytes()).and_then(|_| file.sync_all());
    drop(file);
    let result = written
        .map_err(|e| format!("write temp save failed: {e}"))
        .and_then(|()| fs::rename(&tmp, target_path).map_err(|e| format!("atomic rename failed: {e}")));
    if let Err(error) = result {
        if let Err(e) = fs::remove_file(&tmp) {
            return Err(format!("{error}; could not remove {}: {e}", tmp.display()));
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rel(label: &str, got: f64, expected: f64, tol: f64) {
        let rel = if expected == 0.0 {
            got.abs()
        } else {
            ((got - expected) / expected).abs()
        };
        assert!(
            rel <= tol,
            "{label}: got={got:.17e}, expected={expected:.17e}, rel_err={rel:.3e} > {tol:.1e}"
        );
    }

    const NOW: f64 = 1_700_000_000_000.0;

    fn fixed_game() -> GameState {
        let mut g = GameState::new();
        g.now_override = Some(NOW);
        g.start_date = NOW - 3600_000.0;
        g.full_date = NOW - 86400_000.0;
        g.lump_t = NOW;
        g.base_season.clear();
        g.season.clear();
        g.rng = crate::prng::SeedRng::from_seed("round-trip");
        g
    }

    fn populated_game() -> GameState {
        let mut g = fixed_game();
        g.bakery_name = "Café Crumb".into();
        g.seed = "abcde".into();
        g.you_customizer.genes = [1, 2, 1, 3, 2, 1, 0];
        g.earn(1.23e30);
        g.cookies_reset = 1.01e15;
        g.prestige = 10.0;
        g.heavenly_chips = 7.0;
        g.lumps = 12.0;
        g.lumps_total = 50.0;
        g.vault = vec![1, 4];
        g.cookies_received = 3;
        g.prefs.discord_presence = false;
        g.mod_save_data.insert("sample".into(), "a;b|c,d:e".into());
        for i in 0..g.buildings.len() {
            let amount = 25 - i as i32;
            assert_eq!(g.buy_building(i, Some(amount)), amount as u32);
            g.buildings[i].level = 1 + i as u32 % 4;
            g.buildings[i].total_cookies = 1e24 * (i + 1) as f64;
        }
        for name in ["Reinforced index finger", "Kitten helpers", "Plastic mouse"] {
            g.earn_upgrade(crate::state::upgrade_id_by_name(name).unwrap());
        }
        g.garden.next_step = NOW + 300_000.0;
        g.garden.unlocked_seeds[3] = true;
        g.garden.unlocked_seeds[4] = true;
        g.garden.harvests_total = 123;
        g.garden.plot[2][2] = [4, 90]; // mature gildmillet
        g.garden.plot[2][3] = [5, 90]; // mature clover
        g.garden_compute_boost_plot();
        g.garden_compute_effs();
        g.market.office_level = 1;
        g.market.goods[0].stock = 12;
        g.market.profit = 78.5;
        assert!(g.pantheon_place_god(0, 0));
        assert!(g.pantheon_place_god(8, 1));
        g.grimoire_compute_magic_m();
        g.grimoire.magic = 12.5;
        g.grimoire.spells_cast_total = 87;
        g.gain_buff("frenzy", 77.0, 7.0, 0.0, 0.0).unwrap();
        g.calculate_gains();
        // The first pass awards production achievements, which affect milk.
        g.calculate_gains();
        g.refresh_store();
        g
    }

    #[test]
    fn current_export_restores_progress_and_recomputes_production() {
        let mut original = populated_game();
        original.bg_type = 12;
        original.milk_type = 11;
        original.chime_type = 3;
        original.volume = 1.0;
        original.volume_music = 0.0;
        original.prefs.milk = false;
        original.prefs.not_scary = true;
        let mut loaded = fixed_game();
        loaded.load_save(&original.write_save(1), false).unwrap();
        assert_eq!((loaded.bg_type, loaded.milk_type, loaded.chime_type), (12, 11, 3));
        assert_eq!((loaded.volume, loaded.volume_music), (1.0, 0.0));
        assert!(!loaded.prefs.milk && loaded.prefs.not_scary);
        assert!(loaded.milk_hd > 0.0);
        assert_eq!(loaded.milk_hd, loaded.milk_h);
        assert_eq!(loaded.bakery_name, original.bakery_name);
        assert_eq!(loaded.seed, original.seed);
        assert_eq!(loaded.you_customizer.genes, original.you_customizer.genes);
        assert_eq!(loaded.cookies, original.cookies);
        assert_eq!(loaded.upgrades_owned, original.upgrades_owned);
        assert_eq!(loaded.achievements_owned, original.achievements_owned);
        assert_eq!(loaded.buildings_owned, original.buildings_owned);
        assert_eq!(loaded.prestige, original.prestige);
        assert_eq!(loaded.heavenly_chips, original.heavenly_chips);
        assert_eq!(loaded.vault, original.vault);
        assert_eq!(loaded.cookies_received, original.cookies_received);
        assert!(!loaded.prefs.discord_presence);
        assert_eq!(loaded.mod_save_data, original.mod_save_data);
        assert_eq!(loaded.pantheon.slot, original.pantheon.slot);
        assert_eq!(loaded.grimoire.magic_m, original.grimoire.magic_m);
        assert_rel("goldenCookieGain", loaded.eff("goldenCookieGain"), 1.01, 1e-12);
        assert_rel("goldenCookieFreq", loaded.eff("goldenCookieFreq"), 1.01, 1e-12);
        assert_rel("goldenCookieEffDur", loaded.eff("goldenCookieEffDur"), 1.001, 1e-12);
        for (i, (after, before)) in loaded.buildings.iter().zip(&original.buildings).enumerate() {
            assert_eq!(after.amount, before.amount);
            assert_eq!(after.level, before.level);
            assert_eq!(after.total_cookies, before.total_cookies);
            assert_rel(&format!("building[{i}].stored_cps"), after.stored_cps, before.stored_cps, 1e-12);
            assert_rel(&format!("building[{i}].price"), after.price, before.price, 1e-12);
        }
        for (label, after, before) in [
            ("kitten_mult", loaded.kitten_mult, original.kitten_mult),
            ("building_cps", loaded.building_cps, original.building_cps),
            ("global_cps_mult", loaded.global_cps_mult, original.global_cps_mult),
            ("cookies_ps_raw", loaded.cookies_ps_raw, original.cookies_ps_raw),
            ("unbuffed_cps", loaded.unbuffed_cps, original.unbuffed_cps),
            ("cookies_ps", loaded.cookies_ps, original.cookies_ps),
            ("computed_mouse_cps", loaded.computed_mouse_cps, original.computed_mouse_cps),
        ] {
            assert_rel(label, after, before, 1e-12);
        }
    }

    #[test]
    fn challenge_saves_runtime_minigames_without_enabling_them() {
        let mut g = fixed_game();
        g.load_save(&populated_game().write_save(1), false).unwrap();
        // Change the runtime after loading, leaving older cached strings behind.
        g.garden.unlocked_seeds[12] = true;
        g.garden.harvests_total += 1;
        g.market.goods[0].stock += 5;
        g.market.profit += 10.0;
        assert!(g.pantheon_place_god(6, 2));
        g.grimoire.spells_cast_total += 1;
        g.ascension_mode = 1;
        let mut loaded = fixed_game();
        loaded.load_save(&g.write_save(1), false).unwrap();
        assert_eq!(loaded.ascension_mode, 1);
        for i in [2, 5, 6, 7] {
            assert!(!loaded.is_minigame_ready(i));
        }
        assert!(loaded.garden.unlocked_seeds[12]);
        assert_eq!(loaded.garden.harvests_total, 124);
        assert_eq!(loaded.market.goods[0].stock, 17);
        assert_eq!(loaded.market.profit, 88.5);
        assert_eq!(loaded.pantheon.slot, [0, 8, 6]);
        assert_eq!(loaded.grimoire.spells_cast_total, 88);
    }

    #[test]
    fn incomplete_current_import_never_resets_live_progress() {
        let mut live = populated_game();
        live.t = 1234;
        let before = live.write_save(2);
        let raw = fixed_game().write_save(2);
        let sections: Vec<_> = raw.split('|').collect();
        let mut reject = |data: &str| {
            let export = js_escape(&format!("{}!END!", utf8_to_b64(data)));
            assert!(live.load_save(&export, false).is_err());
            assert_eq!(live.t, 1234);
            assert_eq!(live.write_save(2), before);
        };
        for end in 1..sections.len() {
            reject(&sections[..end].join("|"));
        }
        for i in [2, 3, 4, 5, 6, 7] {
            let mut truncated = sections.clone();
            let field = sections[i];
            truncated[i] = match i {
                2 | 4 | 5 => field.trim_end_matches(';').rsplit_once(';').unwrap().0,
                _ => &field[..field.len() - 1],
            };
            reject(&truncated.join("|"));
        }
        let mut malformed = sections.clone();
        malformed[5] = sections[5].rsplit_once(',').unwrap().0;
        reject(&malformed.join("|"));
        let invalid_bits = sections[6].replacen('0', "x", 1);
        malformed = sections;
        malformed[6] = &invalid_bits;
        reject(&malformed.join("|"));
    }

    #[test]
    fn corrupt_current_import_preserves_live_progress() {
        let mut live = populated_game();
        live.t = 1234;
        let before = live.write_save(2);
        let mut source = fixed_game();
        source.bakery_name = "Café".into();
        let raw = source.write_save(2);
        let mut invalid_utf8 = raw.as_bytes().to_vec();
        invalid_utf8[raw.find('é').unwrap()] = 0xff;
        let mut reject = |bytes: &[u8]| {
            let export = js_escape(&format!("{}!END!", crate::format::base64_encode(bytes)));
            assert!(live.load_save(&export, false).is_err());
            assert_eq!(live.t, 1234);
            assert_eq!(live.write_save(2), before);
        };
        reject(&invalid_utf8);
        let sections: Vec<_> = raw.split('|').collect();
        for (index, bad) in [
            (0, "broken"), (1, "NaN"), (4, " "), (8, "Infinity"),
            (26, "-inf"), (42, "1e999"), (51, "12x"),
        ] {
            let mut misc: Vec<_> = sections[4].split(';').collect();
            misc[index] = bad;
            let data = misc.join(";");
            let mut corrupted = sections.clone();
            corrupted[4] = &data;
            reject(corrupted.join("|").as_bytes());
        }
    }

    #[test]
    fn live_import_restarts_timed_spawns_with_loaded_upgrades() {
        let mut live = fixed_game();
        live.season = "christmas".into();
        live.golden_time = live.golden_max_time;
        live.reindeer_time = live.reindeer_max_time;
        live.update_shimmers();
        assert!(live.golden_spawned && live.reindeer_spawned);
        live.golden_chain = 3;

        let mut source = fixed_game();
        source.season = "christmas".into();
        source.earn_upgrade(crate::state::upgrade_id_by_name("Lucky day").unwrap());
        live.load_save(&source.write_save(1), false).unwrap();
        assert!(live.shimmers.is_empty());
        assert!(!live.golden_spawned && !live.reindeer_spawned);
        assert_eq!(live.golden_chain, 0);
        assert_eq!((live.golden_time, live.reindeer_time), (0.0, 0.0));
        assert_eq!(live.golden_max_time, source.golden_time_mod(false, 15.0));
        live.update_shimmers();
        assert_eq!((live.golden_time, live.reindeer_time), (1.0, 1.0));
    }

    #[test]
    fn legacy_import_accepts_shorter_sections_and_missing_later_fields() {
        let mut g = fixed_game();
        let data = "1.04||100;200;300;Old bakery|111|125;250;|3,3,20;|11|1";
        g.load_save(&utf8_to_b64(data), false).unwrap();
        assert_eq!(g.bakery_name, "Old bakery");
        assert_eq!(g.cookies, 125.0);
        assert_eq!(g.buildings_owned, 3);
        assert!(g.upgrades[0].bought);
        assert!(g.achievements[0].won);
    }

    #[test]
    fn atomic_save_replaces_only_the_target_and_cleans_up_on_failure() {
        let dir = std::env::temp_dir().join(format!(
            "cookie-engine-save-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let target = dir.join("profile.txt");
        let sibling = dir.join("profile.tmp");
        let backup = dir.join("backup.txt");
        let steam = dir.join("save.CKI");
        fs::write(&steam, "protected").unwrap();
        fs::write(&sibling, "unrelated").unwrap();
        fs::hard_link(&sibling, &backup).unwrap();
        assert!(save_file_atomic(&steam, "bad", None).is_err());
        assert!(save_file_atomic(&backup, "bad", Some(&backup)).is_err());
        assert!(assert_safe_save_path(&dir.join("save.txt:stream"), None).is_err());
        assert!(assert_safe_save_path(&dir.join("save.cki. "), None).is_err());
        save_file_atomic(&target, "first", Some(&steam)).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "first");
        assert_eq!(fs::read_to_string(&sibling).unwrap(), "unrelated");
        save_file_atomic(&sibling, "second", Some(&steam)).unwrap();
        assert_eq!(fs::read_to_string(&sibling).unwrap(), "second");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "unrelated");
        assert_eq!(fs::read_to_string(&steam).unwrap(), "protected");
        let blocked = dir.join("directory");
        fs::create_dir(&blocked).unwrap();
        assert!(save_file_atomic(&blocked, "bad", None).is_err());
        assert!(blocked.is_dir());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 5, "leaked temporary save");
        fs::remove_dir_all(dir).unwrap();
    }
}
