//! Exact Cookie Clicker v2.053 Grandmapocalypse & Wrinklers (`main.js:14202-14685`).

use crate::data::{HALLOWEEN_DROPS, UPGRADES};
use crate::format::beautify;
use crate::state::{upgrade_id_by_name, GameState};

impl GameState {
    pub fn get_wrinklers_max(&self) -> usize {
        let mut n: f64 = 10.0;
        if self.has("Elder spice") {
            n += 2.0;
        }
        n += (self.aura_mult("Dragon Guts") * 2.0).round();
        (n as usize).min(self.wrinklers.len())
    }

    pub fn play_wrinkler_squish_sound(&mut self) {
        let s = self.wrinkler_squish_sound;
        self.play_sound(&format!("snd/squish{s}.mp3"), 0.5);
        let inc = (self.rng.next_f64() * 1.5).floor() as u8 + 1;
        self.wrinkler_squish_sound += inc;
        if self.wrinkler_squish_sound > 4 {
            self.wrinkler_squish_sound -= 4;
        }
    }

    pub fn spawn_wrinkler(&mut self, slot: Option<usize>) -> Option<usize> {
        let max = self.get_wrinklers_max();
        let active = self.wrinklers.iter().filter(|w| w.phase > 0).count();
        let idx = match slot {
            Some(i) if i < self.wrinklers.len() => i,
            _ => {
                if self.elder_wrath == 0 || active >= max {
                    return None;
                }
                self.wrinklers
                    .iter()
                    .position(|w| w.phase == 0 && w.id < max)?
            }
        };
        let shiny = self.rng.next_f64() < 0.0001;
        let w = &mut self.wrinklers[idx];
        w.phase = 1;
        w.hp = self.wrinkler_hp;
        w.kind = if shiny { 1 } else { 0 };
        w.clicks = 0;
        Some(idx)
    }

    pub fn pop_random_wrinkler(&mut self) -> Option<usize> {
        let active: Vec<usize> = self
            .wrinklers
            .iter()
            .filter(|w| w.phase > 0 && w.hp > 0.0)
            .map(|w| w.id)
            .collect();
        if active.is_empty() {
            return None;
        }
        let pick = active[(self.rng.next_f64() * active.len() as f64).floor() as usize % active.len()];
        self.wrinklers[pick].hp = -10.0;
        Some(pick)
    }

    /// Pop all active wrinklers with full rewards (`Game.CollectWrinklers()`, `main.js:14285-14291`).
    pub fn pop_all_wrinklers(&mut self) {
        let active: Vec<usize> = self
            .wrinklers
            .iter()
            .filter(|w| w.phase > 0)
            .map(|w| w.id)
            .collect();
        for idx in active {
            self.explode_wrinkler(idx);
        }
    }

    pub fn click_wrinkler(&mut self, idx: usize) -> bool {
        if idx >= self.wrinklers.len() || self.wrinklers[idx].phase == 0 {
            return false;
        }
        self.play_wrinkler_squish_sound();
        self.wrinklers[idx].clicks += 1;
        let clicks = self.wrinklers[idx].clicks;
        if clicks >= 50 {
            self.win("Wrinkler poker");
        }
        self.wrinklers[idx].hurt = 1.0;
        self.wrinklers[idx].hp -= 0.75;
        if self.wrinklers[idx].hp <= 0.5 {
            self.explode_wrinkler(idx);
        }
        true
    }

    fn explode_wrinkler(&mut self, idx: usize) {
        self.play_wrinkler_squish_sound();
        let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
        self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        self.wrinklers_popped += 1;
        self.recalculate_gains = true;

        let kind = self.wrinklers[idx].kind;
        let mut sucked = self.wrinklers[idx].sucked;
        {
            let w = &mut self.wrinklers[idx];
            w.phase = 0;
            w.close = 0.0;
            w.hurt = 0.0;
            w.hp = 3.0;
            w.sucked = 0.0;
            w.kind = 0;
        }

        let mut to_suck = 1.1;
        if self.has("Sacrilegious corruption") {
            to_suck *= 1.05;
        }
        sucked *= 1.0 + self.aura_mult("Dragon Guts") * 0.2;
        if kind == 1 {
            to_suck *= 3.0;
        }
        sucked *= to_suck;
        if self.has("Wrinklerspawn") {
            sucked *= 1.05;
        }
        match self.has_god("scorn") {
            1 => sucked *= 1.15,
            2 => sucked *= 1.1,
            3 => sucked *= 1.05,
            _ => {}
        }

        if sucked > 0.5 {
            let s = beautify(sucked, 0, self.prefs.format);
            let pl = self.loc.plural("%1 cookie", sucked, &s);
            let title = if kind == 1 {
                self.loc.t("Exploded a shiny wrinkler")
            } else {
                self.loc.t("Exploded a wrinkler")
            };
            let desc = self.loc.fmt("Found <b>%1</b>!", &[&pl]);
            self.notify(&title, &desc, [19, 8], 6.0);
            self.popup(
                &format!("<div style=\"font-size:80%;\">+{pl}!</div>"),
                self.mouse_x,
                self.mouse_y,
            );

            if self.season == "halloween" {
                let mut fail = if self.has_achiev("Spooky cookies") {
                    0.8
                } else {
                    0.95
                };
                if self.has("Starterror") {
                    fail *= 0.9;
                }
                fail *= 1.0 / self.drop_rate_mult();
                match self.has_god("seasons") {
                    1 => fail *= 0.9,
                    2 => fail *= 0.95,
                    3 => fail *= 0.97,
                    _ => {}
                }
                if kind == 1 {
                    fail *= 0.9;
                }
                if self.rng.next_f64() > fail {
                    let i = (self.rng.next_f64() * HALLOWEEN_DROPS.len() as f64).floor() as usize
                        % HALLOWEEN_DROPS.len();
                    let cookie = HALLOWEEN_DROPS[i];
                    if !self.has_unlocked(cookie) && !self.has(cookie) {
                        self.unlock(cookie);
                        let icon = upgrade_id_by_name(cookie)
                            .map(|id| UPGRADES[id].icon)
                            .unwrap_or([13, 8]);
                        let msg = self.loc.fmt("You also found <b>%1</b>!", &[cookie]);
                        self.notify(cookie, &msg, icon, 0.0);
                    }
                }
            }
            self.drop_egg(0.98);
        }
        if kind == 1 {
            self.win("Last Chance to See");
        }
        self.earn(sucked);
    }

