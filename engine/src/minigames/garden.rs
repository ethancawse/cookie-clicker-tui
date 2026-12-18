//! Complete Cookie Clicker v2.053 Garden minigame (Farm, building 2) (`minigameGarden.js`).

use std::collections::HashMap;

use crate::data::{GARDEN_PLANTS, GARDEN_SOILS};
use crate::format::{beautify, say_time, shorten_number};
use crate::prng::SeedRng;
use crate::state::GameState;

pub const GARDEN_PLOT_LIMITS: [[usize; 4]; 9] = [
    [2, 2, 4, 4],
    [2, 2, 5, 4],
    [2, 2, 5, 5],
    [1, 2, 5, 5],
    [1, 1, 5, 5],
    [1, 1, 6, 5],
    [1, 1, 6, 6],
    [0, 1, 6, 6],
    [0, 0, 6, 6],
];

fn random_floor(x: f64, rng: &mut SeedRng) -> i32 {
    let base = x.floor();
    if rng.next_f64() < (x - base) {
        (base + 1.0) as i32
    } else {
        base as i32
    }
}

fn plant_id_by_key(key: &str) -> Option<usize> {
    GARDEN_PLANTS.iter().position(|p| p.key == key)
}

/// Exact port of `M.getMuts(neighs, neighsM)` (`minigameGarden.js:636-694`).
pub fn garden_get_muts(
    neighs: &HashMap<&'static str, u32>,
    neighs_m: &HashMap<&'static str, u32>,
) -> Vec<(&'static str, f64)> {
    let n = |k: &str| *neighs.get(k).unwrap_or(&0);
    let m = |k: &str| *neighs_m.get(k).unwrap_or(&0);
    let mut muts = Vec::new();

    if m("bakerWheat") >= 2 {
        muts.extend([
            ("bakerWheat", 0.2),
            ("thumbcorn", 0.05),
            ("bakeberry", 0.001),
        ]);
    }
    if m("bakerWheat") >= 1 && m("thumbcorn") >= 1 {
        muts.push(("cronerice", 0.01));
    }
    if m("thumbcorn") >= 2 {
        muts.extend([("thumbcorn", 0.1), ("bakerWheat", 0.05)]);
    }
    if m("cronerice") >= 1 && m("thumbcorn") >= 1 {
        muts.push(("gildmillet", 0.03));
    }
    if m("cronerice") >= 2 {
        muts.push(("thumbcorn", 0.02));
    }
    if m("bakerWheat") >= 1 && m("gildmillet") >= 1 {
        muts.extend([("clover", 0.03), ("goldenClover", 0.0007)]);
    }
    if m("clover") >= 1 && m("gildmillet") >= 1 {
        muts.push(("shimmerlily", 0.02));
    }
    if m("clover") >= 2 && n("clover") < 5 {
        muts.extend([("clover", 0.007), ("goldenClover", 0.0001)]);
    }
    if m("clover") >= 4 {
        muts.push(("goldenClover", 0.0007));
    }
    if m("shimmerlily") >= 1 && m("cronerice") >= 1 {
        muts.push(("elderwort", 0.01));
    }
    if m("wrinklegill") >= 1 && m("cronerice") >= 1 {
        muts.push(("elderwort", 0.002));
    }
    if m("bakerWheat") >= 1 && n("brownMold") >= 1 {
        muts.push(("chocoroot", 0.1));
    }
    if m("chocoroot") >= 1 && n("whiteMildew") >= 1 {
        muts.push(("whiteChocoroot", 0.1));
    }
    if m("whiteMildew") >= 1 && n("brownMold") <= 1 {
        muts.push(("brownMold", 0.5));
    }
    if m("brownMold") >= 1 && n("whiteMildew") <= 1 {
        muts.push(("whiteMildew", 0.5));
    }
    if m("meddleweed") >= 1 && n("meddleweed") <= 3 {
        muts.push(("meddleweed", 0.15));
    }
    if m("shimmerlily") >= 1 && m("whiteChocoroot") >= 1 {
        muts.push(("whiskerbloom", 0.01));
    }
    if m("shimmerlily") >= 1 && m("whiskerbloom") >= 1 {
        muts.push(("chimerose", 0.05));
    }
    if m("chimerose") >= 2 {
        muts.push(("chimerose", 0.005));
    }
    if m("whiskerbloom") >= 2 {
        muts.push(("nursetulip", 0.05));
    }
    if m("chocoroot") >= 1 && m("keenmoss") >= 1 {
        muts.push(("drowsyfern", 0.005));
    }
    if (m("cronerice") >= 1 && m("keenmoss") >= 1) || (m("cronerice") >= 1 && m("whiteMildew") >= 1)
    {
        muts.push(("wardlichen", 0.005));
    }
    if m("wardlichen") >= 1 && n("wardlichen") < 2 {
        muts.push(("wardlichen", 0.05));
    }
    if m("greenRot") >= 1 && m("brownMold") >= 1 {
        muts.push(("keenmoss", 0.1));
    }
    if m("keenmoss") >= 1 && n("keenmoss") < 2 {
        muts.push(("keenmoss", 0.05));
    }
    if m("chocoroot") >= 1 && m("bakeberry") >= 1 {
        muts.push(("queenbeet", 0.01));
    }
    if m("queenbeet") >= 8 {
        muts.push(("queenbeetLump", 0.001));
    }
    if m("queenbeet") >= 2 {
        muts.push(("duketater", 0.001));
    }
    if m("crumbspore") >= 1 && n("crumbspore") <= 1 {
        muts.push(("crumbspore", 0.07));
    }
    if m("crumbspore") >= 1 && m("thumbcorn") >= 1 {
        muts.push(("glovemorel", 0.02));
    }
    if m("crumbspore") >= 1 && m("shimmerlily") >= 1 {
        muts.push(("cheapcap", 0.04));
    }
    if m("doughshroom") >= 1 && m("greenRot") >= 1 {
        muts.push(("foolBolete", 0.04));
    }
    if m("crumbspore") >= 2 {
        muts.push(("doughshroom", 0.005));
    }
    if m("doughshroom") >= 1 && n("doughshroom") <= 1 {
        muts.push(("doughshroom", 0.07));
    }
    if m("doughshroom") >= 2 {
        muts.push(("crumbspore", 0.005));
    }
    if m("crumbspore") >= 1 && m("brownMold") >= 1 {
        muts.push(("wrinklegill", 0.06));
    }
    if m("whiteMildew") >= 1 && m("clover") >= 1 {
        muts.push(("greenRot", 0.05));
    }
    if m("wrinklegill") >= 1 && m("elderwort") >= 1 {
        muts.push(("shriekbulb", 0.001));
    }
    if m("elderwort") >= 5 {
        muts.push(("shriekbulb", 0.001));
    }
    if n("duketater") >= 3 {
        muts.push(("shriekbulb", 0.005));
    }
    if n("doughshroom") >= 4 {
        muts.push(("shriekbulb", 0.002));
    }
    if m("queenbeet") >= 5 {
        muts.push(("shriekbulb", 0.001));
    }
    if n("shriekbulb") >= 1 && n("shriekbulb") < 2 {
        muts.push(("shriekbulb", 0.005));
    }
    if m("bakerWheat") >= 1 && m("whiteChocoroot") >= 1 {
        muts.push(("tidygrass", 0.002));
    }
    if m("tidygrass") >= 3 && m("elderwort") >= 3 {
        muts.push(("everdaisy", 0.002));
    }
    if m("elderwort") >= 1 && m("crumbspore") >= 1 {
        muts.push(("ichorpuff", 0.002));
    }

    muts
}

