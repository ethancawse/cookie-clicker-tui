//! Exact Cookie Clicker v2.053 Ascension, Reincarnation, Reset & Heavenly Tree (`main.js:3459-4365`).

use crate::data::{Pool, TierId, EASTER_EGGS, HALLOWEEN_DROPS, HEART_DROPS, SANTA_DROPS, SEASONS, UPGRADES};
use crate::format::{beautify, make_seed, random_bakery_name};
use crate::gains::how_much_prestige;
use crate::state::GameState;

fn is_season_drop(name: &str) -> bool {
    SANTA_DROPS.contains(&name)
        || HALLOWEEN_DROPS.contains(&name)
        || HEART_DROPS.contains(&name)
        || EASTER_EGGS.contains(&name)
        || matches!(
            name,
            "Christmas tree biscuits"
                | "Snowflake biscuits"
                | "Snowman biscuits"
                | "Holly biscuits"
                | "Candy cane biscuits"
                | "Bell biscuits"
                | "Present biscuits"
        )
}

impl GameState {
    pub fn earn_heavenly_chips(&mut self, cookies_forfeited: f64, silent: bool) {
        let new_prestige = how_much_prestige(self.cookies_reset + cookies_forfeited)
            .floor()
            .max(0.0);
        if new_prestige != self.prestige {
            let diff = new_prestige - self.prestige;
            self.gained_prestige = diff;
            self.heavenly_chips += diff;
            self.prestige = new_prestige;
            if !silent && diff > 0.0 {
                let cs = beautify(cookies_forfeited, 0, self.prefs.format);
                let cpl = self.loc.plural("%1 cookie", cookies_forfeited, &cs);
                let ps = beautify(diff, 0, self.prefs.format);
                let ppl = self.loc.plural("%1 prestige level", diff, &ps);
                let title = self.loc.fmt("You forfeit your %1.", &[&cpl]);
                let desc = self.loc.fmt("You gain <b>%1</b>!", &[&ppl]);
                self.notify(&title, &desc, [19, 7], 0.0);
            }
        }
    }

    pub fn prestige_upgrade_show_if(&self, uid: usize) -> bool {
        let p = self.prestige.floor().max(0.0);
        let p_str = if p >= 1e21 {
            format!("{p:e}")
        } else {
            format!("{p:.0}")
        };
        let sevens = p_str.matches('7').count();
        match uid {
            411 => sevens >= 1, // Lucky digit
            412 => sevens >= 2, // Lucky number
            413 => sevens >= 4, // Lucky payout
            _ => true,
        }
    }

    pub fn build_ascend_tree(&mut self) {
        for uid in 0..UPGRADES.len() {
            let u = &UPGRADES[uid];
            if u.pool != Pool::Prestige {
                continue;
            }
            let mut can = true;
            if !self.upgrades[uid].bought {
                if !self.prestige_upgrade_show_if(uid) {
                    can = false;
                } else {
                    for &pid in u.parents {
                        if !self.upgrades[pid as usize].bought {
                            can = false;
                            break;
                        }
                    }
                }
            }
            self.upgrades[uid].can_be_purchased = can;
        }
    }

    pub fn purchase_heavenly_upgrade(&mut self, uid: usize) -> bool {
        if uid >= UPGRADES.len() || UPGRADES[uid].pool != Pool::Prestige {
            return false;
        }
        self.build_ascend_tree();
        if !self.upgrades[uid].can_be_purchased && !self.has("Neuromancy") {
            return false;
        }
        let ok = self.buy_upgrade(uid, true);
        if ok {
            self.build_ascend_tree();
        }
        ok
    }

    pub fn ascend(&mut self, bypass: bool) {
        if !bypass {
            return;
        }
        let t = self.loc.t("Ascending");
        let d = self.loc.t("So long, cookies.");
        self.notify(&t, &d, [20, 7], 4.0);
        self.on_ascend = false;
        self.ascend_timer = 1;
        self.kill_shimmers();
        self.choice_selector_on = -1;
        self.special_tab.clear();
    }

