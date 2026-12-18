//! Exact Cookie Clicker v2.053 Sugar Lumps system (`main.js:4376-4651`).

use crate::data::BUILDINGS;
use crate::format::beautify;
use crate::prng::SeedRng;
use crate::state::GameState;

pub const HOUR_MS: f64 = 1000.0 * 60.0 * 60.0;

fn random_floor(x: f64, rng: &mut SeedRng) -> usize {
    let base = x.floor();
    if rng.next_f64() < (x - base) {
        (base + 1.0) as usize
    } else {
        base as usize
    }
}

impl GameState {
    pub fn can_lumps(&self) -> bool {
        self.lumps_total > -1.0
            || (self.ascension_mode != 1
                && (self.cookies_earned + self.cookies_reset) >= 1_000_000_000.0)
    }

    pub fn compute_lump_times(&mut self) {
        let mut mature = HOUR_MS * 20.0;
        let mut ripe = HOUR_MS * 23.0;
        if self.has("Stevia Caelestis") {
            ripe -= HOUR_MS;
        }
        if self.has("Diabetica Daemonicus") {
            mature -= HOUR_MS;
        }
        if self.has("Ichor syrup") {
            mature -= 1000.0 * 60.0 * 7.0;
        }
        if self.has("Sugar aging process") {
            ripe -= 6000.0 * (self.buildings[1].amount.min(600) as f64);
        }
        if self.buildings_owned % 10 == 0 {
            match self.has_god("order") {
                1 => ripe -= HOUR_MS,
                2 => ripe -= (HOUR_MS / 3.0) * 2.0,
                3 => ripe -= HOUR_MS / 3.0,
                _ => {}
            }
        }
        let curve = 1.0 + self.aura_mult("Dragon's Curve") * 0.05;
        mature /= curve;
        ripe /= curve;
        let mut overripe = ripe + HOUR_MS;
        if self.has("Glucose-charged air") {
            mature /= 2000.0;
            ripe /= 2000.0;
            overripe /= 2000.0;
        }
        self.lump_mature_age = mature;
        self.lump_ripe_age = ripe;
        self.lump_overripe_age = overripe;
    }

    pub fn compute_lump_type(&mut self) {
        let seed = format!("{}/{}", self.seed, self.lump_t as i64);
        let mut rng = SeedRng::from_seed(&seed);
        let mut types: Vec<u8> = vec![0];
        let mut loop_n = 1.0;
        loop_n += self.aura_mult("Dragon's Curve");
        let iters = random_floor(loop_n, &mut rng);
        let bifurc_chance = if self.has("Sucralosia Inutilis") {
            0.15
        } else {
            0.1
        };
        for _ in 0..iters {
            if rng.next_f64() < bifurc_chance {
                types.push(1); // bifurcated
            }
            if rng.next_f64() < 3.0 / 1000.0 {
                types.push(2); // golden
            }
            if rng.next_f64() < 0.1 * self.elder_wrath as f64 {
                types.push(3); // meaty
            }
            if rng.next_f64() < 1.0 / 50.0 {
                types.push(4); // caramelized
            }
        }
        let pick = (rng.next_f64() * types.len() as f64).floor() as usize % types.len();
        self.lump_current_type = types[pick];
    }

    pub fn gain_lumps(&mut self, total: f64) {
        if self.lumps_total == -1.0 {
            self.lumps_total = 0.0;
            self.lumps = 0.0;
        }
        self.lumps += total;
        self.lumps_total += total;
        if self.lumps_total >= 7.0 {
            self.win("Dude, sweet");
        }
        if self.lumps_total >= 30.0 {
            self.win("Sugar rush");
        }
        if self.lumps_total >= 365.0 {
            self.win("Year's worth of cavities");
        }
    }

    pub fn harvest_lumps(&mut self, amount: f64, silent: bool) {
        if !self.can_lumps() {
            return;
        }
        self.lump_t = self.current_time_ms().floor();
        let mut total = amount;
        let t = self.lump_current_type;
        if t == 1 && self.has("Sucralosia Inutilis") && self.rng.next_f64() < 0.05 {
            total *= 2.0;
        } else if t == 1 {
            let mult = if self.rng.next_f64() < 0.5 { 1.0 } else { 2.0 };
            total *= mult;
        } else if t == 2 {
            let mult = (self.rng.next_f64() * 6.0).floor() + 2.0;
            total *= mult;
            self.gain_buff("sugar blessing", 24.0 * 60.0 * 60.0, 1.0, 0.0, 0.0);
            let bonus = (self.cookies_ps * 60.0 * 60.0 * 24.0).min(self.cookies);
            self.earn(bonus);
            let title = self.loc.t("Sugar blessing activated!");
            let desc = self
                .loc
                .t("Your cookies have been doubled.<br>+10% golden cookies for the next 24 hours.");
            self.notify(&title, &desc, [29, 16], 0.0);
        } else if t == 3 {
            let choices = [0.0, 0.0, 1.0, 2.0, 2.0];
            let idx = (self.rng.next_f64() * 5.0).floor() as usize % 5;
            total *= choices[idx];
        } else if t == 4 {
            let mult = (self.rng.next_f64() * 3.0).floor() + 1.0;
            total *= mult;
            self.lump_refill = 0.0;
            let title = self.loc.t("Sugar lump cooldowns cleared!");
            self.notify(&title, "", [29, 27], 0.0);
        }
        total = total.floor();
        self.gain_lumps(total);
        match t {
            1 => {
                self.win("Sugar sugar");
            }
            2 => {
                self.win("All-natural cane sugar");
            }
            3 => {
                self.win("Sweetmeats");
            }
            4 => {
                self.win("Maillard reaction");
            }
            _ => {}
        }
        if !silent {
            if total > 0.0 {
                let s = beautify(total, 0, self.prefs.format);
                let msg = self.loc.plural("%1 sugar lump", total, &s);
                self.popup(&format!("<small>+{msg}</small>"), self.mouse_x, self.mouse_y);
            } else {
                let msg = self.loc.t("Botched harvest!");
                self.popup(&format!("<small>{msg}</small>"), self.mouse_x, self.mouse_y);
            }
            let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        }
        self.compute_lump_times();
    }

