//! Complete Cookie Clicker v2.053 Grimoire minigame (Wizard tower, building 7) (`minigameGrimoire.js`).

use crate::data::{BUILDINGS, GRIMOIRE_SPELLS};
use crate::format::{beautify, say_time};
use crate::prng::SeedRng;
use crate::state::{GameState, PendingGamblerSpell};

impl GameState {
    pub fn grimoire_compute_magic_m(&mut self) {
        let towers = self.buildings[7].amount.max(1) as f64;
        let lvl = self.buildings[7].level.max(1) as f64;
        let m = (4.0
            + towers.powf(0.6)
            + (((towers + (lvl - 1.0) * 10.0) / 15.0) + 1.0).ln() * 15.0)
            .floor();
        self.grimoire.magic_m = m;
        if self.grimoire.magic > m {
            self.grimoire.magic = m;
        }
    }

    pub fn grimoire_get_spell_cost(&self, spell_id: usize) -> f64 {
        let sp = &GRIMOIRE_SPELLS[spell_id];
        let mut out = sp.cost_min;
        if sp.cost_percent > 0.0 {
            out += self.grimoire.magic_m * sp.cost_percent;
        }
        out *= 1.0 - 0.1 * self.aura_mult("Supreme Intellect");
        out.floor()
    }

    pub fn grimoire_get_fail_chance(&self, spell_id: usize) -> f64 {
        let mut fail = 0.15;
        if self.has_buff("Magic adept").is_some() {
            fail *= 0.1;
        }
        if self.has_buff("Magic inept").is_some() {
            fail *= 5.0;
        }
        fail *= 1.0 + 0.1 * self.aura_mult("Supreme Intellect");
        if spell_id == 1 {
            // Force the Hand of Fate: +15% per existing golden cookie on screen
            fail += 0.15 * self.golden_count() as f64;
        }
        fail
    }

    pub fn grimoire_refill_lump(&mut self) -> bool {
        if self.grimoire.magic >= self.grimoire.magic_m {
            return false;
        }
        if !self.spend_lump_for_refill(1.0) {
            return false;
        }
        self.grimoire.magic = (self.grimoire.magic + 100.0).min(self.grimoire.magic_m);
        let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
        self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        true
    }

    /// Exact port of `M.castSpell(spell, obj)` with bit-exact David Bau ARC4 seeded PRNG!
    pub fn grimoire_cast_spell(
        &mut self,
        spell_id: usize,
        cost_override: Option<f64>,
        fail_chance_max: Option<f64>,
        passthrough: bool,
    ) -> bool {
        if spell_id >= GRIMOIRE_SPELLS.len() {
            return false;
        }
        let cost = cost_override.unwrap_or_else(|| self.grimoire_get_spell_cost(spell_id));
        if self.grimoire.magic < cost {
            return false;
        }
        let mut fail_chance = self.grimoire_get_fail_chance(spell_id);
        if let Some(fc_max) = fail_chance_max {
            fail_chance = fail_chance.max(fc_max);
        }

        let seed = format!("{}/{}", self.seed, self.grimoire.spells_cast_total);
        let mut srng = SeedRng::from_seed(&seed);
        let sp = &GRIMOIRE_SPELLS[spell_id];
        let is_fail = sp.has_fail && srng.next_f64() >= (1.0 - fail_chance);

        let ok = self.grimoire_execute_spell(spell_id, is_fail, cost, &mut srng);
        if ok {
            if !passthrough {
                self.grimoire.spells_cast += 1;
                self.grimoire.spells_cast_total += 1;
                if self.grimoire.spells_cast_total >= 9 {
                    self.win("Bibbidi-bobbidi-boo");
                }
                if self.grimoire.spells_cast_total >= 99 {
                    self.win("I'm the wiz");
                }
                if self.grimoire.spells_cast_total >= 999 {
                    self.win("A wizard is you");
                }
            }
            self.grimoire.magic = (self.grimoire.magic - cost).max(0.0);
            if is_fail {
                self.play_sound("snd/spellFail.mp3", 0.75);
            } else {
                self.play_sound("snd/spell.mp3", 0.75);
            }
            true
        } else {
            self.play_sound("snd/spellFail.mp3", 0.75);
            false
        }
    }