    pub fn update_ascend_intro(&mut self) {
        if self.ascend_timer == 1 {
            self.play_sound("snd/charging.mp3", 1.0);
        }
        if self.ascend_timer == self.ascend_duration / 2 {
            self.play_sound("snd/thud.mp3", 1.0);
        }
        self.ascend_timer += 1;
        if self.ascend_timer > self.ascend_duration {
            self.play_sound("snd/choir.mp3", 1.0);
            let forfeited = self.cookies_earned;
            self.earn_heavenly_chips(forfeited, false);
            self.ascend_timer = 0;
            self.on_ascend = true;
            self.next_ascension_mode = 0;
            self.ascension_mode = 0;
            self.build_ascend_tree();
        }
    }

    pub fn update_reincarnate_intro(&mut self) {
        if self.reincarnate_timer == 1 {
            let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        }
        self.reincarnate_timer += 1;
        if self.reincarnate_timer > self.reincarnate_duration {
            self.reincarnate_timer = 0;
        }
    }

    pub fn reincarnate(&mut self, bypass: bool) {
        if !bypass {
            return;
        }
        self.ascension_mode = self.next_ascension_mode;
        self.next_ascension_mode = 0;
        self.reset(false);
        if self.has_achiev("Rebirth") {
            let d = self.loc.t("Hello, cookies!");
            self.notify("Reincarnated", &d, [10, 0], 4.0);
        }
        if self.resets >= 1000 {
            self.win("Endless cycle");
        }
        if self.resets >= 100 {
            self.win("Reincarnation");
        }
        if self.resets >= 10 {
            self.win("Resurrection");
        }
        if self.resets >= 1 {
            self.win("Rebirth");
        }
        let prestige_owned = self
            .upgrades
            .iter()
            .enumerate()
            .filter(|&(id, st)| st.bought && UPGRADES[id].pool == Pool::Prestige)
            .count();
        if prestige_owned >= 100 {
            self.win("All the stars in heaven");
        }
        self.on_ascend = false;
        self.reincarnate_timer = 1;
        self.big_cookie_size = 0.0;
    }