    pub fn click_lump(&mut self) {
        if !self.can_lumps() {
            return;
        }
        let age = self.current_time_ms() - self.lump_t;
        if age < self.lump_mature_age {
            return;
        } else if age < self.lump_ripe_age {
            let amount = if self.rng.next_f64() < 0.5 { 0.0 } else { 1.0 };
            if amount != 0.0 {
                self.win("Hand-picked");
            }
            self.harvest_lumps(amount, false);
            self.compute_lump_type();
        } else if age < self.lump_overripe_age {
            self.harvest_lumps(1.0, false);
            self.compute_lump_type();
        }
    }

    pub fn load_lumps(&mut self) {
        self.compute_lump_times();
        if !self.can_lumps() {
            return;
        }
        let now = self.current_time_ms().floor();
        self.lump_t = self.lump_t.min(now);
        let age = (now - self.lump_t).max(0.0);
        let amount = (age / self.lump_overripe_age).floor();
        if amount >= 1.0 {
            self.harvest_lumps(1.0, true);
            self.lump_current_type = 0;
            if amount > 1.0 {
                self.harvest_lumps(amount - 1.0, true);
            }
            let s = beautify(amount, 0, self.prefs.format);
            let pl = self.loc.plural("%1 sugar lump", amount, &s);
            let msg = self
                .loc
                .fmt("You harvested <b>%1</b> while you were away.", &[&pl]);
            self.notify("", &msg, [29, 14], 0.0);
            self.lump_t = now - (age - amount * self.lump_overripe_age);
            self.compute_lump_type();
        }
    }

    pub fn do_lumps(&mut self) {
        if self.lump_refill > 0.0 {
            self.lump_refill -= 1.0;
        }
        if !self.can_lumps() {
            return;
        }
        let now = self.current_time_ms().floor();
        if self.lumps_total == -1.0 {
            self.lump_t = now;
            self.lumps_total = 0.0;
            self.lumps = 0.0;
            self.compute_lump_type();
            let title = self.loc.t("Sugar lumps!");
            let desc = self.loc.t(
                "Because you've baked a <b>billion cookies</b> in total, you are now attracting <b>sugar lumps</b>. They coalesce quietly near the top of your screen, under the Stats button.<br>You will be able to harvest them when they're ripe, after which you may spend them on all sorts of things!",
            );
            self.notify(&title, &desc, [23, 14], 0.0);
        }
        let age = now - self.lump_t;
        if age > self.lump_overripe_age {
            self.harvest_lumps(1.0, false);
            self.compute_lump_type();
        }
    }

    pub fn get_lump_refill_max(&self) -> f64 {
        self.fps * 60.0 * 15.0
    }

    pub fn get_lump_refill_remaining(&self) -> f64 {
        self.lump_refill
    }

    pub fn can_refill_lump(&self) -> bool {
        self.lump_refill <= 0.0
    }

    pub fn spend_lump_for_refill(&mut self, n: f64) -> bool {
        if self.lumps < n || !self.can_refill_lump() {
            return false;
        }
        self.lumps -= n;
        if !self.sesame {
            self.lump_refill = self.get_lump_refill_max();
        }
        self.recalculate_gains = true;
        true
    }

    pub fn level_up_building(&mut self, bid: usize, free: bool) -> bool {
        if bid >= self.buildings.len() {
            return false;
        }
        let cost = (self.buildings[bid].level + 1) as f64;
        if !free && self.lumps < cost {
            return false;
        }
        if !free {
            self.lumps -= cost;
        }
        self.buildings[bid].level += 1;
        if self.buildings[bid].level >= 10 {
            if let Some(aid) = BUILDINGS[bid].level10_achiev {
                self.win_id(aid as usize);
            }
        }
        if !free {
            self.play_sound("snd/upgrade.mp3", 0.6);
        }
        // Trigger minigame initialization if level just became 1
        if bid == 2 {
            self.garden_compute_boost_plot();
            self.garden_compute_effs();
        } else if bid == 7 {
            self.grimoire_compute_magic_m();
            if self.buildings[bid].level == 1 {
                self.grimoire.magic = self.grimoire.magic_m;
            }
        }
        self.recalculate_gains = true;
        self.refresh_building(bid);
        true
    }
}