impl GameState {
    pub fn garden_is_tile_unlocked(&self, x: usize, y: usize) -> bool {
        let lvl = self.buildings[2]
            .level
            .clamp(1, GARDEN_PLOT_LIMITS.len() as u32) as usize
            - 1;
        let lim = GARDEN_PLOT_LIMITS[lvl];
        x >= lim[0] && x < lim[2] && y >= lim[1] && y < lim[3]
    }

    pub fn garden_get_tile(&self, x: isize, y: isize) -> [i32; 2] {
        if !(0..6).contains(&x) || !(0..6).contains(&y) {
            return [0, 0];
        }
        let ux = x as usize;
        let uy = y as usize;
        if !self.garden_is_tile_unlocked(ux, uy) {
            return [0, 0];
        }
        self.garden.plot[uy][ux]
    }

    pub fn garden_plant_mature(&self, plant_id: usize) -> f64 {
        let mult = if self.has_achiev("Seedless to nay") {
            0.95
        } else {
            1.0
        };
        GARDEN_PLANTS[plant_id].mature * mult
    }

    pub fn garden_get_cost(&self, plant_id: usize) -> f64 {
        if self.has("Turbo-charged soil") {
            return 0.0;
        }
        let p = &GARDEN_PLANTS[plant_id];
        let base = p.cost_m.max(self.cookies_ps * p.cost * 60.0);
        base * if self.has_achiev("Seedless to nay") {
            0.95
        } else {
            1.0
        }
    }

    pub fn garden_can_plant(&self, plant_id: usize) -> bool {
        self.cookies >= self.garden_get_cost(plant_id)
    }

    pub fn garden_compute_step_t(&mut self) {
        if self.has("Turbo-charged soil") {
            self.garden.step_t = 1.0;
        } else {
            let soil = self.garden.soil.min(GARDEN_SOILS.len() - 1);
            self.garden.step_t = GARDEN_SOILS[soil].tick * 60.0;
        }
    }

    pub fn garden_get_unlocked_n(&mut self) -> u32 {
        let n = self.garden.unlocked_seeds.iter().filter(|&&u| u).count() as u32;
        self.garden.plants_unlocked_n = n;
        if n as usize >= GARDEN_PLANTS.len() {
            self.win("Keeper of the conservatory");
        }
        n
    }

    pub fn garden_unlock_seed(&mut self, plant_id: usize) -> bool {
        if plant_id >= GARDEN_PLANTS.len() || self.garden.unlocked_seeds[plant_id] {
            return false;
        }
        self.garden.unlocked_seeds[plant_id] = true;
        self.garden_get_unlocked_n();
        true
    }

    pub fn garden_drop_upgrade(&mut self, upgrade: &str, rate: f64) {
        let seedless = if self.has_achiev("Seedless to nay") {
            1.05
        } else {
            1.0
        };
        if !self.has(upgrade) && self.rng.next_f64() <= rate * self.drop_rate_mult() * seedless {
            self.unlock(upgrade);
        }
    }

