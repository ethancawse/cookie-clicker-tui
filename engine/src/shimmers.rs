//! Exact Cookie Clicker v2.053 Shimmers (Golden/Wrath Cookies & Reindeer) (`main.js:5189-5908`).

use crate::data::{EGG_DROPS, RARE_EGG_DROPS, UPGRADES};
use crate::format::beautify;
use crate::state::{upgrade_id_by_name, GameState, Shimmer};

const BLAB_MESSAGES: &[&str] = &[
    "Cookie crumbliness x3 for 60 seconds!",
    "Chocolatiness x7 for 77 seconds!",
    "Dough elasticity halved for 66 seconds!",
    "Golden cookie shininess doubled for 3 seconds!",
    "World economy halved for 30 seconds!",
    "Grandma kisses 23% stingier for 45 seconds!",
    "Thanks for clicking!",
    "Fooled you! This one was just a test.",
    "Golden cookies clicked +1!",
    "Your click has been registered. Thank you for your cooperation.",
    "Thanks! That hit the spot!",
    "Thank you. A team has been dispatched.",
    "They know.",
    "Oops. This was just a chocolate cookie with shiny aluminium foil.",
    "Eschaton immanentized!",
    "Oh, that tickled!",
    "Again.",
    "You've made a grave mistake.",
    "Chocolate chips reshuffled!",
    "Randomized chance card outcome!",
    "Mouse acceleration +0.03%!",
    "Ascension bonuses x5,000 for 0.1 seconds!",
    "Gained 1 extra!",
    "Sorry, better luck next time!",
    "I felt that.",
    "Nice try, but no.",
    "Wait, sorry, I wasn't ready yet.",
    "Yippee!",
    "Bones removed.",
    "Organs added.",
    "Did you just click that?",
    "Huh? Oh, there was nothing there.",
    "You saw nothing.",
    "It seems you hallucinated that golden cookie.",
    "This golden cookie was a complete fabrication.",
    "In theory there's no wrong way to click a golden cookie, but you just did that, somehow.",
    "All cookies multiplied by 999!<br>All cookies divided by 999!",
    "Why?",
];

const REINDEER_NAMES: &[&str] = &[
    "Dasher", "Dancer", "Prancer", "Vixen", "Comet", "Cupid", "Donner", "Blitzen", "Rudolph",
];

const REINDEER_COOKIES: &[&str] = &[
    "Christmas tree biscuits",
    "Snowflake biscuits",
    "Snowman biscuits",
    "Holly biscuits",
    "Candy cane biscuits",
    "Bell biscuits",
    "Present biscuits",
];

impl GameState {
    pub fn golden_count(&self) -> usize {
        self.shimmers
            .iter()
            .filter(|s| s.kind == "golden" && !s.no_count)
            .count()
    }

    pub fn play_golden_cookie_chime(&mut self) {
        if self.chime_type == 0 || self.ascension_mode == 1 {
            return;
        }
        let snd = match self.chime_type {
            1 => "snd/chime.mp3",
            2 => "snd/fortune.mp3",
            3 => "snd/cymbalRev.mp3",
            4 => "snd/squeak1.mp3",
            _ => "snd/chime.mp3",
        };
        self.play_sound(snd, 0.75);
    }

    pub fn golden_time_mod(&self, wrath: bool, base_min: f64) -> f64 {
        let mut m = base_min;
        if self.has("Lucky day") {
            m /= 2.0;
        }
        if self.has("Serendipity") {
            m /= 2.0;
        }
        if self.has("Golden goose egg") {
            m *= 0.95;
        }
        if self.has("Heavenly luck") {
            m *= 0.95;
        }
        if self.has("Green yeast digestives") {
            m *= 0.99;
        }
        m *= 1.0 - self.aura_mult("Arcane Aura") * 0.05;
        if self.has_buff("Sugar blessing").is_some() {
            m *= 0.9;
        }
        if self.season == "easter" && self.has("Starspawn") {
            m *= 0.98;
        } else if self.season == "halloween" && self.has("Starterror") {
            m *= 0.98;
        } else if self.season == "valentines" && self.has("Starlove") {
            m *= 0.98;
        } else if self.season == "fools" && self.has("Startrade") {
            m *= 0.95;
        }
        if !wrath {
            m *= 1.0 / self.eff("goldenCookieFreq");
        } else {
            m *= 1.0 / self.eff("wrathCookieFreq");
        }
        match self.has_god("industry") {
            1 => m *= 1.1,
            2 => m *= 1.06,
            3 => m *= 1.03,
            _ => {}
        }
        match self.has_god("mother") {
            1 => m *= 1.15,
            2 => m *= 1.1,
            3 => m *= 1.05,
            _ => {}
        }
        if !self.season.is_empty() {
            let s_lvl = self.has_god("seasons");
            if self.season != "fools" {
                match s_lvl {
                    1 => m *= 0.97,
                    2 => m *= 0.98,
                    3 => m *= 0.99,
                    _ => {}
                }
            } else {
                match s_lvl {
                    1 => m *= 0.955,
                    2 => m *= 0.97,
                    3 => m *= 0.985,
                    _ => {}
                }
            }
        }
        if self.golden_chain > 0 {
            m = 0.05;
        }
        if self.has("Gold hoard") {
            m = 0.01;
        }
        (self.fps * 60.0 * m).ceil()
    }