    pub fn reset(&mut self, hard: bool) {
        self.t = 0;
        let cookies_forfeited = self.cookies_earned;
        if !hard {
            for &(thr, ach) in &[
                (1e6, "Sacrifice"),
                (1e9, "Oblivion"),
                (1e12, "From scratch"),
                (1e15, "Nihilism"),
                (1e18, "Dematerialize"),
                (1e21, "Nil zero zilch"),
                (1e24, "Transcendence"),
                (1e27, "Obliterate"),
                (1e30, "Negative void"),
                (1e33, "To crumbs, you say?"),
                (1e36, "You get nothing"),
                (1e39, "Humble rebeginnings"),
                (1e42, "The end of the world"),
                (1e45, "Oh, you're back"),
                (1e48, "Lazarus"),
                (1e51, "Smurf account"),
                (1e54, "If at first you don't succeed"),
                (1e57, "No more room in hell"),
            ] {
                if cookies_forfeited >= thr {
                    self.win(ach);
                }
            }
            if self.cookies.round() == 1e12 {
                self.win("When the cookies ascend just right");
            }
            if self.has_buff("Loan 1").is_some()
                || self.has_buff("Loan 2").is_some()
                || self.has_buff("Loan 3").is_some()
            {
                self.win("Debt evasion");
            }
        }

        self.kill_buffs();
        self.seed = make_seed(&mut self.rng);
        let now = self.current_time_ms().floor();
        if hard {
            self.full_date = now;
            self.cookies_reset = 0.0;
            self.golden_clicks = 0;
            self.missed_golden_clicks = 0;
            self.achievements.fill(Default::default());
            self.achievements_owned = 0;
            self.resets = 0;
            self.prestige = 0.0;
            self.heavenly_chips = 0.0;
            self.heavenly_chips_spent = 0.0;
            self.heavenly_cookies = 0.0;
            self.permanent_upgrades = [-1; 5];
            self.selecting_permanent_upgrade = -1;
            self.ascension_mode = 0;
            self.next_ascension_mode = 0;
            self.on_ascend = false;
            self.ascend_timer = 0;
            self.reincarnate_timer = 0;
            self.ascend_meter_percent = 0.0;
            self.ascend_meter_percent_t = 0.0;
            self.ascend_meter_level = 1e29;
            self.lumps = -1.0;
            self.lumps_total = -1.0;
            self.lump_t = now;
            self.lump_refill = 0.0;
            self.lump_current_type = 0;
            self.mod_save_data.clear();
            self.garden.freeze = false;
            self.pantheon.last_swap_t = 0.0;
            self.grimoire.spells_cast_total = 0;
            self.last_click = 0.0;
            self.autoclicker_detected = 0.0;
            self.last_clicked_special_pic = 0.0;
            self.ticker_n = 0;
            self.cookies_d = 0.0;
            self.milk_h = 0.0;
        } else {
            self.cookies_reset += self.cookies_earned;
            if self.gained_prestige > 0.0 {
                self.resets += 1;
            }
        }
        self.gained_prestige = 0.0;
        self.cookies = 0.0;
        self.cookies_earned = 0.0;
        self.cookie_clicks = 0;
        self.golden_clicks_local = 0;
        self.handmade_cookies = 0.0;
        self.cookies_ps_raw_highest = 0.0;
        if hard {
            self.bg_type = 0;
            self.milk_type = 0;
            self.chime_type = 0;
            self.vault.clear();
            self.cookies_sent = 0;
            self.cookies_received = 0;
        }
        self.pledges = 0;
        self.pledge_t = 0.0;
        self.elder_wrath = 0;
        self.elder_wrath_old = 0;
        self.elder_wrath_d = 0.0;
        self.next_research = 0;
        self.research_t = 0.0;
        self.season_t = 0.0;
        self.season_uses = 0;
        self.season = self.base_season.clone();

        self.start_date = now;
        self.last_date = now;
        self.cookies_sucked = 0.0;
        self.wrinklers_popped = 0;
        self.collect_wrinklers();

        self.santa_level = 0;
        self.reindeer_clicked = 0;
        self.dragon_level = 0;
        self.dragon_aura = 0;
        self.dragon_aura2 = 0;
        self.fortune_gc = false;
        self.fortune_cps = false;
        self.ticker_clicks = 0;

        for b in &mut self.buildings {
            b.amount = 0;
            b.bought = 0;
            b.highest = 0;
            b.free = 0;
            b.total_cookies = 0.0;
            b.on_minigame = false;
            b.unlocked = false;
            if hard {
                b.level = 0;
                // Level-zero buildings export their cached payload instead of live state.
                b.minigame_save.clear();
                b.muted = false;
            }
        }

        let has_keepsakes = !hard && self.has("Keepsakes");
        let has_o_fortuna = self.has_achiev("O Fortuna");
        let asc_mode = self.ascension_mode;
        for id in 0..UPGRADES.len() {
            let u = &UPGRADES[id];
            if hard || u.pool != Pool::Prestige {
                self.upgrades[id].bought = false;
            }
            if hard {
                self.upgrades[id].unlocked = false;
            }
            let lasting = matches!(id, 470..=476);
            if u.pool != Pool::Prestige && !lasting {
                let keep = (has_keepsakes
                    && is_season_drop(u.name)
                    && self.rng.next_f64() < 0.2)
                    || (asc_mode == 1 && has_o_fortuna && u.tier == TierId::Fortune)
                    || (has_o_fortuna && u.tier == TierId::Fortune && self.rng.next_f64() < 0.4);
                if !keep {
                    self.upgrades[id].unlocked = false;
                }
            }
        }

        self.buildings_owned = 0;
        self.upgrades_owned = 0;

        if !hard && self.ascension_mode != 1 {
            let perms = self.permanent_upgrades;
            for pid in perms {
                if pid >= 0 && (pid as usize) < UPGRADES.len() {
                    self.earn_upgrade(pid as usize);
                }
            }
            if self.has("Season switcher") {
                for s in SEASONS {
                    self.unlock(s.trigger);
                }
            }
            if self.has("Starter kit") {
                self.get_free_building(0, 10);
            }
            if self.has("Starter kitchen") {
                self.get_free_building(1, 5);
            }
        }

        self.garden_reset(hard);
        self.market_reset(hard);
        self.pantheon_reset();
        self.grimoire_reset();

        self.kill_shimmers();
        self.choice_selector_on = -1;
        self.special_tab.clear();
        self.update_special_tabs();
        self.buy_bulk = 1;
        self.buy_mode = 1;
        self.ticker_age = 0.0;
        self.ticker_effect = None;
        self.recalculate_gains = true;
        self.store_to_refresh = true;
        self.upgrades_to_rebuild = true;
        self.calculate_gains();
        self.refresh_store();
        self.rebuild_upgrades();

        if hard {
            self.milk_hd = self.milk_h;
            self.you_customizer = Default::default();
            self.clicks_this_session = 0;
            let t = self.loc.t("Game reset");
            self.notify(&t, "So long, cookies.", [21, 6], 6.0);
        } else {
            self.clicks_this_session = self.clicks_this_session.max(1);
        }
    }

