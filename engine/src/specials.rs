//! Santa, Krumblor Dragon, Gifts (`MAIL|...`), News Ticker, Fortunes,
//! Bakery Name, You Customizer & Open Sesame (`main.js:2238, 6986, 11941, 14734, 15888`).

use crate::data::{
    AchievPool, Pool, ACHIEVEMENTS, BUILDINGS, DRAGON_DROPS, DRAGON_LEVELS, FORTUNES,
    GIFT_BOX_DESIGNS, SANTA_DROPS, UPGRADES,
};
use crate::format::{b64_to_utf8, beautify, utf8_to_b64};
use crate::prng::SeedRng;
use crate::state::{achiev_id_by_name, upgrade_id_by_name, GameState};

#[derive(Clone, Debug)]
pub struct DecodedGift {
    pub cookies: u64,
    pub message: String,
    pub icon: [u16; 2],
}

impl GameState {
    /* ========================================================================
       Bakery Name (`main.js:2238-2267`)
       ======================================================================== */

    pub fn bakery_name_set(&mut self, what: &str) {
        let cleaned: String = what
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '\'' | '-' | '_' | ' ') {
                    c
                } else {
                    ' '
                }
            })
            .collect();
        let trimmed: String = cleaned.trim().chars().take(28).collect();
        if !trimmed.is_empty() {
            self.bakery_name = trimmed;
        }
        let lower = self.bakery_name.to_lowercase();
        if lower == "orteil" {
            self.win("God complex");
        }
        if lower.ends_with("saysopensesame") && !self.sesame {
            self.open_sesame();
        }
        self.recalculate_gains = true;
    }

    /* ========================================================================
       Santa (`main.js:14739-14771`)
       ======================================================================== */

    pub fn upgrade_santa(&mut self) -> bool {
        if self.santa_level >= 14 {
            return false;
        }
        let moni = ((self.santa_level + 1) as f64).powi((self.santa_level + 1) as i32);
        if self.cookies < moni {
            return false;
        }
        self.play_sound("snd/shimmerClick.mp3", 1.0);
        self.spend(moni);
        self.santa_level = (self.santa_level + 1) % 15;
        if self.santa_level == 14 {
            self.unlock("Santa's dominion");
            let icon = upgrade_id_by_name("Santa's dominion")
                .map(|id| UPGRADES[id].icon)
                .unwrap_or([19, 10]);
            let msg = self.loc.fmt("You are granted %1.", &["Santa's dominion"]);
            self.notify(&msg, "", icon, 0.0);
        }
        let drops: Vec<&'static str> = SANTA_DROPS
            .iter()
            .copied()
            .filter(|&d| !self.has_unlocked(d))
            .collect();
        if !drops.is_empty() {
            let pick = drops[(self.rng.next_f64() * drops.len() as f64).floor() as usize % drops.len()];
            self.unlock(pick);
            let icon = upgrade_id_by_name(pick)
                .map(|id| UPGRADES[id].icon)
                .unwrap_or([12, 10]);
            let title = self.loc.t("Found a present!");
            let desc = format!(
                "{}<br><b>{pick}</b>!",
                self.loc.t("You find a present which contains...")
            );
            self.notify(&title, &desc, icon, 0.0);
        }
        if self.santa_level >= 6 {
            self.win("Coming to town");
        }
        if self.santa_level >= 14 {
            self.win("All hail Santa");
        }
        self.recalculate_gains = true;
        self.upgrades_to_rebuild = true;
        true
    }

    /* ========================================================================
       Krumblor Dragon (`main.js:14773-14971`)
       ======================================================================== */

    pub fn dragon_can_upgrade(&self) -> bool {
        let lvl = self.dragon_level;
        if lvl >= DRAGON_LEVELS.len() - 1 {
            return false;
        }
        match lvl {
            0..=4 => self.cookies >= 1_000_000.0 * 2.0_f64.powi(lvl as i32),
            5..=24 => {
                let bid = lvl - 5;
                self.buildings.get(bid).map(|b| b.amount >= 100).unwrap_or(false)
            }
            25 => self.buildings.iter().all(|b| b.amount >= 50),
            26 => self.buildings.iter().all(|b| b.amount >= 200),
            _ => false,
        }
    }

    pub fn dragon_cost_str(&self) -> String {
        let lvl = self.dragon_level;
        match lvl {
            0..=4 => {
                let amt = 1_000_000.0 * 2.0_f64.powi(lvl as i32);
                let s = beautify(amt, 0, self.prefs.format);
                self.loc.plural("%1 cookie", amt, &s)
            }
            5..=24 => {
                let bid = lvl - 5;
                format!("100 {}", BUILDINGS[bid].plural)
            }
            25 => self.loc.fmt("%1 of every building", &["50"]),
            26 => self.loc.fmt("%1 of every building", &["200"]),
            _ => String::new(),
        }
    }

    pub fn upgrade_dragon(&mut self) -> bool {
        if !self.dragon_can_upgrade() {
            return false;
        }
        let lvl = self.dragon_level;
        self.play_sound("snd/shimmerClick.mp3", 1.0);
        match lvl {
            0..=4 => {
                self.spend(1_000_000.0 * 2.0_f64.powi(lvl as i32));
            }
            5..=24 => {
                self.sacrifice_building(lvl - 5, 100);
            }
            25 => {
                for i in 0..self.buildings.len() {
                    self.sacrifice_building(i, 50);
                }
                self.unlock("Dragon cookie");
            }
            26 => {
                for i in 0..self.buildings.len() {
                    self.sacrifice_building(i, 200);
                }
            }
            _ => return false,
        }
        self.dragon_level = (self.dragon_level + 1) % DRAGON_LEVELS.len();
        if self.dragon_level >= DRAGON_LEVELS.len() - 1 {
            self.win("Here be dragon");
        }
        self.recalculate_gains = true;
        self.upgrades_to_rebuild = true;
        true
    }

    pub fn set_dragon_aura(&mut self, aura: usize, slot: usize) -> bool {
        if slot > 1 || (slot == 1 && self.dragon_level < 27) {
            return false;
        }
        if aura > 21 || (aura > 0 && self.dragon_level < aura + 4) {
            return false;
        }
        let current = if slot == 0 {
            self.dragon_aura
        } else {
            self.dragon_aura2
        };
        let other = if slot == 0 {
            self.dragon_aura2
        } else {
            self.dragon_aura
        };
        if aura != 0 && aura == other {
            return false;
        }
        if current != aura {
            if let Some(highest_bid) = self.buildings.iter().rposition(|b| b.amount > 0) {
                self.sacrifice_building(highest_bid, 1);
            }
            if slot == 0 {
                self.dragon_aura = aura;
            } else {
                self.dragon_aura2 = aura;
            }
            self.recalculate_gains = true;
            self.store_to_refresh = true;
            self.upgrades_to_rebuild = true;
        }
        true
    }

    pub fn click_special_pic(&mut self) -> bool {
        if self.special_tab == "dragon" && self.dragon_level >= 4 && self.has("Pet the dragon") {
            let n = (self.rng.next_f64() * 7.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/click{n}.mp3"), 0.3);
            let now = self.current_time_ms();
            if now - self.last_clicked_special_pic > 2000.0 {
                self.play_sound("snd/growl.mp3", 1.0);
            }
            self.last_clicked_special_pic = now;
            if self.dragon_level >= 8 && self.rng.next_f64() < 1.0 / 20.0 {
                let mut rng = SeedRng::from_seed(&format!("{}/dragonTime", self.seed));
                let mut drops: Vec<&'static str> = DRAGON_DROPS.to_vec();
                // Fisher-Yates/Sattolo shuffle matching Cookie Clicker's `shuffle()` (`main.js:56-71`)
                let mut cur = drops.len();
                while cur > 0 {
                    cur -= 1;
                    let r = if cur > 0 {
                        (rng.next_f64() * cur as f64).floor() as usize % cur
                    } else {
                        0
                    };
                    drops.swap(cur, r);
                }
                let mins = ((now / 60_000.0) as u64 % 60) as f64;
                let idx = ((mins / 60.0) * drops.len() as f64).floor() as usize % drops.len();
                let drop = drops[idx];
                if !self.has(drop) && !self.has_unlocked(drop) {
                    self.unlock(drop);
                    let icon = upgrade_id_by_name(drop)
                        .map(|id| UPGRADES[id].icon)
                        .unwrap_or([30, 12]);
                    let desc = format!("<b>{}</b>", self.loc.t("Your dragon dropped something!"));
                    self.notify(drop, &desc, icon, 0.0);
                }
            }
            return true;
        }
        false
    }

    /* ========================================================================
       Gift Wrapping & Redeeming (`MAIL|...`, `main.js:11941-12265`)
       ======================================================================== */

    pub fn decode_gift_code(&self, code: &str) -> Result<DecodedGift, &'static str> {
        let raw = b64_to_utf8(code.trim()).ok_or("Invalid code.")?;
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.first().copied() != Some("MAIL") {
            return Err("Invalid code.");
        }
        let ts: f64 = parts
            .get(1)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        if (self.current_time_ms() - ts).abs() > 1000.0 * 60.0 * 60.0 * 24.0 * 2.0 {
            return Err("Code expired.");
        }
        let cookies = parts
            .get(2)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(1)
            .clamp(1, 1000) as u64;
        let mut icon = GIFT_BOX_DESIGNS[0];
        if let Some(icon_s) = parts.get(3).copied().filter(|&s| !s.is_empty() && s != "-") {
            let nums: Vec<&str> = icon_s.split(' ').collect();
            if nums.len() == 2 {
                if let (Ok(x), Ok(y)) = (nums[0].parse::<u16>(), nums[1].parse::<u16>()) {
                    icon = [x, y];
                }
            }
        }
        let msg_raw = parts.get(4).copied().unwrap_or("");
        let msg_lines: Vec<String> = msg_raw
            .split('\n')
            .take(4)
            .map(|l| l.chars().take(25).collect())
            .collect();
        let message: String = msg_lines
            .join("\n")
            .replace("/$/", "|")
            .chars()
            .take(100)
            .collect();
        Ok(DecodedGift {
            cookies,
            message,
            icon,
        })
    }

    pub fn wrap_gift(&mut self, cookies: u64, message: &str, box_idx: usize) -> Result<String, &'static str> {
        if !self.has("Wrapping paper") || self.ascension_mode != 0 {
            return Err("Wrapping paper required.");
        }
        if self.has_buff("Gifted out").is_some() {
            return Err("You've already sent or redeemed a gift recently.");
        }
        if self.cookies < 1_000_000_000.0 {
            return Err("Need at least 1 billion cookies in bank.");
        }
        let val = cookies.clamp(1, 1000);
        self.spend(val as f64);
        self.cookies_sent += val;
        self.gain_buff("gifted out", 60.0 * 60.0, 1.0, 0.0, 0.0);
        self.to_save = true;
        let icon = GIFT_BOX_DESIGNS[box_idx % GIFT_BOX_DESIGNS.len()];
        let msg_clean: String = message
            .split('\n')
            .take(4)
            .map(|l| l.chars().take(25).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(100)
            .collect::<String>()
            .replace('|', "/$/");
        let payload = format!(
            "MAIL|{}|{}|{} {}|{}|",
            self.current_time_ms() as i64,
            val,
            icon[0],
            icon[1],
            msg_clean
        );
        self.play_sound("snd/tick.mp3", 1.0);
        self.play_sound("snd/giftSend.mp3", 1.0);
        Ok(utf8_to_b64(&payload))
    }

    pub fn redeem_gift(&mut self, code: &str) -> Result<DecodedGift, &'static str> {
        if !self.has("Wrapping paper") || self.ascension_mode != 0 {
            return Err("Wrapping paper required.");
        }
        if self.has_buff("Gifted out").is_some() {
            return Err("You've already sent or redeemed a gift recently.");
        }
        if self.cookies < 1_000_000_000.0 {
            return Err("Need at least 1 billion cookies in bank.");
        }
        let gift = self.decode_gift_code(code)?;
        self.to_save = true;
        self.gain_buff("gifted out", 60.0 * 60.0, 1.0, 0.0, 0.0);
        self.win("No time like the present");
        let s = beautify(gift.cookies as f64, 0, self.prefs.format);
        let pl = self.loc.plural("%1 cookie", gift.cookies as f64, &s);
        let title = self.loc.t("How nice!");
        let desc = self.loc.fmt("Found <b>%1</b>!", &[&pl]);
        self.notify(&title, &desc, gift.icon, 0.0);
        self.earn(gift.cookies as f64);
        self.cookies_received += gift.cookies;
        self.play_sound("snd/tick.mp3", 1.0);
        self.play_sound("snd/giftGet.mp3", 1.0);
        Ok(gift)
    }

    /* ========================================================================
       News Ticker & Fortunes (`main.js:6986-7450`)
       ======================================================================== */

    pub fn get_new_ticker(&mut self, manual: bool) {
        self.ticker_effect = None;
        // Fortune check (when player owns "Fortune cookies" prestige upgrade)
        if !manual
            && self.t > (self.fps * 10.0) as u64
            && self.has("Fortune cookies")
            && self.ascension_mode != 1
        {
            let mut chance = 0.02;
            if self.has_achiev("O Fortuna") {
                chance = 0.04;
            }
            if self.rng.next_f64() < chance {
                let mut pool: Vec<(&str, &str)> = Vec::new();
                for &f in FORTUNES {
                    if let Some(uid) = upgrade_id_by_name(f) {
                        if !self.upgrades[uid].unlocked {
                            pool.push(("fortune", f));
                        }
                    }
                }
                if !self.fortune_gc {
                    pool.push(("fortuneGC", "goldenCookie"));
                }
                if !self.fortune_cps {
                    pool.push(("fortuneCPS", "cps"));
                }
                if !pool.is_empty() {
                    let (kind, sub) = pool[(self.rng.next_f64() * pool.len() as f64).floor() as usize
                        % pool.len()];
                    self.ticker_effect = Some((kind.to_string(), sub.to_string()));
                    self.ticker = match kind {
                        "fortuneGC" => self.loc.t("Today is your lucky day!"),
                        "fortuneCPS" => {
                            let mut frng = SeedRng::from_seed(&format!("{}-fortune", self.seed));
                            let n1 = (frng.next_f64() * 100.0).floor() as u32;
                            let n2 = (frng.next_f64() * 100.0).floor() as u32;
                            let n3 = (frng.next_f64() * 100.0).floor() as u32;
                            let n4 = (frng.next_f64() * 100.0).floor() as u32;
                            format!(
                                "{} {} {} {} {}",
                                self.loc.t("Your lucky numbers are:"),
                                n1,
                                n2,
                                n3,
                                n4
                            )
                        }
                        _ => {
                            let num_part = sub.find('#').map(|idx| &sub[idx..]).unwrap_or(sub);
                            let quote = upgrade_id_by_name(sub)
                                .and_then(|uid| {
                                    let desc = UPGRADES[uid].base_desc;
                                    let start = desc.find("<q>")? + 3;
                                    let end = desc[start..].find("</q>")?;
                                    Some(&desc[start..start + end])
                                })
                                .unwrap_or("Click here to claim your fortune!");
                            format!("{num_part} : {quote}")
                        }
                    };
                    self.ticker_age = self.fps * 10.0;
                    self.ticker_n += 1;
                    return;
                }
            }
        }

        let mut list: Vec<String> = Vec::new();
        if self.cookies_earned < 5.0 {
            list.push("You feel like making cookies. But nobody wants to eat your cookies.".to_string());
        } else if self.cookies_earned < 50.0 {
            list.push("Your first batch goes in the trash. The neighborhood raccoon barely touches it.".to_string());
        } else if self.cookies_earned < 100.0 {
            list.push("Your family accepts to try some of your cookies.".to_string());
        } else if self.cookies_earned < 500.0 {
            list.push("Your cookies are popular in the neighborhood.".to_string());
        } else if self.cookies_earned < 1000.0 {
            list.push("People are starting to talk about your cookies.".to_string());
        } else if self.cookies_earned < 5000.0 {
            list.push("Your cookies are talked about for miles around.".to_string());
        } else if self.cookies_earned < 10_000.0 {
            list.push("Your cookies are renowned in the whole town!".to_string());
        } else {
            list.push("News : cookie factories linked to global warming!".to_string());
            list.push("News : nation worried as cookie production reaches unprecedented heights!".to_string());
            list.push(format!(
                "News : {}'s cookies rated \"pretty okay\" by leading biscuit critics.",
                self.bakery_name
            ));
            if self.buildings[1].amount > 0 {
                list.push("<q>Moist cookies.</q><sig>grandma</sig>".to_string());
                list.push("<q>We're nice grandmas.</q><sig>grandma</sig>".to_string());
            }
            if self.buildings[2].amount > 0 {
                list.push("News : cookie farms suspected of employing undeclared elderly workforce!".to_string());
            }
            if self.buildings[3].amount > 0 {
                list.push("News : chocolate mines found to cause earthquakes and sinkholes!".to_string());
            }
            if self.buildings[5].amount > 0 {
                list.push("News : cookies slowly creeping up their way as a competitor to traditional currency!".to_string());
            }
            if self.buildings[6].amount > 0 {
                list.push("News : recently-discovered chocolate temples now sparking new cookie-related cult!".to_string());
            }
            if self.buildings[7].amount > 0 {
                list.push("News : get your new charms and curses at the yearly National Spellcrafting Fair!".to_string());
            }
            if self.elder_wrath > 0 {
                list.push("News : strange grandmas spotted roaming the streets at night.".to_string());
            }
        }
        let idx = (self.rng.next_f64() * list.len() as f64).floor() as usize % list.len();
        self.ticker = list[idx].clone();
        self.ticker_age = self.fps * 10.0;
        self.ticker_n += 1;
    }

    pub fn click_ticker(&mut self) {
        self.ticker_clicks += 1;
        if self.window_w < 900.0 {
            self.win("Stifling the press");
        } else if self.ticker_clicks >= 50 {
            self.win("Tabloid addiction");
        }
        if let Some((kind, sub)) = self.ticker_effect.take() {
            let eff = if kind == "fortune" && (sub == "fortuneGC" || sub == "fortuneCPS") {
                sub.as_str()
            } else {
                kind.as_str()
            };
            match eff {
                "fortune" => {
                    self.unlock(&sub);
                    let icon = upgrade_id_by_name(&sub)
                        .map(|id| UPGRADES[id].icon)
                        .unwrap_or([29, 32]);
                    let msg = self.loc.t("You've unlocked a new upgrade.");
                    self.notify(&sub, &msg, icon, 0.0);
                    self.play_sound("snd/fortune.mp3", 1.0);
                }
                "fortuneGC" => {
                    self.fortune_gc = true;
                    let title = self.loc.t("Fortune!");
                    let desc = self.loc.t("A golden cookie has appeared.");
                    self.notify(&title, &desc, [10, 32], 0.0);
                    self.spawn_shimmer("golden", "", Some(false), false, false);
                    self.play_sound("snd/fortune.mp3", 1.0);
                }
                "fortuneCPS" => {
                    self.fortune_cps = true;
                    let gain = (self.cookies_ps * 60.0 * 60.0).min(self.cookies);
                    self.earn(gain);
                    let title = self.loc.t("Fortune!");
                    let desc = self
                        .loc
                        .t("You gain <b>one hour</b> of your CpS (capped at double your bank).");
                    self.notify(&title, &desc, [10, 32], 0.0);
                    self.play_sound("snd/fortune.mp3", 1.0);
                }
                _ => {}
            }
        } else {
            self.play_sound("snd/tick.mp3", 0.5);
        }
        self.get_new_ticker(true);
    }

    /* ========================================================================
       Open Sesame / Debug Tools (`main.js:15888-16015`)
       ======================================================================== */

    pub fn open_sesame(&mut self) {
        self.sesame = true;
        self.win("Cheated cookies taste awful");
        self.upgrades_to_rebuild = true;
    }

    pub fn set_all_upgrades(&mut self, on: bool) {
        self.popups_enabled = false;
        for id in 0..UPGRADES.len() {
            let u = &UPGRADES[id];
            if on {
                if u.pool == Pool::Toggle
                    || matches!(
                        u.name,
                        "Magic shenanigans" | "Occult obstruction" | "Glucose-charged air"
                    )
                {
                    continue;
                }
                self.earn_upgrade(id);
            } else {
                self.lock_id(id);
            }
        }
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
        self.popups_enabled = true;
    }

    pub fn set_all_achievs(&mut self, on: bool) {
        self.popups_enabled = false;
        for id in 0..ACHIEVEMENTS.len() {
            if on {
                if ACHIEVEMENTS[id].pool != AchievPool::Dungeon {
                    self.win_id(id);
                }
            } else {
                self.remove_achiev_id(id);
            }
        }
        self.recalculate_gains = true;
        self.popups_enabled = true;
    }

    pub fn remove_achiev_id(&mut self, id: usize) {
        if id < self.achievements.len() && self.achievements[id].won {
            self.achievements[id].won = false;
            if crate::state::counts_as_achiev_owned(ACHIEVEMENTS[id].pool) {
                self.achievements_owned = self.achievements_owned.saturating_sub(1);
            }
        }
    }

    pub fn remove_achiev(&mut self, name: &str) {
        if let Some(id) = achiev_id_by_name(name) {
            self.remove_achiev_id(id);
        }
    }

    pub fn get_all_debugs(&mut self) {
        self.popups_enabled = false;
        for id in 0..UPGRADES.len() {
            if UPGRADES[id].pool == Pool::Debug {
                self.earn_upgrade(id);
            }
        }
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
        self.popups_enabled = true;
    }

    pub fn max_specials(&mut self) {
        self.dragon_level = DRAGON_LEVELS.len() - 1;
        self.santa_level = 14;
        self.recalculate_gains = true;
    }

    pub fn ruin_the_fun(&mut self, silent: bool) {
        self.popups_enabled = false;
        self.set_all_upgrades(true);
        self.set_all_achievs(true);
        self.popups_enabled = false;
        self.earn(1e30);
        self.max_specials();
        self.next_research = 0;
        self.research_t = -1.0;
        for i in 0..self.buildings.len() {
            if self.buildings[i].level < 10 {
                self.buildings[i].level = 9;
                self.level_up_building(i, true);
            }
        }
        for u in &mut self.garden.unlocked_seeds {
            *u = true;
        }
        self.garden_get_unlocked_n();
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
        self.popups_enabled = true;
        if !silent {
            self.notify("Thou doth ruineth the fun!", "You're free. Free at last.", [11, 5], 0.0);
        }
    }

    pub fn sesame_reset(&mut self) {
        let name = self.bakery_name.clone();
        self.hard_reset_execute();
        self.bakery_name = name;
        self.win("Cheated cookies taste awful");
    }
}