    pub fn reindeer_time_mod(&self, base_min: f64) -> f64 {
        let mut m = base_min;
        if self.has("Reindeer baking grounds") {
            m /= 2.0;
        }
        if self.has("Starsnow") {
            m *= 0.95;
        }
        match self.has_god("seasons") {
            1 => m *= 0.9,
            2 => m *= 0.95,
            3 => m *= 0.97,
            _ => {}
        }
        m *= 1.0 / self.eff("reindeerFreq");
        if self.has("Reindeer season") {
            m = 0.01;
        }
        (self.fps * 60.0 * m).ceil()
    }

    pub fn spawn_shimmer(
        &mut self,
        kind: &str,
        force: &str,
        force_wrath: Option<bool>,
        no_count: bool,
        spawn_lead: bool,
    ) -> u32 {
        let id = self.next_shimmer_id;
        self.next_shimmer_id += 1;

        if kind == "reindeer" {
            if !self.reindeer_spawned && self.chime_type != 0 && self.ascension_mode != 1 {
                self.play_sound("snd/jingle.mp3", 1.0);
            }
            let mut dur = 4.0;
            if self.has("Weighted sleighs") {
                dur *= 2.0;
            }
            dur *= self.eff("reindeerDur");
            let y = (self.rng.next_f64() * (self.window_h - 256.0).max(0.0)).floor();
            let sh = Shimmer {
                id,
                kind: "reindeer".to_string(),
                x: -128.0,
                y,
                life: (self.fps * dur).ceil(),
                dur,
                size_mult: 1.0,
                wrath: false,
                force: force.to_string(),
                force_obj_no_count: no_count,
                spawn_lead,
                chain: 0,
                no_count,
                opacity: 1.0,
            };
            self.shimmers.push(sh);
            self.recalculate_gains = true;
            return id;
        }

        // Golden / Wrath cookie
        if !self.golden_spawned && force != "cookie storm drop" {
            self.play_golden_cookie_chime();
        }
        let wrath = match force_wrath {
            Some(w) => w,
            None => {
                (self.elder_wrath == 1 && self.rng.next_f64() < 1.0 / 3.0)
                    || (self.elder_wrath == 2 && self.rng.next_f64() < 2.0 / 3.0)
                    || self.elder_wrath >= 3
                    || self.has_god("scorn") > 0
            }
        };

        let existing_n = self.golden_count();
        let mut dur = 13.0;
        if self.has("Lucky day") {
            dur *= 2.0;
        }
        if self.has("Serendipity") {
            dur *= 2.0;
        }
        if self.has("Decisive fate") {
            dur *= 1.05;
        }
        if self.has("Lucky digit") {
            dur *= 1.01;
        }
        if self.has("Lucky number") {
            dur *= 1.01;
        }
        if self.has("Lucky payout") {
            dur *= 1.01;
        }
        if !wrath {
            dur *= self.eff("goldenCookieDur");
        } else {
            dur *= self.eff("wrathCookieDur");
        }
        dur *= 0.95_f64.powi(existing_n as i32);
        if self.golden_chain > 0 {
            dur = (10.0 / self.golden_chain as f64).max(2.0);
        }

        let x = (self.rng.next_f64() * (self.window_w - 300.0 - 128.0).max(100.0)).floor();
        let y = (self.rng.next_f64() * (self.window_h - 128.0).max(100.0)).floor();
        let sh = Shimmer {
            id,
            kind: "golden".to_string(),
            x,
            y,
            life: (self.fps * dur).ceil(),
            dur,
            size_mult: 1.0,
            wrath,
            force: force.to_string(),
            force_obj_no_count: no_count,
            spawn_lead,
            chain: self.golden_chain,
            no_count,
            opacity: 0.0,
        };
        self.shimmers.push(sh);
        if !no_count {
            self.recalculate_gains = true;
        }
        id
    }