    pub fn hard_reset_execute(&mut self) {
        self.reset(true);
        self.bakery_name = random_bakery_name(&mut self.rng);
    }

    pub fn put_upgrade_in_permanent_slot(&mut self, upgrade_id: i32, slot: usize) {
        if slot >= 5 {
            return;
        }
        if upgrade_id == -1 {
            self.permanent_upgrades[slot] = -1;
            return;
        }
        if upgrade_id >= 0 && (upgrade_id as usize) < UPGRADES.len() {
            let u = &UPGRADES[upgrade_id as usize];
            if !u.no_perm && matches!(u.pool, Pool::Normal | Pool::Cookie) {
                self.permanent_upgrades[slot] = upgrade_id;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GameState;

    #[test]
    fn reincarnation_preserves_lifetime_progress_but_wipe_removes_it() {
        let mut game = GameState::new();
        game.buildings[7].level = 3;
        game.grimoire.spells_cast = 4;
        game.grimoire.spells_cast_total = 25;
        game.garden.harvests_total = 10;
        game.cookies_earned = 100.0;
        game.mod_save_data.insert("sample".into(), "progress".into());

        game.reincarnate(true);
        assert_eq!(game.grimoire.spells_cast, 0);
        assert_eq!(game.grimoire.spells_cast_total, 25);
        assert_eq!(game.buildings[7].level, 3);
        assert_eq!(game.garden.harvests_total, 10);
        assert_eq!(game.cookies_reset, 100.0);
        assert_eq!(game.mod_save_data["sample"], "progress");

        game.hard_reset_execute();
        assert_eq!(game.reincarnate_timer, 0);
        assert_eq!(game.grimoire.spells_cast_total, 0);
        assert_eq!(game.buildings[7].level, 0);
        assert_eq!(game.garden.harvests_total, 0);
        assert_eq!(game.cookies_reset, 0.0);
        assert!(game.mod_save_data.is_empty());
    }

    #[test]
    fn wiped_save_does_not_export_cached_minigames() {
        let mut game = GameState::new();
        for id in [2, 5, 6, 7] {
            game.buildings[id].level = 1;
            game.buildings[id].minigame_save = "old-progress".into();
        }
        game.buildings[0].minigame_save = "opaque-progress".into();
        game.reset(false);
        assert!(game.write_save(2).contains("opaque-progress"));

        game.hard_reset_execute();
        let save = game.write_save(2);
        let buildings = save.split('|').nth(5).unwrap();
        for building in buildings.split_terminator(';') {
            assert_eq!(building.split(',').nth(4), Some(""));
        }
    }
}
