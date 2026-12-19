//! Fixed 30 FPS `Game.Logic()` tick, `ClickCookie()`, achievement/upgrade unlocks,
//! notifications lifecycle, and sleep/timeout (`main.js:4766, 16161-16645`).

use crate::data::{
    TierId, BANK_ACHIEVEMENTS, BUILDINGS, EASTER_EGGS, GRANDMA_SYNERGIES, KITTEN_UPGRADE_IDS,
    SEASONS, UNLOCK_AT, UPGRADES,
};
use crate::format::beautify;
use crate::gains::{how_many_cookies_reset, how_much_prestige};
use crate::state::{upgrade_id_by_name, GameState};

impl GameState {
    pub fn play_cookie_click_sound(&mut self) {
        let s = self.cookie_click_sound;
        let url = if self.prefs.cookiesound {
            format!("snd/clickb{s}.mp3")
        } else {
            format!("snd/click{s}.mp3")
        };
        self.play_sound(&url, 0.5);
        let inc = (self.rng.next_f64() * 4.0).floor() as u8 + 1;
        self.cookie_click_sound += inc;
        if self.cookie_click_sound > 7 {
            self.cookie_click_sound -= 7;
        }
    }

    pub fn click_cookie(&mut self, amount_override: Option<f64>, now: f64) -> f64 {
        if self.on_ascend || self.ascend_timer > 0 || self.t < 3 {
            return 0.0;
        }
        if now - self.last_click < (1000.0 / 50.0) && amount_override.is_none() {
            return 0.0;
        }
        if now - self.last_click < (1000.0 / 15.0) {
            self.autoclicker_detected += self.fps;
            if self.autoclicker_detected >= self.fps * 5.0 {
                self.win("Uncanny clicker");
            }
        }
        self.lose_shimmering_veil("click");
        let amount = amount_override.unwrap_or(self.computed_mouse_cps);
        self.earn(amount);
        self.handmade_cookies += amount;
        self.play_cookie_click_sound();
        self.cookie_clicks += 1;
        self.clicks_this_session += 1;
        self.last_click = now;
        self.big_cookie_state = 1;
        amount
    }

    pub fn click_tiny_cookie(&mut self) {
        if !self.has_achiev("Tiny cookie") {
            self.play_sound("snd/tick.mp3", 1.0);
            self.win("Tiny cookie");
        }
    }

    pub fn notes_logic(&mut self) {
        let fast = self.prefs.notifs;
        let mut i = 0;
        while i < self.notes.len() {
            let n = &mut self.notes[i];
            if n.quick > 0.0 || fast {
                n.life -= 1.0;
                if n.life <= 0.0 {
                    self.notes.remove(i);
                    continue;
                }
            }
            i += 1;
        }
    }

    pub(crate) fn update_milk_progress(&mut self) {
        self.milk_progress = self.achievements_owned as f64 / 25.0;
        self.milk_h = self.milk_progress.min(1.0) * 0.35;
    }