    pub fn kill_shimmers(&mut self) {
        self.shimmers.clear();
        self.golden_chain = 0;
        self.golden_total_from_chain = 0.0;
        self.golden_last.clear();
        self.golden_time = 0.0;
        self.golden_spawned = false;
        self.golden_min_time = self.golden_time_mod(false, 5.0);
        self.golden_max_time = self.golden_time_mod(false, 15.0);
        self.reindeer_time = 0.0;
        self.reindeer_spawned = false;
        self.reindeer_min_time = self.reindeer_time_mod(3.0);
        self.reindeer_max_time = self.reindeer_time_mod(6.0);
        self.recalculate_gains = true;
    }

    pub fn drop_egg(&mut self, mut fail_rate: f64) {
        if self.season != "easter" {
            return;
        }
        fail_rate *= 1.0 / self.drop_rate_mult();
        if self.has_achiev("Hide & seek champion") {
            fail_rate *= 0.7;
        }
        if self.has("Omelette") {
            fail_rate *= 0.9;
        }
        if self.has("Starspawn") {
            fail_rate *= 0.9;
        }
        match self.has_god("seasons") {
            1 => fail_rate *= 0.9,
            2 => fail_rate *= 0.95,
            3 => fail_rate *= 0.97,
            _ => {}
        }
        if self.rng.next_f64() >= fail_rate {
            let pick = |rng: &mut crate::prng::SeedRng| -> &'static str {
                if rng.next_f64() < 0.1 {
                    let i = (rng.next_f64() * RARE_EGG_DROPS.len() as f64).floor() as usize
                        % RARE_EGG_DROPS.len();
                    RARE_EGG_DROPS[i]
                } else {
                    let i = (rng.next_f64() * EGG_DROPS.len() as f64).floor() as usize
                        % EGG_DROPS.len();
                    EGG_DROPS[i]
                }
            };
            let mut drop = pick(&mut self.rng);
            if self.has(drop) || self.has_unlocked(drop) {
                drop = pick(&mut self.rng);
            }
            if self.has(drop) || self.has_unlocked(drop) {
                return;
            }
            self.unlock(drop);
            let icon = upgrade_id_by_name(drop)
                .map(|id| UPGRADES[id].icon)
                .unwrap_or([0, 12]);
            let title = self.loc.t("You found an egg!");
            self.notify(&title, &format!("<b>{drop}</b>"), icon, 0.0);
        }
    }

    pub fn update_shimmers(&mut self) {
        let mut expired_indices = Vec::new();
        let fps = self.fps;
        for (idx, s) in self.shimmers.iter_mut().enumerate() {
            if s.kind == "golden" {
                let dur_frames = (fps * s.dur).max(1.0);
                let curve = 1.0 - ((s.life / dur_frames) * 2.0 - 1.0).powi(4);
                s.opacity = curve.clamp(0.0, 1.0);
            }
            s.life -= 1.0;
            if s.life <= 0.0 {
                expired_indices.push(idx);
            }
        }
        for idx in expired_indices.into_iter().rev() {
            let s = self.shimmers.remove(idx);
            if s.kind == "golden" {
                if self.golden_chain > 0 && self.golden_total_from_chain > 0.0 {
                    let amt = beautify(self.golden_total_from_chain, 0, self.prefs.format);
                    let pl = self.loc.plural("%1 cookie", self.golden_total_from_chain, &amt);
                    let msg = self.loc.fmt(
                        "Cookie chain broken.<br><small>You made %1.</small>",
                        &[&pl],
                    );
                    self.popup(&msg, s.x + 48.0, s.y);
                    self.golden_chain = 0;
                    self.golden_total_from_chain = 0.0;
                }
                if s.spawn_lead {
                    self.missed_golden_clicks += 1;
                    self.golden_time = 0.0;
                    self.golden_spawned = false;
                    self.golden_min_time = self.golden_time_mod(s.wrath, 5.0);
                    self.golden_max_time = self.golden_time_mod(s.wrath, 15.0);
                }
            } else if s.kind == "reindeer" && s.spawn_lead {
                self.reindeer_time = 0.0;
                self.reindeer_spawned = false;
                self.reindeer_min_time = self.reindeer_time_mod(3.0);
                self.reindeer_max_time = self.reindeer_time_mod(6.0);
            }
            if !s.no_count {
                self.recalculate_gains = true;
            }
        }

        // Cookie storm drops!
        if self.has_buff("Cookie storm").is_some() && self.rng.next_f64() < 0.5 {
            let id = self.spawn_shimmer("golden", "cookie storm drop", None, true, false);
            if let Some(sh) = self.shimmers.iter_mut().find(|s| s.id == id) {
                let dur = (self.rng.next_f64() * 4.0 + 1.0).ceil();
                sh.dur = dur;
                sh.life = (self.fps * dur).ceil();
                sh.size_mult = self.rng.next_f64() * 0.75 + 0.25;
            }
        }

        // Golden cookie timer
        if !self.has("Golden switch [off]") && !self.golden_spawned {
            self.golden_time += 1.0;
            let span = (self.golden_max_time - self.golden_min_time).max(1.0);
            let p = ((self.golden_time - self.golden_min_time) / span).max(0.0).powi(5);
            if self.rng.next_f64() < p {
                self.spawn_shimmer("golden", "", None, false, true);
                if self.has("Distilled essence of redoubled luck") && self.rng.next_f64() < 0.01 {
                    self.spawn_shimmer("golden", "", None, false, false);
                }
                self.golden_spawned = true;
            }
        }

        // Reindeer timer (Christmas)
        if self.season == "christmas" && !self.reindeer_spawned {
            self.reindeer_time += 1.0;
            let span = (self.reindeer_max_time - self.reindeer_min_time).max(1.0);
            let p = ((self.reindeer_time - self.reindeer_min_time) / span).max(0.0).powi(5);
            if self.rng.next_f64() < p {
                self.spawn_shimmer("reindeer", "", None, false, true);
                if self.has("Distilled essence of redoubled luck") && self.rng.next_f64() < 0.01 {
                    self.spawn_shimmer("reindeer", "", None, false, false);
                }
                self.reindeer_spawned = true;
            }
        }
    }

    pub fn pop_shimmer(&mut self, shimmer_id: u32) -> bool {
        let Some(pos) = self.shimmers.iter().position(|s| s.id == shimmer_id) else {
            return false;
        };
        let me = self.shimmers.remove(pos);
        self.lose_shimmering_veil("shimmer");

        if me.kind == "reindeer" {
            self.reindeer_clicked += 1;
            if me.spawn_lead {
                self.reindeer_time = 0.0;
                self.reindeer_spawned = false;
                self.reindeer_min_time = self.reindeer_time_mod(3.0);
                self.reindeer_max_time = self.reindeer_time_mod(6.0);
            }
            let mut val = self.cookies_ps * 60.0;
            if self.has_buff("Elder frenzy").is_some() {
                val *= 0.5;
            }
            if self.has_buff("Frenzy").is_some() {
                val *= 0.75;
            }
            let mut moni = val.max(25.0);
            if self.has("Ho ho ho-flavored frosting") {
                moni *= 2.0;
            }
            moni *= self.eff("reindeerGain");
            self.earn(moni);
            if self.has_buff("Elder frenzy").is_some() {
                self.win("Eldeer");
            }
            let mut fail_rate = if self.has_achiev("Let it snow") { 0.6 } else { 0.8 };
            fail_rate *= 1.0 / self.drop_rate_mult();
            if self.has("Starsnow") {
                fail_rate *= 0.95;
            }
            match self.has_god("seasons") {
                1 => fail_rate *= 0.9,
                2 => fail_rate *= 0.95,
                3 => fail_rate *= 0.97,
                _ => {}
            }
            let mut dropped = "";
            if self.rng.next_f64() > fail_rate {
                let idx = (self.rng.next_f64() * REINDEER_COOKIES.len() as f64).floor() as usize
                    % REINDEER_COOKIES.len();
                let cand = REINDEER_COOKIES[idx];
                if !self.has_unlocked(cand) && !self.has(cand) {
                    self.unlock(cand);
                    dropped = cand;
                }
            }
            let rname = REINDEER_NAMES
                [(self.rng.next_f64() * REINDEER_NAMES.len() as f64).floor() as usize
                    % REINDEER_NAMES.len()];
            let amt_s = beautify(moni, 0, self.prefs.format);
            let pl = self.loc.plural("%1 cookie", moni, &amt_s);
            let title = self.loc.fmt("You found %1!", &[rname]);
            let mut desc = self.loc.fmt("The reindeer gives you %1.", &[&pl]);
            if !dropped.is_empty() {
                desc.push_str("<br>");
                desc.push_str(&self.loc.fmt("You are also rewarded with %1!", &[dropped]));
            }
            self.notify(&title, &desc, [12, 9], 6.0);
            self.popup(
                &format!("<div style=\"font-size:80%;\">+{}!</div>", pl),
                self.mouse_x,
                self.mouse_y,
            );
            self.play_sound("snd/jingleClick.mp3", 1.0);
            self.recalculate_gains = true;
            return true;
        }

        // Golden / Wrath cookie pop (`main.js:5393-5662`)
        if !me.no_count {
            self.golden_clicks += 1;
            self.golden_clicks_local += 1;
            for &(thr, ach) in &[
                (1, "Golden cookie"),
                (7, "Lucky cookie"),
                (27, "A stroke of luck"),
                (77, "Fortune"),
                (777, "Leprechaun"),
                (7777, "Black cat's paw"),
                (27777, "Seven horseshoes"),
            ] {
                if self.golden_clicks >= thr {
                    self.win(ach);
                }
            }
            if self.golden_clicks >= 7 {
                self.unlock("Lucky day");
            }
            if self.golden_clicks >= 27 {
                self.unlock("Serendipity");
            }
            if self.golden_clicks >= 77 {
                self.unlock("Get lucky");
            }
            if (me.life / self.fps) > (me.dur - 1.0) {
                self.win("Early bird");
            }
            if me.life < self.fps {
                self.win("Fading luck");
            }
            if me.wrath {
                self.win("Wrath cookie");
            }
        }

        // Holobore unslot on golden cookie click!
        if self.has_god("asceticism") > 0 {
            self.pantheon_slot_god_raw(0, -1);
            self.pantheon.swaps = 0;
            self.pantheon.swap_t = self.current_time_ms();
        }

        let mut list: Vec<&'static str> = Vec::new();
        if me.wrath {
            list.extend(["clot", "multiply cookies", "ruin cookies"]);
        } else {
            list.extend(["frenzy", "multiply cookies"]);
        }
        if me.wrath && self.has_god("scorn") > 0 {
            list.extend(["clot", "ruin cookies", "clot", "ruin cookies"]);
        }
        if me.wrath && self.rng.next_f64() < 0.3 {
            list.extend(["blood frenzy", "chain cookie", "cookie storm"]);
        } else if self.rng.next_f64() < 0.03 && self.cookies_earned >= 100_000.0 {
            list.extend(["chain cookie", "cookie storm"]);
        }
        if self.rng.next_f64() < 0.05 && self.season == "fools" {
            list.push("everything must go");
        }
        if self.rng.next_f64() < 0.1
            && (self.rng.next_f64() < 0.05 || self.has_buff("Dragonflight").is_none())
        {
            list.push("click frenzy");
        }
        if me.wrath && self.rng.next_f64() < 0.1 {
            list.push("cursed finger");
        }
        if self.buildings_owned >= 10 && self.rng.next_f64() < 0.25 {
            list.push("building special");
        }
        if self.can_lumps() && self.rng.next_f64() < 0.0005 {
            list.push("free sugar lump");
        }
        if (!me.wrath && self.rng.next_f64() < 0.15) || self.rng.next_f64() < 0.05 {
            if self.rng.next_f64() < self.aura_mult("Reaper of Fields") {
                list.push("dragon harvest");
            }
            if self.rng.next_f64() < self.aura_mult("Dragonflight") {
                list.push("dragonflight");
            }
        }
        if !self.golden_last.is_empty() && self.rng.next_f64() < 0.8 {
            if let Some(idx) = list.iter().position(|&c| c == self.golden_last) {
                if list.len() > 1 {
                    list.remove(idx);
                }
            }
        }
        if self.rng.next_f64() < 0.0001 {
            list.push("blab");
        }
        let mut choice = list[(self.rng.next_f64() * list.len() as f64).floor() as usize % list.len()]
            .to_string();
        if self.golden_chain > 0 {
            choice = "chain cookie".to_string();
        }
        if !me.force.is_empty() {
            self.golden_chain = 0;
            choice = me.force.clone();
        }
        if choice != "chain cookie" {
            self.golden_chain = 0;
        }
        self.golden_last = choice.clone();

        // Duration modifier
        let mut eff_dur = 1.0;
        if self.has("Get lucky") {
            eff_dur *= 2.0;
        }
        if self.has("Lasting fortune") {
            eff_dur *= 1.1;
        }
        if self.has("Lucky digit") {
            eff_dur *= 1.01;
        }
        if self.has("Lucky number") {
            eff_dur *= 1.01;
        }
        if self.has("Green yeast digestives") {
            eff_dur *= 1.01;
        }
        if self.has("Lucky payout") {
            eff_dur *= 1.01;
        }
        eff_dur *= 1.0 + self.aura_mult("Epoch Manipulator") * 0.05;
        eff_dur *= if !me.wrath {
            self.eff("goldenCookieEffDur")
        } else {
            self.eff("wrathCookieEffDur")
        };
        match self.has_god("decadence") {
            1 => eff_dur *= 1.07,
            2 => eff_dur *= 1.05,
            3 => eff_dur *= 1.02,
            _ => {}
        }

        // Gain multiplier
        let mut mult = 1.0;
        if me.wrath {
            mult *= 1.0 + self.aura_mult("Unholy Dominion") * 0.1;
        } else {
            mult *= 1.0 + self.aura_mult("Ancestral Metamorphosis") * 0.1;
        }
        if self.has("Green yeast digestives") {
            mult *= 1.01;
        }
        if self.has("Dragon fang") {
            mult *= 1.03;
        }
        mult *= if !me.wrath {
            self.eff("goldenCookieGain")
        } else {
            self.eff("wrathCookieGain")
        };

        let mut popup = String::new();
        let mut buff_key: Option<String> = None;

        if choice == "building special" {
            let eligible: Vec<usize> = self
                .buildings
                .iter()
                .filter(|b| b.amount >= 10)
                .map(|b| b.id)
                .collect();
            if eligible.is_empty() {
                choice = "frenzy".to_string();
            } else {
                let bid = eligible[(self.rng.next_f64() * eligible.len() as f64).floor() as usize
                    % eligible.len()];
                let pow = self.buildings[bid].amount as f64 / 10.0 + 1.0;
                let time = (30.0 * eff_dur).ceil();
                if me.wrath && self.rng.next_f64() < 0.3 {
                    buff_key = self.gain_buff("building debuff", time, pow, bid as f64, 0.0);
                } else {
                    buff_key = self.gain_buff("building buff", time, pow, bid as f64, 0.0);
                }
            }
        }

        match choice.as_str() {
            "free sugar lump" => {
                self.gain_lumps(1.0);
                popup = self.loc.t("Sweet!<br><small>Found 1 sugar lump!</small>");
            }
            "frenzy" => {
                buff_key = self.gain_buff("frenzy", (77.0 * eff_dur).ceil(), 7.0, 0.0, 0.0);
            }
            "dragon harvest" => {
                buff_key = self.gain_buff("dragon harvest", (60.0 * eff_dur).ceil(), 15.0, 0.0, 0.0);
            }
            "everything must go" => {
                buff_key = self.gain_buff("everything must go", (8.0 * eff_dur).ceil(), 5.0, 0.0, 0.0);
            }
            "multiply cookies" => {
                let moni = mult * (self.cookies * 0.15).min(self.cookies_ps * 60.0 * 15.0) + 13.0;
                self.earn(moni);
                let s = beautify(moni, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", moni, &s);
                popup = format!("{}<br><small>+{pl}!</small>", self.loc.t("Lucky!"));
            }
            "ruin cookies" => {
                let moni = ((self.cookies * 0.05).min(self.cookies_ps * 60.0 * 10.0) + 13.0)
                    .min(self.cookies);
                self.spend(moni);
                let s = beautify(moni, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", moni, &s);
                popup = format!("{}<br><small>Lost {pl}!</small>", self.loc.t("Ruin!"));
            }
            "blood frenzy" => {
                buff_key = self.gain_buff("blood frenzy", (6.0 * eff_dur).ceil(), 666.0, 0.0, 0.0);
            }
            "clot" => {
                buff_key = self.gain_buff("clot", (66.0 * eff_dur).ceil(), 0.5, 0.0, 0.0);
            }
            "cursed finger" => {
                let dur = (10.0 * eff_dur).ceil();
                let pow = self.cookies_ps * dur;
                buff_key = self.gain_buff("cursed finger", dur, pow, 0.0, 0.0);
            }
            "click frenzy" => {
                buff_key = self.gain_buff("click frenzy", (13.0 * eff_dur).ceil(), 777.0, 0.0, 0.0);
            }
            "dragonflight" => {
                buff_key = self.gain_buff("dragonflight", (10.0 * eff_dur).ceil(), 1111.0, 0.0, 0.0);
                if self.rng.next_f64() < 0.8 {
                    self.kill_buff("Click frenzy");
                }
            }
            "chain cookie" => {
                if self.golden_chain == 0 {
                    self.golden_total_from_chain = 0.0;
                }
                self.golden_chain += 1;
                let digit = if me.wrath { 6.0 } else { 7.0 };
                if self.golden_chain == 1 && self.cookies > 0.0 {
                    let skip = (self.cookies.log10().ceil() - 10.0).max(0.0) as u32;
                    self.golden_chain += skip;
                }
                let max_payout = (self.cookies_ps * 60.0 * 60.0 * 6.0).min(self.cookies * 0.5) * mult;
                let raw = ((1.0 / 9.0) * 10.0_f64.powi(self.golden_chain as i32) * digit * mult).floor();
                let moni = raw.min(max_payout).max(digit);
                let next_raw =
                    ((1.0 / 9.0) * 10.0_f64.powi((self.golden_chain + 1) as i32) * digit * mult).floor();
                let next_moni = next_raw.min(max_payout).max(digit);
                self.golden_total_from_chain += moni;
                let s = beautify(moni, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", moni, &s);
                if self.rng.next_f64() < 0.01 || next_moni >= max_payout {
                    let tot = beautify(self.golden_total_from_chain, 0, self.prefs.format);
                    let tpl = self.loc.plural("%1 cookie", self.golden_total_from_chain, &tot);
                    self.golden_chain = 0;
                    popup = format!(
                        "Cookie chain<br><small>+{pl}!<br>Cookie chain over. You made {tpl}.</small>"
                    );
                } else {
                    popup = format!("Cookie chain<br><small>+{pl}!</small>");
                }
                self.earn(moni);
            }
            "cookie storm" => {
                buff_key = self.gain_buff("cookie storm", (7.0 * eff_dur).ceil(), 7.0, 0.0, 0.0);
            }
            "cookie storm drop" => {
                let r1 = (self.rng.next_f64() * 7.0 + 1.0).floor();
                let r2 = (self.rng.next_f64() * 7.0 + 1.0).floor();
                let moni = (mult * (self.cookies_ps * 60.0 * r1)).max(r2);
                self.earn(moni);
                let s = beautify(moni, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", moni, &s);
                popup = format!("<div style=\"font-size:75%;\">+{pl}!</div>");
            }
            "blab" => {
                let idx = (self.rng.next_f64() * BLAB_MESSAGES.len() as f64).floor() as usize
                    % BLAB_MESSAGES.len();
                popup = BLAB_MESSAGES[idx].to_string();
            }
            _ => {}
        }

        if popup.is_empty() {
            if let Some(ref bk) = buff_key {
                if let Some(b) = self.buffs.get(bk) {
                    popup = format!("{}<div style=\"font-size:65%;\">{}</div>", b.dname, b.desc);
                }
            }
        }
        if !popup.is_empty() {
            self.popup(&popup, me.x + 48.0, me.y);
        }

        self.drop_egg(0.9);

        if choice == "cookie storm drop" {
            let n = (self.rng.next_f64() * 7.0).floor() as u8 + 1;
            let snd = if self.prefs.cookiesound {
                format!("snd/clickb{n}.mp3")
            } else {
                format!("snd/click{n}.mp3")
            };
            self.play_sound(&snd, 0.75);
        } else {
            self.play_sound("snd/shimmerClick.mp3", 1.0);
        }

        if me.spawn_lead {
            self.golden_time = 0.0;
            self.golden_spawned = false;
            self.golden_min_time = self.golden_time_mod(me.wrath, 5.0);
            self.golden_max_time = self.golden_time_mod(me.wrath, 15.0);
        }
        if !me.no_count {
            self.recalculate_gains = true;
        }
        true
    }
}