    fn grimoire_execute_spell(
        &mut self,
        spell_id: usize,
        is_fail: bool,
        cost: f64,
        srng: &mut SeedRng,
    ) -> bool {
        match (spell_id, is_fail) {
            // 0: Conjure Baked Goods
            (0, false) => {
                let val = (self.cookies * 0.15).min(self.cookies_ps * 60.0 * 30.0).max(7.0);
                self.earn(val);
                let s = beautify(val, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", val, &s);
                self.notify(
                    "Conjure Baked Goods!",
                    &format!("You magic <b>{pl}</b> out of thin air."),
                    [21, 11],
                    6.0,
                );
                self.popup(&format!("<div style=\"font-size:80%;\">+{pl}!</div>"), self.mouse_x, self.mouse_y);
                true
            }
            (0, true) => {
                let bkey = self.gain_buff("clot", 60.0 * 15.0, 0.5, 0.0, 0.0);
                let val = ((self.cookies * 0.15).min(self.cookies_ps * 60.0 * 15.0) + 13.0)
                    .min(self.cookies);
                self.spend(val);
                if let Some(ref k) = bkey {
                    if let Some((dname, desc, icon)) = self.buffs.get(k).map(|b| (b.dname.clone(), b.desc.clone(), b.icon)) {
                        self.notify(&dname, &desc, icon, 6.0);
                    }
                }
                let s = beautify(val, 0, self.prefs.format);
                let pl = self.loc.plural("%1 cookie", val, &s);
                self.popup(
                    &format!("<div style=\"font-size:80%;\">Backfire!<br>Summoning failed! Lost {pl}!</div>"),
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            // 1: Force the Hand of Fate
            (1, false) => {
                // `new Game.shimmer('golden', {noWrath:true})` consumes picX (in Valentines/Easter) + x + y from seeded RNG before rolling `choices` (`main.js:5336-5355`)
                if self.season == "valentines" || self.season == "easter" {
                    let _ = srng.next_f64();
                }
                let sx = (srng.next_f64() * (self.window_w - 300.0 - 128.0).max(100.0)).floor();
                let sy = (srng.next_f64() * (self.window_h - 128.0).max(100.0)).floor();
                let mut choices: Vec<&'static str> = vec!["frenzy", "multiply cookies"];
                if self.has_buff("Dragonflight").is_none() {
                    choices.push("click frenzy");
                }
                if srng.next_f64() < 0.1 {
                    choices.extend(["cookie storm", "cookie storm", "blab"]);
                }
                if self.buildings_owned >= 10 && srng.next_f64() < 0.25 {
                    choices.push("building special");
                }
                if srng.next_f64() < 0.15 {
                    choices = vec!["cookie storm drop"];
                }
                if srng.next_f64() < 0.0001 {
                    choices.push("free sugar lump");
                }
                let force = choices[(srng.next_f64() * choices.len() as f64).floor() as usize % choices.len()];
                let sid = self.spawn_shimmer("golden", force, Some(false), false, false);
                let size_mult = if force == "cookie storm drop" {
                    Some(srng.next_f64() * 0.75 + 0.25)
                } else {
                    None
                };
                if let Some(sh) = self.shimmers.iter_mut().find(|s| s.id == sid) {
                    sh.x = sx;
                    sh.y = sy;
                    if let Some(sm) = size_mult {
                        sh.size_mult = sm;
                    }
                }
                self.popup("<div style=\"font-size:80%;\">Promising fate!</div>", self.mouse_x, self.mouse_y);
                true
            }
            (1, true) => {
                if self.season == "valentines" || self.season == "easter" {
                    let _ = srng.next_f64();
                }
                let sx = (srng.next_f64() * (self.window_w - 300.0 - 128.0).max(100.0)).floor();
                let sy = (srng.next_f64() * (self.window_h - 128.0).max(100.0)).floor();
                let mut choices: Vec<&'static str> = vec!["clot", "ruin cookies"];
                if srng.next_f64() < 0.1 {
                    choices.extend(["cursed finger", "blood frenzy"]);
                }
                if srng.next_f64() < 0.003 {
                    choices.push("free sugar lump");
                }
                if srng.next_f64() < 0.1 {
                    choices = vec!["blab"];
                }
                let force = choices[(srng.next_f64() * choices.len() as f64).floor() as usize % choices.len()];
                let sid = self.spawn_shimmer("golden", force, Some(true), false, false);
                if let Some(sh) = self.shimmers.iter_mut().find(|s| s.id == sid) {
                    sh.x = sx;
                    sh.y = sy;
                }
                self.popup(
                    "<div style=\"font-size:80%;\">Backfire!<br>Sinister fate!</div>",
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            // 2: Stretch Time
            (2, false) => {
                if self.buffs.is_empty() {
                    self.popup("<div style=\"font-size:80%;\">No buffs to alter!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                let cap = self.fps * 60.0 * 5.0;
                for b in self.buffs.values_mut() {
                    let gain = cap.min(b.max_time * 0.1);
                    b.max_time += gain;
                    b.time += gain;
                }
                self.popup("<div style=\"font-size:80%;\">Zap! Buffs lengthened.</div>", self.mouse_x, self.mouse_y);
                true
            }
            (2, true) => {
                if self.buffs.is_empty() {
                    self.popup("<div style=\"font-size:80%;\">No buffs to alter!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                let cap = self.fps * 60.0 * 10.0;
                for b in self.buffs.values_mut() {
                    let loss = cap.min(b.time * 0.2);
                    b.time = (b.time - loss).max(0.0);
                }
                self.popup(
                    "<div style=\"font-size:80%;\">Backfire!<br>Fizz! Buffs shortened.</div>",
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            // 3: Spontaneous Edifice
            (3, false) => {
                let max_amt = self.buildings.iter().map(|b| b.amount).max().unwrap_or(0);
                let non_zero = self.buildings.iter().filter(|b| b.amount > 0).count();
                let eligible: Vec<usize> = self
                    .buildings
                    .iter()
                    .filter(|b| {
                        (b.amount < max_amt || non_zero == 1)
                            && self.get_building_price(b.id) <= self.cookies * 2.0
                            && b.amount < 400
                    })
                    .map(|b| b.id)
                    .collect();
                if eligible.is_empty() {
                    self.popup("<div style=\"font-size:80%;\">No buildings to improve!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                let bid = eligible[(srng.next_f64() * eligible.len() as f64).floor() as usize % eligible.len()];
                self.buildings[bid].amount += 1;
                self.buildings[bid].bought += 1;
                self.buildings[bid].unlocked = true;
                self.buildings[bid].highest = self.buildings[bid].highest.max(self.buildings[bid].amount);
                self.buildings[bid].price = self.get_building_price(bid);
                self.buildings_owned += 1;
                self.recalculate_gains = true;
                self.refresh_building(bid);
                self.popup(
                    &format!("<div style=\"font-size:80%;\">A new {}<br>bursts out of the ground.</div>", BUILDINGS[bid].single),
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            (3, true) => {
                if self.buildings_owned == 0 {
                    self.popup("<div style=\"font-size:80%;\">Backfired, but no buildings to destroy!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                let eligible: Vec<usize> = self
                    .buildings
                    .iter()
                    .filter(|b| b.amount > 0)
                    .map(|b| b.id)
                    .collect();
                let bid = eligible[(srng.next_f64() * eligible.len() as f64).floor() as usize % eligible.len()];
                self.sacrifice_building(bid, 1);
                self.popup(
                    &format!("<div style=\"font-size:80%;\">Backfire!<br>One of your {}<br>disappears in a puff of smoke.</div>", BUILDINGS[bid].plural),
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            // 4: Haggler's Charm
            (4, false) => {
                self.kill_buff("Haggler's misery");
                self.gain_buff("haggler luck", 60.0, 2.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Upgrades are cheaper!</div>", self.mouse_x, self.mouse_y);
                true
            }
            (4, true) => {
                self.kill_buff("Haggler's luck");
                self.gain_buff("haggler misery", 60.0 * 60.0, 2.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Backfire!<br>Upgrades are pricier!</div>", self.mouse_x, self.mouse_y);
                true
            }
            // 5: Summon Crafty Pixies
            (5, false) => {
                self.kill_buff("Nasty goblins");
                self.gain_buff("pixie luck", 60.0, 2.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Crafty pixies<br>Buildings are cheaper!</div>", self.mouse_x, self.mouse_y);
                true
            }
            (5, true) => {
                self.kill_buff("Crafty pixies");
                self.gain_buff("pixie misery", 60.0 * 60.0, 2.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Backfire!<br>Nasty goblins<br>Buildings are pricier!</div>", self.mouse_x, self.mouse_y);
                true
            }
            // 6: Gambler's Fever Dream
            (6, _) => {
                let remaining = self.grimoire.magic - cost;
                let eligible: Vec<usize> = (0..GRIMOIRE_SPELLS.len())
                    .filter(|&i| i != 6 && remaining >= self.grimoire_get_spell_cost(i) * 0.5)
                    .collect();
                if eligible.is_empty() {
                    self.popup("<div style=\"font-size:80%;\">No eligible spells!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                let pick = eligible[(srng.next_f64() * eligible.len() as f64).floor() as usize % eligible.len()];
                let half_cost = self.grimoire_get_spell_cost(pick) * 0.5;
                self.grimoire.pending_gambler_spells.push_back(PendingGamblerSpell {
                    spell_id: pick,
                    ticks_remaining: 30,
                    half_cost,
                    refund: cost,
                });
                self.popup(
                    &format!(
                        "<div style=\"font-size:80%;\">Casting {}<br>for {} magic...</div>",
                        GRIMOIRE_SPELLS[pick].name,
                        beautify(half_cost, 0, self.prefs.format)
                    ),
                    self.mouse_x,
                    self.mouse_y,
                );
                true
            }
            // 7: Resurrect Abomination
            (7, false) => {
                if self.spawn_wrinkler(None).is_none() {
                    self.popup("<div style=\"font-size:80%;\">Unable to spawn a wrinkler!</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                self.popup("<div style=\"font-size:80%;\">Rise, my precious!</div>", self.mouse_x, self.mouse_y);
                true
            }
            (7, true) => {
                if self.pop_random_wrinkler().is_none() {
                    self.popup("<div style=\"font-size:80%;\">Backfire!<br>But no wrinkler was harmed.</div>", self.mouse_x, self.mouse_y);
                    return false;
                }
                self.popup("<div style=\"font-size:80%;\">Backfire!<br>So long, ugly...</div>", self.mouse_x, self.mouse_y);
                true
            }
            // 8: Diminish Ineptitude
            (8, false) => {
                self.kill_buff("Magic inept");
                self.gain_buff("magic adept", 5.0 * 60.0, 10.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Ineptitude diminished!</div>", self.mouse_x, self.mouse_y);
                true
            }
            (8, true) => {
                self.kill_buff("Magic adept");
                self.gain_buff("magic inept", 10.0 * 60.0, 5.0, 0.0, 0.0);
                self.popup("<div style=\"font-size:80%;\">Backfire!<br>Ineptitude magnified!</div>", self.mouse_x, self.mouse_y);
                true
            }
            _ => false,
        }
    }

    pub fn grimoire_logic(&mut self) {
        if self.t % 5 == 0 {
            self.grimoire_compute_magic_m();
        }
        let m_max = self.grimoire.magic_m.max(100.0);
        let regen = (self.grimoire.magic / m_max).max(0.0).sqrt().max(0.002) * 0.002;
        self.grimoire.magic_ps = regen;
        self.grimoire.magic = (self.grimoire.magic + regen).min(self.grimoire.magic_m);

        // All Gambler casts have the same delay, so due spells form a FIFO prefix.
        for spell in &mut self.grimoire.pending_gambler_spells {
            spell.ticks_remaining -= 1;
        }
        while let Some(spell) = self.grimoire.pending_gambler_spells.front() {
            if spell.ticks_remaining != 0 {
                break;
            }
            let spell = self.grimoire.pending_gambler_spells.pop_front().unwrap();
            if !self.grimoire_cast_spell(spell.spell_id, Some(spell.half_cost), Some(0.5), true) {
                self.grimoire.magic = (self.grimoire.magic + spell.refund).min(self.grimoire.magic_m);
                self.popup(
                    "<div style=\"font-size:80%;\">That's too bad!<br>Magic refunded.</div>",
                    self.mouse_x,
                    self.mouse_y,
                );
            }
        }
    }

    pub fn grimoire_save(&self) -> String {
        let g = &self.grimoire;
        format!(
            "{} {} {} {}",
            g.magic,
            g.spells_cast,
            g.spells_cast_total,
            if self.buildings[7].on_minigame { 1 } else { 0 }
        )
    }

    pub fn grimoire_load(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let parts: Vec<&str> = s.split(' ').collect();
        self.grimoire_compute_magic_m();
        self.grimoire.magic = parts
            .first()
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(self.grimoire.magic_m);
        self.grimoire.spells_cast = parts
            .get(1)
            .and_then(|x| x.parse::<u32>().ok())
            .unwrap_or(0);
        self.grimoire.spells_cast_total = parts
            .get(2)
            .and_then(|x| x.parse::<u32>().ok())
            .unwrap_or(0);
        if let Some(on) = parts.get(3).and_then(|x| x.parse::<i32>().ok()) {
            if on != 0 && self.ascension_mode != 1 {
                self.buildings[7].on_minigame = true;
            }
        }
    }

    pub fn grimoire_reset(&mut self) {
        self.grimoire_compute_magic_m();
        self.grimoire.magic = self.grimoire.magic_m;
        self.grimoire.spells_cast = 0;
        self.grimoire.pending_gambler_spells.clear();
    }

    pub fn grimoire_spell_tooltip(&self, id: usize) -> String {
        let sp = &GRIMOIRE_SPELLS[id];
        let cost = self.grimoire_get_spell_cost(id);
        let cost_str = beautify(cost, 0, self.prefs.format);
        let breakdown = if sp.cost_percent > 0.0 {
            format!(
                " <small>({} magic +{}% of max magic)</small>",
                beautify(sp.cost_min, 0, self.prefs.format),
                beautify((sp.cost_percent * 100.0).ceil(), 0, self.prefs.format)
            )
        } else {
            String::new()
        };
        let fail = ((self.grimoire_get_fail_chance(id) * 100.0) - 1e-9).ceil().max(0.0) as i32;
        let bg = format!(
            "background-position:{}px {}px;",
            -(sp.icon[0] as i32) * 48,
            -(sp.icon[1] as i32) * 48
        );
        let fail_html = if sp.has_fail {
            format!(
                "<div><small>Chance to backfire: <b style=\"color:#f66\">{fail}%</b></small></div>"
            )
        } else {
            String::new()
        };
        let fail_desc = if !sp.fail_desc.is_empty() {
            format!("<div style=\"height:8px;\"></div><b>Backfire:</b> <span class=\"red\">{}</span>", sp.fail_desc)
        } else {
            String::new()
        };
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipSpell\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">{}</div><div>Magic cost: <b style=\"color:#{};\">{cost_str}</b>{breakdown}</div>{fail_html}<div class=\"line\"></div><div class=\"description\"><b>Effect:</b> <span class=\"green\">{}</span>{fail_desc}</div></div>",
            sp.name,
            if cost <= self.grimoire.magic { "6f6" } else { "f66" },
            sp.desc
        )
    }

    pub fn grimoire_refill_tooltip(&self) -> String {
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
            "<div style=\"padding:8px;width:300px;font-size:11px;text-align:center;\">Click to refill <b>100 units</b> of your magic meter for <span class=\"price lump\">1 sugar lump</span>.<br><small>{cd}</small></div>"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(game: &mut GameState, count: usize) {
        for _ in 0..count {
            game.grimoire_logic();
        }
    }

    #[test]
    fn overlapping_gambler_casts_keep_their_deadlines_and_quoted_costs() {
        let mut game = GameState::default();
        game.t = 1; // Keep the test's magic capacities between tower recalculations.
        // Only Haggler's Charm is affordable after each cast, at different prices.
        game.grimoire.magic_m = 100.0;
        game.grimoire.magic = 18.0;
        assert!(game.grimoire_cast_spell(6, None, None, false));
        tick(&mut game, 5);
        game.grimoire.magic_m = 200.0;
        game.grimoire.magic = 28.0;
        assert!(game.grimoire_cast_spell(6, None, None, false));
        game.grimoire.magic = 40.0;
        tick(&mut game, 24);
        assert!((40.0..40.1).contains(&game.grimoire.magic));
        tick(&mut game, 1);
        assert!((30.0..30.1).contains(&game.grimoire.magic));
        tick(&mut game, 4);
        assert!((30.0..30.1).contains(&game.grimoire.magic));
        tick(&mut game, 1);
        assert!((15.0..15.1).contains(&game.grimoire.magic));
        assert_eq!(game.grimoire.spells_cast, 2);
        assert_eq!(game.grimoire.spells_cast_total, 2);
    }

    #[test]
    fn simultaneous_unaffordable_spells_refund_each_actual_payment_once() {
        let mut game = GameState::default();
        game.t = 1;
        game.grimoire.magic_m = 100.0;
        for cost in [2.0, 3.0] {
            game.grimoire.magic = 10.0 + cost;
            assert!(game.grimoire_cast_spell(6, Some(cost), None, false));
        }
        game.grimoire.magic = 0.0;
        tick(&mut game, 30);
        assert!((5.0..5.01).contains(&game.grimoire.magic));
        tick(&mut game, 30);
        assert!((5.0..5.1).contains(&game.grimoire.magic));
    }

    #[test]
    fn reset_cancels_all_delayed_spells() {
        let mut game = GameState::default();
        game.t = 1;
        game.grimoire.magic_m = 100.0;
        for _ in 0..2 {
            game.grimoire.magic = 18.0;
            assert!(game.grimoire_cast_spell(6, None, None, false));
        }
        game.grimoire_reset();
        game.grimoire.magic = 0.0;
        tick(&mut game, 30);
        assert!(game.grimoire.magic < 0.01);
    }
}