    pub fn update_grandmapocalypse(&mut self) {
        if self.has("Elder Covenant") || self.buildings[1].amount == 0 {
            self.elder_wrath = 0;
        } else if self.pledge_t > 0.0 {
            self.pledge_t -= 1.0;
            if self.pledge_t <= 0.0 {
                self.pledge_t = 0.0;
                self.lock("Elder Pledge");
                self.unlock("Elder Pledge");
                self.elder_wrath = 1;
            }
        } else {
            if self.has("One mind") && self.elder_wrath == 0 {
                self.elder_wrath = 1;
            }
            let target_wrath = self.has("One mind") as u8
                + self.has("Communal brainsweep") as u8
                + self.has("Elder Pact") as u8;
            if self.rng.next_f64() < 0.001 && self.elder_wrath < target_wrath {
                self.elder_wrath += 1;
            }
            if self.has("Elder Pact") && !self.has_unlocked("Elder Pledge") {
                self.lock("Elder Pledge");
                self.unlock("Elder Pledge");
            }
        }
        self.elder_wrath_d += ((self.elder_wrath as f64 + 1.0) - self.elder_wrath_d) * 0.001;
        if self.elder_wrath != self.elder_wrath_old {
            self.store_to_refresh = true;
        }
        self.elder_wrath_old = self.elder_wrath;
        self.update_wrinklers();
    }

    pub fn update_wrinklers(&mut self) {
        let max = self.get_wrinklers_max();
        let active = self.wrinklers.iter().filter(|w| w.phase > 0).count();

        let mut base_chance = 0.00001 * self.elder_wrath as f64;
        base_chance *= self.eff("wrinklerSpawn");
        if self.has("Unholy bait") {
            base_chance *= 5.0;
        }
        match self.has_god("scorn") {
            1 => base_chance *= 2.5,
            2 => base_chance *= 2.0,
            3 => base_chance *= 1.5,
            _ => {}
        }
        if self.has("Wrinkler doormat") {
            base_chance = 0.1;
        }

        let mut to_explode = Vec::new();
        let mut spawned_count = active;
        let fps = self.fps;
        let cps_sucked_frame = (self.cookies_ps / fps) * self.cps_sucked;
        let whp = self.wrinkler_hp;

        for i in 0..self.wrinklers.len() {
            if self.wrinklers[i].phase == 0
                && self.elder_wrath > 0
                && spawned_count < max
                && i < max
                && self.rng.next_f64() < base_chance
            {
                let shiny = self.rng.next_f64() < 0.0001;
                let w = &mut self.wrinklers[i];
                w.phase = 1;
                w.hp = whp;
                w.kind = if shiny { 1 } else { 0 };
                w.clicks = 0;
                spawned_count += 1;
            }
            let w = &mut self.wrinklers[i];
            if w.phase > 0 {
                if w.close < 1.0 {
                    w.close = (w.close + (1.0 / fps) / 10.0).min(1.0);
                }
                if i >= max {
                    w.hp = 0.0;
                }
                if w.close >= 1.0 && w.phase == 1 {
                    w.phase = 2;
                    self.recalculate_gains = true;
                }
                if w.phase == 2 {
                    w.sucked += cps_sucked_frame;
                }
                let max_hp = if w.kind == 1 { whp * 3.0 } else { whp };
                if w.hp < max_hp && w.hp > 0.5 {
                    w.hp = (w.hp + 0.04).min(max_hp);
                }
                if w.hurt > 0.0 {
                    w.hurt = (w.hurt - 5.0 / fps).max(0.0);
                }
                if w.hp <= 0.5 {
                    to_explode.push(i);
                }
            } else {
                w.close = 0.0;
            }
        }
        for idx in to_explode {
            self.explode_wrinkler(idx);
        }
    }
}