    fn garden_on_harvest(&mut self, plant_id: usize, age: i32) {
        let mature = self.garden_plant_mature(plant_id);
        if (age as f64) < mature {
            return;
        }
        match GARDEN_PLANTS[plant_id].key {
            "bakerWheat" => self.garden_drop_upgrade("Wheat slims", 0.001),
            "elderwort" => self.garden_drop_upgrade("Elderwort biscuits", 0.01),
            "bakeberry" => {
                let moni = (self.cookies * 0.03).min(self.cookies_ps * 60.0 * 30.0);
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Bakeberry)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
                self.garden_drop_upgrade("Bakeberry cookies", 0.015);
            }
            "chocoroot" => {
                let moni = (self.cookies * 0.03).min(self.cookies_ps * 60.0 * 3.0);
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Chocoroot)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
            }
            "whiteChocoroot" => {
                let moni = (self.cookies * 0.03).min(self.cookies_ps * 60.0 * 3.0);
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(White chocoroot)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
            }
            "drowsyfern" => self.garden_drop_upgrade("Fern tea", 0.01),
            "queenbeet" => {
                let moni = (self.cookies * 0.04).min(self.cookies_ps * 60.0 * 60.0);
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Queenbeet)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
            }
            "queenbeetLump" => {
                self.gain_lumps(1.0);
                self.popup(
                    "(Juicy queenbeet)<br>Sweet!<div style=\"font-size:65%;\">Found 1 sugar lump!</div>",
                    self.mouse_x,
                    self.mouse_y,
                );
            }
            "duketater" => {
                let moni = (self.cookies * 0.08).min(self.cookies_ps * 60.0 * 60.0 * 2.0);
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Duketater)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
                self.garden_drop_upgrade("Duketater cookies", 0.005);
            }
            "greenRot" => self.garden_drop_upgrade("Green yeast digestives", 0.005),
            "ichorpuff" => self.garden_drop_upgrade("Ichor syrup", 0.005),
            _ => {}
        }
    }

    fn garden_on_kill(&mut self, plant_id: usize, x: usize, y: usize, age: i32) {
        if GARDEN_PLANTS[plant_id].key == "meddleweed"
            && self.rng.next_f64() < 0.2 * (age as f64 / 100.0)
        {
            let key = if self.rng.next_f64() < 0.5 {
                "brownMold"
            } else {
                "crumbspore"
            };
            if let Some(pid) = plant_id_by_key(key) {
                self.garden.plot[y][x] = [(pid + 1) as i32, 0];
            }
        }
    }

    fn garden_on_die(&mut self, plant_id: usize) {
        match GARDEN_PLANTS[plant_id].key {
            "crumbspore" => {
                let moni = (self.cookies * 0.01).min(self.cookies_ps * 60.0) * self.rng.next_f64();
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Crumbspore)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
            }
            "doughshroom" => {
                let moni = (self.cookies * 0.03).min(self.cookies_ps * 60.0 * 5.0) * self.rng.next_f64();
                if moni != 0.0 {
                    self.earn(moni);
                    let s = beautify(moni, 0, self.prefs.format);
                    self.popup(&format!("(Doughshroom)<br>+{s} cookies!"), self.mouse_x, self.mouse_y);
                }
            }
            _ => {}
        }
    }

    pub fn garden_harvest(&mut self, x: usize, y: usize) -> bool {
        if x >= 6 || y >= 6 {
            return false;
        }
        let tile = self.garden.plot[y][x];
        if tile[0] < 1 {
            return false;
        }
        let pid = (tile[0] - 1) as usize;
        let age = tile[1];
        self.garden.to_compute = true;
        self.garden_on_harvest(pid, age);
        let mature = self.garden_plant_mature(pid);
        if (age as f64) >= mature {
            if self.garden_unlock_seed(pid) {
                let name = GARDEN_PLANTS[pid].name;
                self.popup(
                    &format!("({name})<br>Unlocked {name} seed."),
                    self.mouse_x,
                    self.mouse_y,
                );
            }
            self.garden.harvests += 1;
            self.garden.harvests_total += 1;
            if self.garden.harvests_total >= 100 {
                self.win("Botany enthusiast");
            }
            if self.garden.harvests_total >= 1000 {
                self.win("Green, aching thumb");
            }
        }
        self.garden.plot[y][x] = [0, 0];
        self.garden_on_kill(pid, x, y, age);
        self.garden.to_rebuild = true;
        true
    }

    pub fn garden_harvest_all(
        &mut self,
        only_type: Option<usize>,
        only_mature: bool,
        only_mortal: bool,
    ) -> u32 {
        let mut harvested = 0u32;
        for _ in 0..2 {
            for y in 0..6 {
                for x in 0..6 {
                    let tile = self.garden.plot[y][x];
                    if tile[0] >= 1 {
                        let pid = (tile[0] - 1) as usize;
                        let p = &GARDEN_PLANTS[pid];
                        if let Some(t) = only_type {
                            if pid != t {
                                continue;
                            }
                        }
                        if only_mortal && p.immortal {
                            continue;
                        }
                        if only_mature && (tile[1] as f64) < self.garden_plant_mature(pid) {
                            continue;
                        }
                        if self.garden_harvest(x, y) {
                            harvested += 1;
                        }
                    }
                }
            }
        }
        if harvested > 0 {
            self.play_sound("snd/harvest1.mp3", 1.0);
        }
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        harvested
    }

    fn garden_check_full_plot_achiev(&mut self) {
        let planted = self.garden.plot.iter().flatten().filter(|t| t[0] > 0).count();
        if planted >= 36 {
            self.win("In the garden of Eden (baby)");
        }
    }

    pub fn garden_click_tile(&mut self, x: usize, y: usize, keep_seed: bool) -> bool {
        if x >= 6 || y >= 6 || !self.garden_is_tile_unlocked(x, y) {
            return false;
        }
        let harvested = self.garden_harvest(x, y);
        let outcome = if harvested {
            let n = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/harvest{n}.mp3"), 1.0);
            false
        } else {
            let sel = self.garden.seed_selected;
            if sel >= 0 && (sel as usize) < GARDEN_PLANTS.len() {
                let pid = sel as usize;
                if (GARDEN_PLANTS[pid].plantable || self.sesame) && self.garden_can_plant(pid) {
                    let cost = self.garden_get_cost(pid);
                    self.spend(cost);
                    self.garden.plot[y][x] = [(pid + 1) as i32, 0];
                    self.garden.to_rebuild = true;
                    let n = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
                    self.play_sound(&format!("snd/tillb{n}.mp3"), 1.0);
                    self.garden_check_full_plot_achiev();
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        if outcome && !keep_seed {
            self.garden.seed_selected = -1;
        }
        harvested || outcome
    }

    pub fn garden_toggle_freeze(&mut self) {
        self.play_sound("snd/toneTick.mp3", 1.0);
        self.garden.freeze = !self.garden.freeze;
        if self.garden.freeze {
            self.play_sound("snd/freezeGarden.mp3", 1.0);
            for y in 0..6 {
                for x in 0..6 {
                    let tile = self.garden.plot[y][x];
                    if tile[0] > 0 {
                        let pid = (tile[0] - 1) as usize;
                        if GARDEN_PLANTS[pid].key == "cheapcap" && self.rng.next_f64() < 0.15 {
                            self.garden.plot[y][x] = [0, 0];
                            self.garden_on_kill(pid, x, y, tile[1]);
                        }
                    }
                }
            }
        }
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
    }

    pub fn garden_switch_soil(&mut self, soil_id: usize) -> bool {
        if soil_id >= GARDEN_SOILS.len() {
            return false;
        }
        let now = self.current_time_ms();
        if self.garden.freeze
            || self.garden.soil == soil_id
            || self.garden.next_soil > now
            || self.buildings[2].amount < GARDEN_SOILS[soil_id].req
        {
            return false;
        }
        self.play_sound("snd/toneTick.mp3", 1.0);
        let cd = if self.has("Turbo-charged soil") {
            1.0
        } else {
            1000.0 * 60.0 * 10.0
        };
        self.garden.next_soil = now + cd;
        self.garden.soil = soil_id;
        self.garden_compute_step_t();
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        true
    }

    pub fn garden_convert(&mut self) -> bool {
        if (self.garden.plants_unlocked_n as usize) < GARDEN_PLANTS.len() {
            return false;
        }
        self.garden_harvest_all(None, false, false);
        self.garden.unlocked_seeds = [false; 34];
        self.garden.unlocked_seeds[0] = true;
        self.garden_get_unlocked_n();
        self.gain_lumps(10.0);
        self.notify(
            "Sacrifice!",
            "You've sacrificed your garden to the sugar hornets, destroying your crops and your knowledge of seeds.<br>In the remains, you find <b>10 sugar lumps</b>.",
            [29, 14],
            12.0,
        );
        self.garden.seed_selected = -1;
        self.win("Seedless to nay");
        self.garden.convert_times += 1;
        self.play_sound("snd/spellFail.mp3", 0.75);
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        true
    }

    pub fn garden_refill_lump(&mut self) -> bool {
        if !self.spend_lump_for_refill(1.0) {
            return false;
        }
        let now = self.current_time_ms();
        self.garden.loops_mult = 3;
        self.garden.next_soil = now;
        self.garden.next_step = now;
        let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
        self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        true
    }

    /// Exact port of `M.logic()` (`minigameGarden.js:1848-1983`).
    pub fn garden_logic(&mut self) {
        let now = self.current_time_ms();
        if !self.garden.freeze {
            self.garden.next_step = self.garden.next_step.min(now + self.garden.step_t * 1000.0);
            if now >= self.garden.next_step {
                self.garden_compute_step_t();
                self.garden.next_step = now + self.garden.step_t * 1000.0;
                self.garden_compute_boost_plot();

                let weed_mult = GARDEN_SOILS[self.garden.soil.min(GARDEN_SOILS.len() - 1)].weed_mult;
                let dragon_boost = 1.0 + 0.05 * self.aura_mult("Supreme Intellect");
                let base_loops = if GARDEN_SOILS[self.garden.soil].key == "woodchips" {
                    3.0
                } else {
                    1.0
                };
                let loops = (random_floor(base_loops * dragon_boost, &mut self.rng).max(1) as u32)
                    * self.garden.loops_mult;
                self.garden.loops_mult = 1;

                let old_plot = self.garden.plot;
                let _ = old_plot;

                for y in 0..6 {
                    for x in 0..6 {
                        if !self.garden_is_tile_unlocked(x, y) {
                            continue;
                        }
                        let tile = self.garden.plot[y][x];
                        if tile[0] > 0 {
                            let pid = (tile[0] - 1) as usize;
                            let p = &GARDEN_PLANTS[pid];
                            let mature = self.garden_plant_mature(pid);
                            let boost_age = self.garden.plot_boost[y][x][0];
                            let tick_inc = random_floor(
                                (p.age_tick + p.age_tick_r * self.rng.next_f64())
                                    * boost_age
                                    * dragon_boost,
                                &mut self.rng,
                            );
                            let new_age = (tile[1] + tick_inc).max(0);
                            if p.immortal {
                                self.garden.plot[y][x][1] = new_age.min((mature as i32) + 1);
                            } else if new_age >= 100 {
                                self.garden.plot[y][x] = [0, 0];
                                self.garden_on_die(pid);
                                if GARDEN_SOILS[self.garden.soil].key == "pebbles"
                                    && self.rng.next_f64() < 0.35
                                    && self.garden_unlock_seed(pid)
                                {
                                    self.popup(
                                        &format!("Unlocked {} seed.", p.name),
                                        self.mouse_x,
                                        self.mouse_y,
                                    );
                                }
                            } else {
                                self.garden.plot[y][x][1] = new_age;
                                // Contamination check for non-immune plants
                                if !p.no_contam && !p.immortal {
                                    let contam_list = [
                                        ("meddleweed", 0.05, true),
                                        ("crumbspore", 0.03, false),
                                        ("doughshroom", 0.03, false),
                                    ];
                                    let mut cands = Vec::new();
                                    for &(ckey, crate_p, is_weed) in &contam_list {
                                        if self.rng.next_f64() < crate_p
                                            && (!is_weed || self.rng.next_f64() < weed_mult)
                                        {
                                            cands.push(ckey);
                                        }
                                    }
                                    if !cands.is_empty() {
                                        let contam = cands[(self.rng.next_f64() * cands.len() as f64)
                                            .floor() as usize
                                            % cands.len()];
                                        if contam != p.key {
                                            if let Some(cpid) = plant_id_by_key(contam) {
                                                let cp = &GARDEN_PLANTS[cpid];
                                                if (!cp.weed && !cp.fungus)
                                                    || self.rng.next_f64()
                                                        < self.garden.plot_boost[y][x][2]
                                                {
                                                    let dirs =
                                                        [(0isize, -1isize), (0, 1), (-1, 0), (1, 0)];
                                                    let mut has_mature_contam = false;
                                                    for (dx, dy) in dirs {
                                                        let nt = self.garden_get_tile(
                                                            x as isize + dx,
                                                            y as isize + dy,
                                                        );
                                                        if nt[0] > 0 {
                                                            let npid = (nt[0] - 1) as usize;
                                                            if GARDEN_PLANTS[npid].key == contam
                                                                && (nt[1] as f64)
                                                                    >= self
                                                                        .garden_plant_mature(npid)
                                                            {
                                                                has_mature_contam = true;
                                                                break;
                                                            }
                                                        }
                                                    }
                                                    if has_mature_contam {
                                                        self.garden.plot[y][x] =
                                                            [(cpid + 1) as i32, 0];
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            // Empty tile: spread / mutate across 8 neighbors
                            for l_idx in 0..loops {
                                let mut any = 0u32;
                                let mut neighs: HashMap<&'static str, u32> = HashMap::new();
                                let mut neighs_m: HashMap<&'static str, u32> = HashMap::new();
                                for dy in -1isize..=1 {
                                    for dx in -1isize..=1 {
                                        if dx == 0 && dy == 0 {
                                            continue;
                                        }
                                        let nt = self.garden_get_tile(x as isize + dx, y as isize + dy);
                                        if nt[0] > 0 {
                                            let npid = (nt[0] - 1) as usize;
                                            let nkey = GARDEN_PLANTS[npid].key;
                                            any += 1;
                                            *neighs.entry(nkey).or_insert(0) += 1;
                                            if (nt[1] as f64) >= self.garden_plant_mature(npid) {
                                                *neighs_m.entry(nkey).or_insert(0) += 1;
                                            }
                                        }
                                    }
                                }
                                if any > 0 {
                                    let muts = garden_get_muts(&neighs, &neighs_m);
                                    let mut list = Vec::new();
                                    for (mkey, mprob) in muts {
                                        if let Some(mpid) = plant_id_by_key(mkey) {
                                            let mp = &GARDEN_PLANTS[mpid];
                                            if self.rng.next_f64() < mprob
                                                && (!mp.weed || self.rng.next_f64() < weed_mult)
                                                && ((!mp.weed && !mp.fungus)
                                                    || self.rng.next_f64()
                                                        < self.garden.plot_boost[y][x][2])
                                            {
                                                list.push(mpid);
                                            }
                                        }
                                    }
                                    if !list.is_empty() {
                                        let pick = list[(self.rng.next_f64() * list.len() as f64)
                                            .floor() as usize
                                            % list.len()];
                                        self.garden.plot[y][x] = [(pick + 1) as i32, 0];
                                    }
                                } else if l_idx == 0 {
                                    let chance = 0.002 * weed_mult * self.garden.plot_boost[y][x][2];
                                    if self.rng.next_f64() < chance {
                                        if let Some(mw) = plant_id_by_key("meddleweed") {
                                            self.garden.plot[y][x] = [(mw + 1) as i32, 0];
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                self.garden.to_rebuild = true;
                self.garden.to_compute = true;
            }
        }
        if self.garden.to_rebuild {
            self.garden.to_rebuild = false;
            self.garden_check_full_plot_achiev();
        }
        if self.garden.to_compute {
            self.garden_compute_boost_plot();
            self.garden_compute_effs();
        }
    }

    pub fn garden_compute_boost_plot(&mut self) {
        self.garden.plot_boost = [[[1.0; 3]; 6]; 6];
        let soil_mult = GARDEN_SOILS[self.garden.soil.min(GARDEN_SOILS.len() - 1)].eff_mult;
        for y in 0..6 {
            for x in 0..6 {
                let tile = self.garden.plot[y][x];
                if tile[0] <= 0 {
                    continue;
                }
                let pid = (tile[0] - 1) as usize;
                if pid >= GARDEN_PLANTS.len() {
                    continue;
                }
                let key = GARDEN_PLANTS[pid].key;
                let mature = self.garden_plant_mature(pid);
                let age = tile[1] as f64;
                let stage = if age >= mature {
                    4
                } else if age >= mature * 0.666 {
                    3
                } else if age >= mature * 0.333 {
                    2
                } else {
                    1
                };
                let mult = soil_mult
                    * match stage {
                        1 => 0.1,
                        2 => 0.25,
                        3 => 0.5,
                        _ => 1.0,
                    };
                let mut age_mult = 1.0;
                let mut power_mult = 1.0;
                let mut weed_mult = 1.0;
                let mut range: isize = 0;
                match key {
                    "elderwort" => {
                        age_mult = 1.03;
                        range = 1;
                    }
                    "queenbeetLump" => {
                        power_mult = 0.8;
                        range = 1;
                    }
                    "nursetulip" => {
                        power_mult = 1.2;
                        range = 1;
                    }
                    "shriekbulb" => {
                        power_mult = 0.95;
                        range = 1;
                    }
                    "tidygrass" => {
                        weed_mult = 0.0;
                        range = 2;
                    }
                    "everdaisy" => {
                        weed_mult = 0.0;
                        range = 1;
                    }
                    "ichorpuff" => {
                        age_mult = 0.5;
                        power_mult = 0.5;
                        range = 1;
                    }
                    _ => {}
                }
                if range > 0 {
                    let am = if age_mult >= 1.0 {
                        (age_mult - 1.0) * mult + 1.0
                    } else if mult >= 1.0 {
                        1.0 / ((1.0 / age_mult) * mult)
                    } else {
                        1.0 - (1.0 - age_mult) * mult
                    };
                    let pm = if power_mult >= 1.0 {
                        (power_mult - 1.0) * mult + 1.0
                    } else if mult >= 1.0 {
                        1.0 / ((1.0 / power_mult) * mult)
                    } else {
                        1.0 - (1.0 - power_mult) * mult
                    };
                    let y0 = (y as isize - range).max(0) as usize;
                    let y1 = (y as isize + range + 1).min(6) as usize;
                    let x0 = (x as isize - range).max(0) as usize;
                    let x1 = (x as isize + range + 1).min(6) as usize;
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            if xx == x && yy == y {
                                continue;
                            }
                            self.garden.plot_boost[yy][xx][0] *= am;
                            self.garden.plot_boost[yy][xx][1] *= pm;
                            self.garden.plot_boost[yy][xx][2] *= weed_mult;
                        }
                    }
                }
            }
        }
    }

    pub fn garden_compute_effs(&mut self) {
        self.garden.to_compute = false;
        let mut effs = crate::state::GardenEffs::default();
        if !self.garden.freeze {
            let soil_mult = GARDEN_SOILS[self.garden.soil.min(GARDEN_SOILS.len() - 1)].eff_mult;
            for y in 0..6 {
                for x in 0..6 {
                    let tile = self.garden.plot[y][x];
                    if tile[0] <= 0 {
                        continue;
                    }
                    let pid = (tile[0] - 1) as usize;
                    if pid >= GARDEN_PLANTS.len() {
                        continue;
                    }
                    let key = GARDEN_PLANTS[pid].key;
                    let mature = self.garden_plant_mature(pid);
                    let age = tile[1] as f64;
                    let stage = if age >= mature {
                        4
                    } else if age >= mature * 0.666 {
                        3
                    } else if age >= mature * 0.333 {
                        2
                    } else {
                        1
                    };
                    let mut mult = soil_mult
                        * match stage {
                            1 => 0.1,
                            2 => 0.25,
                            3 => 0.5,
                            _ => 1.0,
                        };
                    mult *= self.garden.plot_boost[y][x][1];
                    match key {
                        "bakerWheat" | "bakeberry" | "chocoroot" | "whiteMildew" => {
                            effs.cps += 0.01 * mult;
                        }
                        "thumbcorn" => effs.click += 0.02 * mult,
                        "cronerice" => effs.grandma_cps += 0.03 * mult,
                        "gildmillet" => {
                            effs.golden_cookie_gain += 0.01 * mult;
                            effs.golden_cookie_eff_dur += 0.001 * mult;
                        }
                        "clover" => effs.golden_cookie_freq += 0.01 * mult,
                        "goldenClover" => effs.golden_cookie_freq += 0.03 * mult,
                        "shimmerlily" => {
                            effs.golden_cookie_gain += 0.01 * mult;
                            effs.golden_cookie_freq += 0.01 * mult;
                            effs.item_drops += 0.01 * mult;
                        }
                        "elderwort" => {
                            effs.wrath_cookie_gain += 0.01 * mult;
                            effs.wrath_cookie_freq += 0.01 * mult;
                            effs.grandma_cps += 0.01 * mult;
                        }
                        "whiteChocoroot" => effs.golden_cookie_gain += 0.01 * mult,
                        "brownMold" => effs.cps *= 1.0 - 0.01 * mult,
                        "whiskerbloom" => effs.milk += 0.002 * mult,
                        "chimerose" => {
                            effs.reindeer_gain += 0.01 * mult;
                            effs.reindeer_freq += 0.01 * mult;
                        }
                        "nursetulip" => effs.cps *= 1.0 - 0.02 * mult,
                        "drowsyfern" => {
                            effs.cps += 0.03 * mult;
                            effs.click *= 1.0 - 0.05 * mult;
                            effs.golden_cookie_freq *= 1.0 - 0.1 * mult;
                        }
                        "wardlichen" => {
                            effs.wrinkler_spawn *= 1.0 - 0.15 * mult;
                            effs.wrath_cookie_freq *= 1.0 - 0.02 * mult;
                        }
                        "keenmoss" => effs.item_drops += 0.03 * mult,
                        "queenbeet" => {
                            effs.golden_cookie_eff_dur += 0.003 * mult;
                            effs.cps *= 1.0 - 0.02 * mult;
                        }
                        "queenbeetLump" => effs.cps *= 1.0 - 0.1 * mult,
                        "glovemorel" => {
                            effs.click += 0.04 * mult;
                            effs.cursor_cps += 0.01 * mult;
                            effs.cps *= 1.0 - 0.01 * mult;
                        }
                        "cheapcap" => {
                            effs.upgrade_cost *= 1.0 - 0.002 * mult;
                            effs.building_cost *= 1.0 - 0.002 * mult;
                        }
                        "foolBolete" => {
                            effs.golden_cookie_freq += 0.02 * mult;
                            effs.golden_cookie_gain *= 1.0 - 0.05 * mult;
                            effs.golden_cookie_dur *= 1.0 - 0.02 * mult;
                            effs.golden_cookie_eff_dur *= 1.0 - 0.02 * mult;
                        }
                        "wrinklegill" => {
                            effs.wrinkler_spawn += 0.02 * mult;
                            effs.wrinkler_eat += 0.01 * mult;
                        }
                        "greenRot" => {
                            effs.golden_cookie_dur += 0.005 * mult;
                            effs.golden_cookie_freq += 0.01 * mult;
                            effs.item_drops += 0.01 * mult;
                        }
                        "shriekbulb" => effs.cps *= 1.0 - 0.02 * mult,
                        _ => {}
                    }
                }
            }
        }
        self.garden.effs = effs;
        self.recalculate_gains = true;
    }

    pub fn garden_save(&self) -> String {
        let g = &self.garden;
        let mut s = format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}: ",
            g.next_step,
            g.soil,
            g.next_soil,
            if g.freeze { 1 } else { 0 },
            g.harvests,
            g.harvests_total,
            if self.buildings[2].on_minigame { 1 } else { 0 },
            g.convert_times,
            g.next_freeze
        );
        for &u in &g.unlocked_seeds {
            s.push(if u { '1' } else { '0' });
        }
        s.push(' ');
        for y in 0..6 {
            for x in 0..6 {
                s.push_str(&format!("{}:{}:", g.plot[y][x][0], g.plot[y][x][1]));
            }
        }
        s
    }

    pub fn garden_load(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let parts: Vec<&str> = s.split(' ').collect();
        if let Some(p0) = parts.first() {
            let f: Vec<&str> = p0.split(':').collect();
            if let Some(v) = f.first().and_then(|x| x.parse::<f64>().ok()) {
                self.garden.next_step = v;
            }
            if let Some(v) = f.get(1).and_then(|x| x.parse::<usize>().ok()) {
                self.garden.soil = v.min(GARDEN_SOILS.len() - 1);
            }
            if let Some(v) = f.get(2).and_then(|x| x.parse::<f64>().ok()) {
                self.garden.next_soil = v;
            }
            if let Some(v) = f.get(3).and_then(|x| x.parse::<i32>().ok()) {
                self.garden.freeze = v != 0;
            }
            if let Some(v) = f.get(4).and_then(|x| x.parse::<u32>().ok()) {
                self.garden.harvests = v;
            }
            if let Some(v) = f.get(5).and_then(|x| x.parse::<u32>().ok()) {
                self.garden.harvests_total = v;
            }
            if let Some(v) = f.get(6).and_then(|x| x.parse::<i32>().ok()) {
                if v != 0 && self.ascension_mode != 1 {
                    self.buildings[2].on_minigame = true;
                }
            }
            if let Some(v) = f.get(7).and_then(|x| x.parse::<f64>().ok()) {
                self.garden.convert_times = v as u32;
            }
            if let Some(v) = f.get(8).and_then(|x| x.parse::<f64>().ok()) {
                self.garden.next_freeze = v;
            }
        }
        if let Some(seeds) = parts.get(1) {
            for (i, ch) in seeds.chars().take(34).enumerate() {
                self.garden.unlocked_seeds[i] = ch == '1';
            }
        }
        self.garden.unlocked_seeds[0] = true;
        if let Some(plot_str) = parts.get(2).filter(|x| !x.is_empty()) {
            let nums: Vec<i32> = plot_str
                .split(':')
                .filter_map(|x| x.parse::<i32>().ok())
                .collect();
            let mut n = 0;
            for y in 0..6 {
                for x in 0..6 {
                    if n + 1 < nums.len() {
                        self.garden.plot[y][x] = [nums[n], nums[n + 1]];
                    }
                    n += 2;
                }
            }
        }
        self.garden_get_unlocked_n();
        self.garden_compute_step_t();
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        self.garden_check_full_plot_achiev();
    }

    pub fn garden_reset(&mut self, hard: bool) {
        let now = self.current_time_ms();
        self.garden.soil = 0;
        self.garden.seed_selected = -1;
        self.garden.next_step = now;
        self.garden.next_soil = now;
        self.garden.next_freeze = now;
        self.garden.plot = [[[0; 2]; 6]; 6];
        self.garden.harvests = 0;
        self.garden.loops_mult = 1;
        if hard {
            self.garden.convert_times = 0;
            self.garden.harvests_total = 0;
            self.garden.unlocked_seeds = [false; 34];
        }
        self.garden.unlocked_seeds[0] = true;
        self.garden_get_unlocked_n();
        self.garden_compute_step_t();
        self.garden_compute_boost_plot();
        self.garden_compute_effs();
        self.garden_check_full_plot_achiev();
    }

    fn garden_plant_desc_html(&self, id: usize) -> String {
        let p = &GARDEN_PLANTS[id];
        let mature = self.garden_plant_mature(id);
        let dragon_boost = 1.0 / (1.0 + 0.05 * self.aura_mult("Supreme Intellect"));
        let avg_tick = (p.age_tick + p.age_tick_r / 2.0).max(1e-6);
        let mut out = String::from("<div class=\"description\">");
        if !p.immortal {
            let ticks = (100.0 / (avg_tick / dragon_boost)).ceil();
            let frames = (100.0 / avg_tick) * dragon_boost * self.garden.step_t * self.fps;
            let time_str = say_time(frames, -1, self.fps, &self.loc, self.prefs.format);
            let tick_s = beautify(ticks, 0, self.prefs.format);
            out.push_str(&format!(
                "<div style=\"margin:6px 0px;font-size:11px;\"><b>Average lifespan:</b> {time_str} <small>({tick_s} ticks)</small></div>"
            ));
        }
        {
            let ticks = ((100.0 / (avg_tick / dragon_boost)) * (mature / 100.0)).ceil();
            let frames =
                (100.0 / avg_tick) * (mature / 100.0) * dragon_boost * self.garden.step_t * self.fps;
            let time_str = say_time(frames, -1, self.fps, &self.loc, self.prefs.format);
            let tick_s = beautify(ticks, 0, self.prefs.format);
            out.push_str(&format!(
                "<div style=\"margin:6px 0px;font-size:11px;\"><b>Average maturation:</b> {time_str} <small>({tick_s} ticks)</small></div>"
            ));
        }
        if p.weed {
            out.push_str("<div style=\"margin:6px 0px;font-size:11px;\"><b>Is a weed</b></div>");
        }
        if p.fungus {
            out.push_str("<div style=\"margin:6px 0px;font-size:11px;\"><b>Is a fungus</b></div>");
        }
        if !p.details_str.is_empty() {
            out.push_str(&format!(
                "<div style=\"margin:6px 0px;font-size:11px;\"><b>Details:</b> {}</div>",
                p.details_str
            ));
        }
        if !p.children.is_empty() {
            let mut muts = Vec::new();
            for &ckey in p.children {
                if let Some(cid) = plant_id_by_key(ckey) {
                    if self.garden.unlocked_seeds[cid] {
                        muts.push(GARDEN_PLANTS[cid].name);
                    } else {
                        muts.push("???");
                    }
                }
            }
            if !muts.is_empty() {
                out.push_str(&format!(
                    "<div style=\"margin:6px 0px;font-size:11px;\"><b>Possible mutations:</b> {}</div>",
                    muts.join(", ")
                ));
            }
        }
        out.push_str("<div class=\"line\"></div>");
        out.push_str("<div style=\"margin:6px 0px;\"><b>Effects:</b> <span style=\"font-size:11px;\">(while plant is alive; scales with plant growth)</span></div>");
        out.push_str(&format!(
            "<div style=\"font-size:11px;font-weight:bold;\">{}</div>",
            p.effs_str
        ));
        if !p.quote.is_empty() {
            out.push_str(&format!("<q>{}</q>", p.quote));
        }
        out.push_str("</div>");
        out
    }

    pub fn garden_seed_tooltip(&self, id: usize) -> String {
        let p = &GARDEN_PLANTS[id];
        let cost = shorten_number(self.garden_get_cost(id)).round();
        let can = self.garden_can_plant(id);
        let cost_html = if p.plantable {
            let cps_time =
                say_time(p.cost * 60.0 * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            let min_cookies = beautify(p.cost_m, 0, self.prefs.format);
            format!(
                "<div style=\"float:right;text-align:right;width:100px;\"><small>Planting cost:</small><br><span class=\"price{}\">{}</span><br><small>{cps_time} of CpS,<br>minimum {min_cookies} cookies</small></div>",
                if can { "" } else { " disabled" },
                beautify(cost, 0, self.prefs.format)
            )
        } else {
            String::new()
        };
        let action_hint = if p.plantable {
            "Click to select this seed for planting."
        } else {
            "<span class=\"red\">This seed cannot be planted.</span>"
        };
        let desc = self.garden_plant_desc_html(id);
        format!(
            "<div style=\"padding:8px 4px;min-width:400px;\" id=\"tooltipGardenSeed\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:0px {}px;\"></div>{cost_html}<div class=\"name\">{} seed</div><div><small>{action_hint}<br>Shift+Ctrl+Click to harvest all mature plants of this type.</small></div><div class=\"line\"></div>{desc}</div>",
            -(p.icon as i32) * 48,
            p.name
        )
    }

    pub fn garden_tile_tooltip(&self, x: usize, y: usize) -> String {
        let tile = self.garden.plot[y][x];
        let boost = self.garden.plot_boost[y][x];
        let mut boost_str = String::new();
        if (boost[0] - 1.0).abs() > 1e-6 {
            boost_str.push_str(&format!(
                "<br><small>Aging multiplier: {}%</small>",
                beautify(boost[0] * 100.0, 0, self.prefs.format)
            ));
        }
        if (boost[1] - 1.0).abs() > 1e-6 {
            boost_str.push_str(&format!(
                "<br><small>Effect multiplier: {}%</small>",
                beautify(boost[1] * 100.0, 0, self.prefs.format)
            ));
        }
        if (boost[2] - 1.0).abs() > 1e-6 {
            boost_str.push_str(&format!(
                "<br><small>Weeds/fungus repellent: {}%</small>",
                beautify(100.0 - boost[2] * 100.0, 0, self.prefs.format)
            ));
        }
        if tile[0] <= 0 {
            let sel_str = if self.garden.seed_selected >= 0
                && (self.garden.seed_selected as usize) < GARDEN_PLANTS.len()
            {
                let pid = self.garden.seed_selected as usize;
                let sp = &GARDEN_PLANTS[pid];
                let cost = self.garden_get_cost(pid).round();
                let can = self.garden_can_plant(pid);
                format!(
                    "<div style=\"float:right;text-align:right;\"><span class=\"price{}\">{}</span></div><div class=\"line\"></div>Click to plant <b>{}</b>.<br><small>(Shift-click to plant multiple.)</small>",
                    if can { "" } else { " disabled" },
                    beautify(cost, 0, self.prefs.format),
                    sp.name
                )
            } else {
                String::new()
            };
            return format!(
                "<div style=\"padding:8px 4px;min-width:350px;text-align:center;\" id=\"tooltipGardenTile\"><div class=\"name\">Empty tile</div><div class=\"line\"></div><div class=\"description\">This tile of soil is empty.<br>Pick a seed and plant something!{sel_str}{boost_str}</div></div>"
            );
        }
        let pid = (tile[0] - 1) as usize;
        let p = &GARDEN_PLANTS[pid];
        let mature = self.garden_plant_mature(pid);
        let age = tile[1] as f64;
        let (stage_num, stage, eff_pct) = if age >= mature {
            (4i32, "mature", "100%; may reproduce, will drop seed when harvested")
        } else if age >= mature * 0.666 {
            (3i32, "bloom", "50%")
        } else if age >= mature * 0.333 {
            (2i32, "sprout", "25%")
        } else {
            (1i32, "bud", "10%")
        };
        let dragon_boost = 1.0 / (1.0 + 0.05 * self.aura_mult("Supreme Intellect"));
        let avg_rate = (boost[0] * (p.age_tick + p.age_tick_r / 2.0)).max(1e-6);
        let eta_str = if stage_num < 4 {
            let rem = ((mature - age) / 100.0).max(0.0);
            let frames = (100.0 / avg_rate) * rem * dragon_boost * self.garden.step_t * self.fps;
            let ticks = ((100.0 / (avg_rate / dragon_boost)) * rem).ceil();
            format!(
                "Mature in about {} ({} ticks)",
                say_time(frames, -1, self.fps, &self.loc, self.prefs.format),
                beautify(ticks, 0, self.prefs.format)
            )
        } else if !p.immortal {
            let rem = ((100.0 - age) / 100.0).max(0.0);
            let frames = (100.0 / avg_rate) * rem * dragon_boost * self.garden.step_t * self.fps;
            let ticks = ((100.0 / (avg_rate / dragon_boost)) * rem).ceil();
            format!(
                "Decays in about {} ({} ticks)",
                say_time(frames, -1, self.fps, &self.loc, self.prefs.format),
                beautify(ticks, 0, self.prefs.format)
            )
        } else {
            "Does not decay".to_string()
        };
        let click_hint = if stage_num == 4 {
            "Click to harvest."
        } else {
            "Click to unearth."
        };
        let desc = self.garden_plant_desc_html(pid);
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenTile\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div class=\"name\">{}</div><div><small>This plant is growing here.</small></div><div class=\"line\"></div><div style=\"text-align:center;\"><b>Stage:</b> {stage} ({:.0}/{:.0})<br><small>Plant effects: {eff_pct}</small><br><small>{eta_str}</small>{boost_str}</div><div class=\"line\"></div><div style=\"text-align:center;\">{click_hint}</div><div class=\"line\"></div>{desc}</div>",
            -stage_num * 48,
            -(p.icon as i32) * 48,
            p.name,
            age,
            mature
        )
    }

    pub fn garden_soil_tooltip(&self, id: usize) -> String {
        let s = &GARDEN_SOILS[id];
        if self.buildings[2].amount < s.req {
            return format!(
                "<div style=\"padding:8px 4px;min-width:300px;text-align:center;\">Soil unlocked at {} farms.</div>",
                s.req
            );
        }
        let now = self.current_time_ms();
        let status = if self.garden.soil == id {
            "Your field is currently using this soil.".to_string()
        } else if self.garden.next_soil > now {
            let rem_frames = (self.garden.next_soil - now) / 1000.0 * self.fps + self.fps;
            format!(
                "You will be able to change your soil again in {}.",
                say_time(rem_frames, -1, self.fps, &self.loc, self.prefs.format)
            )
        } else {
            "Click to use this type of soil for your whole field.".to_string()
        };
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenSoil\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div><div class=\"name\">{}</div><div><small>{status}</small></div></div><div class=\"line\"></div><div class=\"description\"><div style=\"margin:6px 0px;\"><b>Effects:</b></div><div style=\"font-size:11px;font-weight:bold;\">{}</div><q>{}</q></div></div>",
            -(s.icon as i32) * 48,
            -34 * 48,
            s.name,
            s.effs_str,
            s.quote
        )
    }

    pub fn garden_refill_tooltip(&self) -> String {
        let cd = if self.can_refill_lump() {
            format!(
                "(can be done once every {})",
                say_time(self.get_lump_refill_max(), -1, self.fps, &self.loc, self.prefs.format)
            )
        } else {
            format!(
                "<span class=\"red\">(usable again in {})</span>",
                say_time(
                    self.get_lump_refill_remaining() + self.fps,
                    -1,
                    self.fps,
                    &self.loc,
                    self.prefs.format
                )
            )
        };
        format!(
            "<div style=\"padding:8px;width:300px;font-size:11px;text-align:center;\">Click to refill your soil timer and trigger <b>1</b> plant growth tick with <b>x3</b> spread and mutation rate for <span class=\"price lump\">1 sugar lump</span>.<br><small>{cd}</small></div>"
        )
    }

    pub fn garden_tool_tooltip(&self, id: usize) -> String {
        match id {
            0 => {
                let body = if self.garden.freeze {
                    "Your garden is frozen, providing no effects.".to_string()
                } else {
                    let e = &self.garden.effs;
                    let pairs = [
                        ("CpS", e.cps, false),
                        ("cookies/click", e.click, false),
                        ("cursor CpS", e.cursor_cps, false),
                        ("grandma CpS", e.grandma_cps, false),
                        ("golden cookie gains", e.golden_cookie_gain, false),
                        ("golden cookie frequency", e.golden_cookie_freq, false),
                        ("golden cookie duration", e.golden_cookie_dur, false),
                        ("golden cookie effect duration", e.golden_cookie_eff_dur, false),
                        ("wrath cookie gains", e.wrath_cookie_gain, false),
                        ("wrath cookie frequency", e.wrath_cookie_freq, false),
                        ("wrath cookie duration", e.wrath_cookie_dur, false),
                        ("wrath cookie effect duration", e.wrath_cookie_eff_dur, false),
                        ("reindeer gains", e.reindeer_gain, false),
                        ("reindeer frequency", e.reindeer_freq, false),
                        ("reindeer duration", e.reindeer_dur, false),
                        ("random drops", e.item_drops, false),
                        ("milk effects", e.milk, false),
                        ("wrinkler spawn rate", e.wrinkler_spawn, false),
                        ("wrinkler appetite", e.wrinkler_eat, false),
                        ("upgrade costs", e.upgrade_cost, true),
                        ("building costs", e.building_cost, true),
                    ];
                    let mut effs = Vec::new();
                    for (k, v, rev) in pairs {
                        if (v - 1.0).abs() > 1e-6 {
                            let amount = (v - 1.0) * 100.0;
                            let good = if rev { amount < 0.0 } else { amount > 0.0 };
                            let cls = if good { "green" } else { "red" };
                            let sign = if amount > 0.0 { "+" } else { "-" };
                            let val_s = beautify(amount.abs(), 2, self.prefs.format);
                            effs.push(format!(
                                "<b>&bull; {k}</b> <span class=\"{cls}\">{sign}{val_s}%</span>"
                            ));
                        }
                    }
                    if effs.is_empty() {
                        "<b>None.</b>".to_string()
                    } else {
                        effs.join("<br>")
                    }
                };
                format!(
                    "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenTool\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div><div class=\"name\">Garden information</div></div><div class=\"line\"></div><div class=\"description\"><div>Combined effects of all your plants:</div>{body}<div class=\"line\"></div><small>&bull; You can cross-breed plants by planting them close to each other; new plants will grow in the empty tiles next to them.<br>&bull; Unlock new seeds by harvesting mature plants.<br>&bull; When you ascend, your garden plants are reset, but you keep all the seeds you've unlocked.<br>&bull; Your garden has no effect and does not grow while the game is closed.</small></div></div>",
                    -3 * 48,
                    -35 * 48
                )
            }
            1 => format!(
                "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenTool\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div><div class=\"name\">Harvest all</div></div><div class=\"line\"></div><div class=\"description\">Instantly harvest all plants in your garden.<div class=\"line\"></div>Shift+Ctrl+Click to harvest only mature, mortal plants.</div></div>",
                0,
                -35 * 48
            ),
            2 => format!(
                "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenTool\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div><div class=\"name\">Freeze</div></div><div class=\"line\"></div><div class=\"description\">Cryogenically preserve your garden.<br>Plants no longer grow, spread or die; they provide no benefits.<br>Soil cannot be changed.<div class=\"line\"></div>Status: <b>{}</b></div></div>",
                -1 * 48,
                -35 * 48,
                if self.garden.freeze { "Frozen" } else { "Active" }
            ),
            3 => format!(
                "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGardenTool\"><div class=\"icon\" style=\"background:url(img/gardenPlants.png);float:left;margin-left:-8px;margin-top:-8px;background-position:{}px {}px;\"></div><div><div class=\"name\">Sacrifice garden</div></div><div class=\"line\"></div><div class=\"description\">A swarm of sugar hornets comes down on your garden, <span class=\"red\">destroying every plant as well as every seed you've unlocked</span> - leaving only a Baker's wheat seed.<br>In exchange, they will grant you <span class=\"green\"><b>10 sugar lumps</b></span>.<br>This action is only available with a complete seed log ({}/{}).</div></div>",
                -2 * 48,
                -35 * 48,
                self.garden.unlocked_seeds.iter().filter(|&&u| u).count(),
                GARDEN_PLANTS.len()
            ),
            _ => String::new(),
        }
    }
}