    pub fn logic(&mut self) {
        self.time = self.current_time_ms();
        let fps = self.fps;

        if !self.on_ascend && self.ascend_timer == 0 {
            self.update_special_tabs();
            self.update_grandmapocalypse();

            // Big cookie wobble animation
            let target = match self.big_cookie_state {
                1 => 0.98,
                2 => 1.05,
                _ => 1.0,
            };
            if self.prefs.wobbly {
                self.big_cookie_size_d += (target - self.big_cookie_size) * 0.75;
                self.big_cookie_size_d *= 0.75;
                self.big_cookie_size = (self.big_cookie_size + self.big_cookie_size_d).max(0.1);
            } else {
                self.big_cookie_size += (target - self.big_cookie_size) * 0.5;
            }

            // Milk & Kitten unlocks
            self.update_milk_progress();
            // Resolve the ordered milk tiers once, not on every 30 Hz tick.
            static KITTENS: std::sync::LazyLock<[(f64, usize); 15]> = std::sync::LazyLock::new(|| [
                (0.5, "Kitten helpers"),
                (1.0, "Kitten workers"),
                (2.0, "Kitten engineers"),
                (3.0, "Kitten overseers"),
                (4.0, "Kitten managers"),
                (5.0, "Kitten accountants"),
                (6.0, "Kitten specialists"),
                (7.0, "Kitten experts"),
                (8.0, "Kitten consultants"),
                (9.0, "Kitten assistants to the regional manager"),
                (10.0, "Kitten marketeers"),
                (11.0, "Kitten analysts"),
                (12.0, "Kitten executives"),
                (13.0, "Kitten admins"),
                (14.0, "Kitten strategists"),
            ].map(|(level, name)| (level, upgrade_id_by_name(name).expect("kitten upgrade"))));
            for &(level, id) in KITTENS.iter() {
                if self.milk_progress < level {
                    break;
                }
                self.unlock_id(id);
            }
            self.milk_hd += (self.milk_h - self.milk_hd) * 0.02;

            if self.autoclicker_detected > 0.0 {
                self.autoclicker_detected -= 1.0;
            }

            // Research timer
            if self.research_t > 0.0 {
                self.research_t -= 1.0;
            }
            if self.research_t <= 0.0 && self.next_research > 0 {
                let nid = self.next_research as usize;
                if nid < UPGRADES.len() && !self.has_id(nid) {
                    self.unlock_id(nid);
                    let u = &UPGRADES[nid];
                    let title = self.loc.t("Research complete");
                    let desc = self.loc.fmt("You have discovered: <b>%1</b>.", &[u.name]);
                    self.notify(&title, &desc, u.icon, 0.0);
                }
                self.next_research = 0;
                self.research_t = -1.0;
                self.recalculate_gains = true;
            }

            // Season timer
            if self.season_t > 0.0 {
                self.season_t -= 1.0;
            }
            if self.season_t <= 0.0
                && !self.season.is_empty()
                && self.season != self.base_season
                && !self.has("Eternal seasons")
            {
                let cur_s = self.season.clone();
                if let Some(sdef) = SEASONS.iter().find(|s| s.key == cur_s) {
                    let icon = upgrade_id_by_name(sdef.trigger)
                        .map(|id| UPGRADES[id].icon)
                        .unwrap_or([0, 0]);
                    self.notify(sdef.over_desc, "", icon, 0.0);
                    if self.has("Season switcher") {
                        self.unlock(sdef.trigger);
                        if let Some(tid) = upgrade_id_by_name(sdef.trigger) {
                            self.upgrades[tid].bought = false;
                        }
                    }
                }
                self.season = self.base_season.clone();
                self.season_t = -1.0;
                self.upgrades_to_rebuild = true;
                self.store_to_refresh = true;
                self.recalculate_gains = true;
            }

            // Cookies per frame
            if self.recalculate_gains {
                self.calculate_gains();
            }
            self.earn(self.cookies_ps / fps);

            // Sugar lumps
            self.do_lumps();

            // Minigames logic (expanded in Step 5!)
            if self.ascension_mode != 1 {
                if self.is_minigame_ready(2) {
                    self.garden_logic();
                }
                if self.is_minigame_ready(5) {
                    self.market_logic();
                }
                if self.is_minigame_ready(6) {
                    self.pantheon_logic();
                }
                if self.is_minigame_ready(7) {
                    self.grimoire_logic();
                }
            }

            // Wrinklers dissolve CpS
            if self.cps_sucked > 0.0 {
                let d = (self.cookies_ps / fps) * self.cps_sucked;
                self.cookies = (self.cookies - d).max(0.0);
                self.cookies_earned = (self.cookies_earned - d).max(0.0);
                self.cookies_sucked += d;
            }

            // Per-building totalCookies
            let gmult = self.global_cps_mult;
            for b in &mut self.buildings {
                b.total_cookies += (b.stored_total_cps * gmult) / fps;
                if self.cookies_earned >= BUILDINGS[b.id].base_price || b.bought > 0 {
                    b.unlocked = true;
                }
            }
            if self.buildings[19].unlocked || self.buildings[19].amount >= 1 {
                self.win("Cookie Clicker");
            }

            if self.t % (fps as u64 * 10) == 0 {
                self.recalculate_gains = true;
            }

            // 1/1,000,000 per second shadow achievement
            if self.t % (fps as u64) == 0 {
                let roll = self.forced_lucky_roll.unwrap_or_else(|| self.rng.next_f64());
                if roll < 1e-6 {
                    self.win("Just plain lucky");
                }
            }

            // Periodic achievement & upgrade unlock check every 5 seconds
            if self.t % (fps as u64 * 5) == 0 {
                self.check_unlocks_and_achievs();
            }

            self.cookies_d += (self.cookies - self.cookies_d) * 0.3;

            if self.store_to_refresh {
                self.refresh_store();
            }
            if self.upgrades_to_rebuild {
                self.rebuild_upgrades();
            }

            self.update_shimmers();
            self.update_buffs();

            // News ticker
            self.ticker_age -= 1.0;
            if self.ticker_age <= 0.0 {
                self.get_new_ticker(false);
            } else if self.ticker.is_empty() {
                self.get_new_ticker(true);
            }
        }

        // Legacy meter update every 15 ticks
        if self.t % 15 == 0 {
            let chips_owned = how_much_prestige(self.cookies_reset);
            let ascend_now_to_own = how_much_prestige(self.cookies_reset + self.cookies_earned).floor();
            let ascend_now_to_get = ascend_now_to_own - chips_owned.floor();
            let next_chip_at = how_many_cookies_reset((chips_owned + ascend_now_to_get + 1.0).floor())
                - how_many_cookies_reset((chips_owned + ascend_now_to_get).floor());
            let cookies_to_next =
                how_many_cookies_reset(ascend_now_to_own + 1.0) - (self.cookies_earned + self.cookies_reset);
            let percent = if next_chip_at > 0.0 {
                (1.0 - (cookies_to_next / next_chip_at)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if ascend_now_to_get > self.ascend_meter_level || percent < self.ascend_meter_percent {
                self.ascend_meter_percent = 0.0;
            }
            self.ascend_meter_level = ascend_now_to_get;
            self.ascend_meter_percent_t = percent;
        }
        self.ascend_meter_percent += (self.ascend_meter_percent_t - self.ascend_meter_percent) * 0.1;

        self.notes_logic();

        if self.ascend_timer > 0 {
            self.update_ascend_intro();
        }
        if self.reincarnate_timer > 0 {
            self.update_reincarnate_intro();
        }

        if self.t % (fps as u64 * 60) == 0
            && self.t > (fps as u64 * 10)
            && self.prefs.autosave
            && !self.on_ascend
        {
            self.to_save = true;
        }

        self.t += 1;
    }

    pub fn check_unlocks_and_achievs(&mut self) {
        if self.cookies.is_nan() {
            self.cookies = 0.0;
            self.cookies_earned = 0.0;
            self.recalculate_gains = true;
        }
        let now = self.current_time_ms();
        let time_played = now - self.start_date;

        if self.full_date == 0.0 || (now - self.full_date) >= 365.0 * 24.0 * 60.0 * 60.0 * 1000.0 {
            self.win("So much to do so much to see");
        }

        if self.cookies_earned >= 1e6 && (self.ascension_mode == 1 || self.resets == 0) {
            if time_played <= 1000.0 * 60.0 * 35.0 {
                self.win("Speed baking I");
            }
            if time_played <= 1000.0 * 60.0 * 25.0 {
                self.win("Speed baking II");
            }
            if time_played <= 1000.0 * 60.0 * 15.0 {
                self.win("Speed baking III");
            }
            if self.cookie_clicks <= 15 {
                self.win("Neverclick");
            }
            if self.cookie_clicks == 0 {
                self.win("True Neverclick");
            }
            if self.cookies_earned >= 1e9 && self.upgrades_owned == 0 {
                self.win("Hardcore");
            }
        }

        // UNLOCK_AT table (213 cookie/upgrade unlocks)
        for u in UNLOCK_AT {
            if self.cookies_earned >= u.cookies {
                let mut pass = true;
                if let Some(req_uid) = u.req_upgrade {
                    let req_idx = req_uid as usize;
                    if !self.has_id(req_idx) && !self.has_achiev(UPGRADES[req_idx].name) {
                        pass = false;
                    }
                }
                if !u.season.is_empty() && self.season != u.season {
                    pass = false;
                }
                if pass {
                    self.unlock_id(u.upgrade_id as usize);
                }
            }
        }

        if self.has("Golden switch") {
            self.unlock("Golden switch [off]");
        }
        if self.has("Shimmering veil")
            && !self.has("Shimmering veil [off]")
            && !self.has("Shimmering veil [on]")
        {
            self.unlock("Shimmering veil [on]");
            if let Some(id) = upgrade_id_by_name("Shimmering veil [off]") {
                self.earn_upgrade(id);
            }
        }
        if self.has("Sugar craving") {
            self.unlock("Sugar frenzy");
        }
        if self.has("Classic dairy selection") {
            self.unlock("Milk selector");
        }
        if self.has("Basic wallpaper assortment") {
            self.unlock("Background selector");
        }
        if self.has("Golden cookie alert sound") {
            self.unlock("Golden cookie sound selector");
        }
        if self.has("Sound test") {
            self.unlock("Jukebox");
        }

        if self.has("Prism heart biscuits") {
            self.win("Lovely cookies");
        }
        if self.season == "easter" {
            let eggs = EASTER_EGGS.iter().filter(|&&e| self.has_unlocked(e)).count();
            if eggs >= 1 {
                self.win("The hunt is on");
            }
            if eggs >= 7 {
                self.win("Egging on");
            }
            if eggs >= 14 {
                self.win("Mass Easteria");
            }
            if eggs >= EASTER_EGGS.len() {
                self.win("Hide & seek champion");
            }
        }

        if self.has("Fortune cookies") {
            let total_fortunes = UPGRADES
                .iter()
                .filter(|u| u.tier == TierId::Fortune)
                .count();
            let owned_fortunes = UPGRADES
                .iter()
                .enumerate()
                .filter(|&(id, u)| u.tier == TierId::Fortune && self.has_id(id))
                .count();
            if total_fortunes > 0 && owned_fortunes >= total_fortunes {
                self.win("O Fortuna");
            }
        }

        if self.has("Legacy") && self.ascension_mode != 1 {
            self.unlock("Heavenly chip secret");
            if self.has("Heavenly chip secret") {
                self.unlock("Heavenly cookie stand");
            }
            if self.has("Heavenly cookie stand") {
                self.unlock("Heavenly bakery");
            }
            if self.has("Heavenly bakery") {
                self.unlock("Heavenly confectionery");
            }
            if self.has("Heavenly confectionery") {
                self.unlock("Heavenly key");
            }
            if self.has("Heavenly key") {
                self.win("Wholesome");
            }
        }

        for &(thresh, aid) in BANK_ACHIEVEMENTS {
            if self.cookies_earned >= thresh {
                self.win_id(aid as usize);
            }
        }

        if self.elder_wrath >= 3 {
            self.win("Grandmapocalypse");
        }

        let mut total_b: u32 = 0;
        let mut min_amt: u32 = u32::MAX;
        let mut mathematician = true;
        let mut base10 = true;
        let bcount = self.buildings.len();
        for b in &self.buildings {
            total_b += b.amount;
            min_amt = min_amt.min(b.amount);
            let m_req = (1u32 << ((bcount - b.id - 1).min(7))).min(128);
            if b.amount < m_req {
                mathematician = false;
            }
            if b.amount < ((bcount - b.id) * 10) as u32 {
                base10 = false;
            }
        }
        if min_amt >= 1 {
            self.win("One with everything");
        }
        if mathematician {
            self.win("Mathematician");
        }
        if base10 {
            self.win("Base 10");
        }
        for &(thr, ach, upg) in &[
            (100, "Centennial", "Milk chocolate butter biscuit"),
            (150, "Centennial and a half", "Dark chocolate butter biscuit"),
            (200, "Bicentennial", "White chocolate butter biscuit"),
            (250, "Bicentennial and a half", "Ruby chocolate butter biscuit"),
            (300, "Tricentennial", "Lavender chocolate butter biscuit"),
            (350, "Tricentennial and a half", "Synthetic chocolate green honey butter biscuit"),
            (400, "Quadricentennial", "Royal raspberry chocolate butter biscuit"),
            (450, "Quadricentennial and a half", "Ultra-concentrated high-energy chocolate butter biscuit"),
            (500, "Quincentennial", "Pure pitch-black chocolate butter biscuit"),
            (550, "Quincentennial and a half", "Cosmic chocolate butter biscuit"),
            (600, "Sexcentennial", "Butter biscuit (with butter)"),
            (650, "Sexcentennial and a half", "Everybutter biscuit"),
            (700, "Septcentennial", "Personal biscuit"),
        ] {
            if min_amt >= thr {
                self.win(ach);
                self.unlock(upg);
            }
        }

        for &(thr, ach, upg) in &[
            (1e3, "Clicktastic", "Plastic mouse"),
            (1e5, "Clickathlon", "Iron mouse"),
            (1e7, "Clickolympics", "Titanium mouse"),
            (1e9, "Clickorama", "Adamantium mouse"),
            (1e11, "Clickasmic", "Unobtainium mouse"),
            (1e13, "Clickageddon", "Eludium mouse"),
            (1e15, "Clicknarok", "Wishalloy mouse"),
            (1e17, "Clickastrophe", "Fantasteel mouse"),
            (1e19, "Clickataclysm", "Nevercrack mouse"),
            (1e21, "The ultimate clickdown", "Armythril mouse"),
            (1e23, "All the other kids with the pumped up clicks", "Technobsidian mouse"),
            (1e25, "One...more...click...", "Plasmarble mouse"),
            (1e27, "Clickety split", "Miraculite mouse"),
            (1e29, "Ain't that a click in the head", "Aetherice mouse"),
            (1e31, "What's not clicking", "Omniplast mouse"),
        ] {
            if self.handmade_cookies >= thr {
                self.win(ach);
                self.unlock(upg);
            }
        }

        if self.cookies_earned < self.cookies {
            self.win("Cheated cookies taste awful");
        }
        if ["Skull cookies", "Ghost cookies", "Bat cookies", "Slime cookies", "Pumpkin cookies", "Eyeball cookies", "Spider cookies"]
            .iter()
            .all(|&n| self.has(n))
        {
            self.win("Spooky cookies");
        }
        if self.wrinklers_popped >= 1 {
            self.win("Itchscratcher");
        }
        if self.wrinklers_popped >= 50 {
            self.win("Wrinklesquisher");
        }
        if self.wrinklers_popped >= 200 {
            self.win("Moistburster");
        }
        if self.cookies_earned >= 1e6 && self.has("How to bake your dragon") {
            self.unlock("A crumbly egg");
        }
        if self.cookies_earned >= 25.0 && self.season == "christmas" {
            self.unlock("A festive hat");
        }
        if ["Christmas tree biscuits", "Snowflake biscuits", "Snowman biscuits", "Holly biscuits", "Candy cane biscuits", "Bell biscuits", "Present biscuits"]
            .iter()
            .all(|&n| self.has(n))
        {
            self.win("Let it snow");
        }
        if self.reindeer_clicked >= 1 {
            self.win("Oh deer");
        }
        if self.reindeer_clicked >= 50 {
            self.win("Sleigh of hand");
        }
        if self.reindeer_clicked >= 200 {
            self.win("Reindeer sleigher");
        }
        for &(thr, ach) in &[
            (100, "Builder"),
            (500, "Architect"),
            (1000, "Engineer"),
            (2500, "Lord of Constructs"),
            (5000, "Grand design"),
            (7500, "Ecumenopolis"),
            (10000, "Myriad"),
        ] {
            if total_b >= thr {
                self.win(ach);
            }
        }
        for &(thr, ach) in &[
            (20, "Enhancer"),
            (50, "Augmenter"),
            (100, "Upgrader"),
            (200, "Lord of Progress"),
            (300, "The full picture"),
            (400, "When there's nothing left to add"),
            (500, "Kaizen"),
            (600, "Beyond quality"),
            (700, "Oft we mar what's well"),
        ] {
            if self.upgrades_owned >= thr {
                self.win(ach);
            }
        }
        if total_b >= 4000 && self.upgrades_owned >= 300 {
            self.win("Polymath");
        }
        if total_b >= 8000 && self.upgrades_owned >= 400 {
            self.win("Renaissance baker");
        }
        if !self.has_achiev("Jellicles") {
            let k = KITTEN_UPGRADE_IDS
                .iter()
                .filter(|&&id| self.has_id(id as usize))
                .count();
            if k >= 10 {
                self.win("Jellicles");
            }
        }
        if self.cookies_earned >= 1e14 && !self.has_achiev("You win a cookie") {
            self.win("You win a cookie");
            self.earn(1.0);
        }
        if self.golden_count() >= 4 {
            self.win("Four-leaf cookie");
        }
        let grandmas = GRANDMA_SYNERGIES.iter().filter(|&&n| self.has(n)).count();
        if grandmas >= 7 {
            self.win("Elder");
        }
        if grandmas >= 14 {
            self.win("Veteran");
        }
        if self.buildings[1].amount >= 6
            && !self.has("Bingo center/Research facility")
            && self.has_achiev("Elder")
        {
            self.unlock("Bingo center/Research facility");
        }
        if self.pledges > 0 {
            self.win("Elder nap");
        }
        if self.pledges >= 5 {
            self.win("Elder slumber");
        }
        if self.pledges >= 10 {
            self.unlock("Sacrificial rolling pins");
        }
        if self.buildings[0].amount + self.buildings[1].amount >= 777 {
            self.win("The elder scrolls");
        }
        if self.buildings[19].unlocked || self.buildings[19].amount >= 1 {
            self.win("Cookie Clicker");
        }

        // Per-building production achievements
        for bid in 0..self.buildings.len() {
            let tot = self.buildings[bid].total_cookies;
            for &(pow, aid) in BUILDINGS[bid].prod_achievs {
                if tot >= pow {
                    self.win_id(aid as usize);
                }
            }
        }
        let _ = beautify;
    }

    pub fn trigger_timeout(&mut self) {
        self.timedout = true;
    }

    pub fn resume_from_timeout(&mut self) {
        self.timedout = false;
        self.last_activity = self.current_time_ms();
    }
}
