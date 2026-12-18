//! Exact Cookie Clicker v2.053 CpS, Click, Price, Prestige & Store Math (`main.js:3968-5185, 7791-9921`).

use crate::data::{
    Pool, PowerKind, TierId, BUILDINGS, COOKIE_UPGRADE_IDS, CPS_ACHIEVEMENTS, DRAGON_AURAS,
    DRAGON_LEVELS, EASTER_EGGS, GOLDEN_COOKIE_UPGRADE_IDS, GRANDMA_SYNERGIES, HALLOWEEN_DROPS,
    HEART_DROPS, KITTEN_UPGRADE_IDS, SANTA_DROPS, SEASONS, TIERS, UNSHACKLE_TIER_IDS, UPGRADES,
};
use crate::format::beautify;
use crate::prng::SeedRng;
use crate::state::{
    aura_id_by_name, counts_as_upgrade_owned, upgrade_id_by_name, GameState, HC_FACTOR,
    PRICE_INCREASE,
};

pub const SEASON_TRIGGER_BASE_PRICE: f64 = 1_000_000_000.0;

pub fn how_much_prestige(cookies: f64) -> f64 {
    if cookies <= 0.0 {
        return 0.0;
    }
    (cookies / 1_000_000_000_000.0).powf(1.0 / HC_FACTOR)
}

pub fn how_many_cookies_reset(chips: f64) -> f64 {
    if chips <= 0.0 {
        return 0.0;
    }
    chips.powf(HC_FACTOR) * 1_000_000_000_000.0
}

#[inline]
pub fn compute_cps(base: f64, mult_exp: u32, bonus: f64) -> f64 {
    base * 2.0_f64.powi(mult_exp as i32) + bonus
}

fn tier_unshackle_upgrade(tier: TierId) -> Option<usize> {
    let idx = match tier {
        TierId::Num(n) if (1..=15).contains(&n) => n as usize,
        _ => return None,
    };
    UNSHACKLE_TIER_IDS.get(idx).copied().flatten().map(|v| v as usize)
}

fn tier_unlock_threshold(tier: TierId) -> i32 {
    TIERS
        .iter()
        .find(|t| t.id == tier)
        .map(|t| t.unlock)
        .unwrap_or(-1)
}

fn tier_achiev_unlock(tier: TierId) -> i32 {
    TIERS
        .iter()
        .find(|t| t.id == tier)
        .map(|t| t.achiev_unlock)
        .unwrap_or(-1)
}

fn tier_price_mult(tier: TierId) -> f64 {
    TIERS
        .iter()
        .find(|t| t.id == tier)
        .map(|t| t.price)
        .unwrap_or(1.0)
}

impl GameState {
    pub fn has_aura(&self, name: &str) -> bool {
        let a1 = DRAGON_AURAS
            .get(self.dragon_aura)
            .map(|a| a.name)
            .unwrap_or("");
        let a2 = DRAGON_AURAS
            .get(self.dragon_aura2)
            .map(|a| a.name)
            .unwrap_or("");
        a1 == name || a2 == name
    }

    pub fn aura_mult(&self, name: &str) -> f64 {
        let mut n = 0.0;
        if self.has_aura(name) {
            n = 1.0;
        }
        if self.has_aura("Reality Bending") {
            if let Some(id) = aura_id_by_name(name) {
                if self.dragon_level >= id + 4 {
                    n += 0.1;
                }
            }
        }
        n
    }

    pub fn get_heavenly_multiplier(&self) -> f64 {
        let mut m = 0.0;
        if self.has("Heavenly chip secret") {
            m += 0.05;
        }
        if self.has("Heavenly cookie stand") {
            m += 0.20;
        }
        if self.has("Heavenly bakery") {
            m += 0.25;
        }
        if self.has("Heavenly confectionery") {
            m += 0.25;
        }
        if self.has("Heavenly key") {
            m += 0.25;
        }
        m *= 1.0 + self.aura_mult("Dragon God") * 0.05;
        if self.has("Lucky digit") {
            m *= 1.01;
        }
        if self.has("Lucky number") {
            m *= 1.01;
        }
        if self.has("Lucky payout") {
            m *= 1.01;
        }
        match self.has_god("creation") {
            1 => m *= 0.7,
            2 => m *= 0.8,
            3 => m *= 0.9,
            _ => {}
        }
        m
    }

    pub fn drop_rate_mult(&self) -> f64 {
        let mut rate = 1.0;
        if self.has("Green yeast digestives") {
            rate *= 1.03;
        }
        if self.has("Dragon teddy bear") {
            rate *= 1.03;
        }
        rate *= self.eff("itemDrops");
        rate *= 1.0 + self.aura_mult("Mind Over Matter") * 0.25;
        if self.has("Santa's bottomless bag") {
            rate *= 1.1;
        }
        if self.has("Cosmic beginner's luck") && !self.has("Heavenly chip secret") {
            rate *= 5.0;
        }
        rate
    }

    pub fn get_veil_defense(&self) -> f64 {
        let mut n = 0.0;
        if self.has("Reinforced membrane") {
            n += 0.1;
        }
        if self.has("Delicate touch") {
            n += 0.1;
        }
        if self.has("Steadfast murmur") {
            n += 0.1;
        }
        if self.has("Glittering edge") {
            n += 0.1;
        }
        n
    }

    pub fn get_veil_boost(&self) -> f64 {
        let mut n = 0.5;
        if self.has("Reinforced membrane") {
            n += 0.1;
        }
        if self.has("Delicate touch") {
            n += 0.05;
        }
        if self.has("Steadfast murmur") {
            n += 0.05;
        }
        if self.has("Glittering edge") {
            n += 0.05;
        }
        n
    }

    pub fn lose_shimmering_veil(&mut self, context: &str) {
        if !self.has("Shimmering veil") {
            return;
        }
        if !self.has("Shimmering veil [off]") && self.has("Shimmering veil [on]") {
            return;
        }
        if self.has("Reinforced membrane") {
            let mut rng = match context {
                "shimmer" => SeedRng::from_seed(&format!(
                    "{}/{}",
                    self.seed,
                    self.golden_clicks + self.reindeer_clicked
                )),
                "click" => SeedRng::from_seed(&format!("{}/{}", self.seed, self.cookie_clicks)),
                _ => SeedRng::from_entropy(),
            };
            if rng.next_f64() < self.get_veil_defense() {
                let msg = self
                    .loc
                    .t("The reinforced membrane protects the shimmering veil.");
                self.notify(&msg, "", [7, 10], 0.0);
                self.win("Thick-skinned");
                return;
            }
        }
        if let Some(on_id) = upgrade_id_by_name("Shimmering veil [on]") {
            self.upgrades[on_id].bought = true;
        }
        self.lock("Shimmering veil [off]");
        self.unlock("Shimmering veil [off]");
        let msg = self.loc.t("The shimmering veil disappears...");
        self.notify(&msg, "", [9, 10], 0.0);
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
        self.play_sound("snd/spellFail.mp3", 0.75);
    }

    pub fn get_pledge_duration(&self) -> f64 {
        self.fps * 60.0 * if self.has("Sacrificial rolling pins") { 60.0 } else { 30.0 }
    }

    pub fn get_season_duration(&self) -> f64 {
        self.fps * 60.0 * 60.0 * 24.0
    }

    pub fn get_how_many_eggs(&self) -> u32 {
        EASTER_EGGS
            .iter()
            .filter(|&&n| self.has(n))
            .count() as u32
    }

    pub fn get_how_many_santa_drops(&self) -> u32 {
        SANTA_DROPS.iter().filter(|&&n| self.has(n)).count() as u32
    }

    pub fn get_how_many_halloween_drops(&self) -> u32 {
        HALLOWEEN_DROPS.iter().filter(|&&n| self.has(n)).count() as u32
    }

    pub fn get_how_many_heart_drops(&self) -> u32 {
        HEART_DROPS.iter().filter(|&&n| self.has(n)).count() as u32
    }

    /// Minigame combined effect lookup (`Game.eff(name)`).
    pub fn eff(&self, name: &str) -> f64 {
        if !self.is_minigame_ready(2) {
            return 1.0;
        }
        let e = &self.garden.effs;
        match name {
            "cps" => e.cps,
            "click" => e.click,
            "cursorCps" => e.cursor_cps,
            "grandmaCps" => e.grandma_cps,
            "goldenCookieGain" => e.golden_cookie_gain,
            "goldenCookieFreq" => e.golden_cookie_freq,
            "goldenCookieDur" => e.golden_cookie_dur,
            "goldenCookieEffDur" => e.golden_cookie_eff_dur,
            "wrathCookieGain" => e.wrath_cookie_gain,
            "wrathCookieFreq" => e.wrath_cookie_freq,
            "wrathCookieDur" => e.wrath_cookie_dur,
            "wrathCookieEffDur" => e.wrath_cookie_eff_dur,
            "reindeerGain" => e.reindeer_gain,
            "reindeerFreq" => e.reindeer_freq,
            "reindeerDur" => e.reindeer_dur,
            "itemDrops" => e.item_drops,
            "milk" => e.milk,
            "wrinklerSpawn" => e.wrinkler_spawn,
            "wrinklerEat" => e.wrinkler_eat,
            "upgradeCost" => e.upgrade_cost,
            "buildingCost" => e.building_cost,
            _ => 1.0,
        }
    }

    pub fn get_tiered_cps_mult(&self, bid: usize) -> f64 {
        let def = &BUILDINGS[bid];
        let mut mult = 1.0;
        for &(tier_id, uid_u16) in def.tiered_upgrades {
            let uid = uid_u16 as usize;
            let is_special = matches!(
                tier_id,
                TierId::Synergy1 | TierId::Synergy2 | TierId::Fortune | TierId::Num(0)
            );
            if !is_special && self.has_id(uid) {
                let mut tier_mult = 2.0;
                if self.ascension_mode != 1 {
                    if let (Some(b_unsh), Some(t_unsh)) = (
                        def.unshackle_upgrade.map(|v| v as usize),
                        tier_unshackle_upgrade(tier_id),
                    ) {
                        if self.has_id(b_unsh) && self.has_id(t_unsh) {
                            tier_mult += if bid == 1 {
                                0.5
                            } else {
                                (20 - bid) as f64 * 0.1
                            };
                        }
                    }
                }
                mult *= tier_mult;
            }
        }
        for &(uid_u16, t1_u8, t2_u8) in def.synergies {
            let uid = uid_u16 as usize;
            let t1 = t1_u8 as usize;
            let t2 = t2_u8 as usize;
            if self.has_id(uid) {
                if t1 == bid {
                    mult *= 1.0 + 0.05 * self.buildings[t2].amount as f64;
                } else if t2 == bid {
                    mult *= 1.0 + 0.001 * self.buildings[t1].amount as f64;
                }
            }
        }
        if let Some(f_uid) = def.fortune_upgrade {
            if self.has_id(f_uid as usize) {
                mult *= 1.07;
            }
        }
        if let Some(g_uid) = def.grandma_upgrade {
            if self.has_id(g_uid as usize) {
                mult *= 1.0
                    + (self.buildings[1].amount as f64) * 0.01 * (1.0 / (bid as f64 - 1.0));
            }
        }
        mult
    }

    pub fn building_cps(&self, bid: usize) -> f64 {
        match bid {
            0 => {
                // Cursor
                let mut add = 0.0;
                if self.has("Thousand fingers") {
                    add += 0.1;
                }
                if self.has("Million fingers") {
                    add *= 5.0;
                }
                if self.has("Billion fingers") {
                    add *= 10.0;
                }
                if self.has("Trillion fingers") {
                    add *= 20.0;
                }
                if self.has("Quadrillion fingers") {
                    add *= 20.0;
                }
                if self.has("Quintillion fingers") {
                    add *= 20.0;
                }
                if self.has("Sextillion fingers") {
                    add *= 20.0;
                }
                if self.has("Septillion fingers") {
                    add *= 20.0;
                }
                if self.has("Octillion fingers") {
                    add *= 20.0;
                }
                if self.has("Nonillion fingers") {
                    add *= 20.0;
                }
                if self.has("Decillion fingers") {
                    add *= 20.0;
                }
                if self.has("Undecillion fingers") {
                    add *= 20.0;
                }
                if self.has("Unshackled cursors") {
                    add *= 25.0;
                }
                let num: u32 = self
                    .buildings
                    .iter()
                    .skip(1)
                    .map(|b| b.amount)
                    .sum();
                add *= num as f64;
                let mut mult = 1.0;
                mult *= self.get_tiered_cps_mult(0);
                mult *= self.eff("cursorCps");
                let exp = self.has("Reinforced index finger") as u32
                    + self.has("Carpal tunnel prevention cream") as u32
                    + self.has("Ambidextrous") as u32;
                compute_cps(0.1, exp, add) * mult
            }
            1 => {
                // Grandma
                let mut mult = 1.0;
                for &gname in GRANDMA_SYNERGIES {
                    if self.has(gname) {
                        mult *= 2.0;
                    }
                }
                if self.has("Bingo center/Research facility") {
                    mult *= 4.0;
                }
                if self.has("Ritual rolling pins") {
                    mult *= 2.0;
                }
                if self.has("Naughty list") {
                    mult *= 2.0;
                }
                if self.has("Elderwort biscuits") {
                    mult *= 1.02;
                }
                mult *= self.eff("grandmaCps");
                if self.has("Cat ladies") {
                    for &kid in KITTEN_UPGRADE_IDS {
                        if self.has_id(kid as usize) {
                            mult *= 1.29;
                        }
                    }
                }
                mult *= self.get_tiered_cps_mult(1);
                let mut add = 0.0;
                if self.has("One mind") {
                    add += self.buildings[1].amount as f64 * 0.02;
                }
                if self.has("Communal brainsweep") {
                    add += self.buildings[1].amount as f64 * 0.02;
                }
                if self.has("Elder Pact") {
                    add += self.buildings[10].amount as f64 * 0.05;
                }
                let num: u32 = self
                    .buildings
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != 1)
                    .map(|(_, b)| b.amount)
                    .sum();
                mult *= 1.0 + self.aura_mult("Elder Battalion") * 0.01 * num as f64;
                (BUILDINGS[1].base_cps + add) * mult
            }
            _ => BUILDINGS[bid].base_cps * self.get_tiered_cps_mult(bid),
        }
    }

    pub fn cookie_upgrade_power(&self, uid: usize) -> f64 {
        let u = &UPGRADES[uid];
        match u.power_kind {
            PowerKind::Fixed => u.power,
            PowerKind::HeartBiscuit => {
                let mut pow = if self.has("Starlove") { 3.0 } else { 2.0 };
                match self.has_god("seasons") {
                    1 => pow *= 1.3,
                    2 => pow *= 1.2,
                    3 => pow *= 1.1,
                    _ => {}
                }
                pow
            }
            PowerKind::SugarCrystalCookies => {
                let mut n = 5.0;
                for b in &self.buildings {
                    if b.level >= 10 {
                        n += 1.0;
                    }
                }
                n
            }
        }
    }

    pub fn mouse_cps(&self) -> f64 {
        let mut add = 0.0;
        if self.has("Thousand fingers") {
            add += 0.1;
        }
        if self.has("Million fingers") {
            add *= 5.0;
        }
        if self.has("Billion fingers") {
            add *= 10.0;
        }
        if self.has("Trillion fingers") {
            add *= 20.0;
        }
        if self.has("Quadrillion fingers") {
            add *= 20.0;
        }
        if self.has("Quintillion fingers") {
            add *= 20.0;
        }
        if self.has("Sextillion fingers") {
            add *= 20.0;
        }
        if self.has("Septillion fingers") {
            add *= 20.0;
        }
        if self.has("Octillion fingers") {
            add *= 20.0;
        }
        if self.has("Nonillion fingers") {
            add *= 20.0;
        }
        if self.has("Decillion fingers") {
            add *= 20.0;
        }
        if self.has("Undecillion fingers") {
            add *= 20.0;
        }
        if self.has("Unshackled cursors") {
            add *= 25.0;
        }
        let num: u32 = self.buildings.iter().skip(1).map(|b| b.amount).sum();
        add *= num as f64;

        for mouse_upg in [
            "Plastic mouse",
            "Iron mouse",
            "Titanium mouse",
            "Adamantium mouse",
            "Unobtainium mouse",
            "Eludium mouse",
            "Wishalloy mouse",
            "Fantasteel mouse",
            "Nevercrack mouse",
            "Armythril mouse",
            "Technobsidian mouse",
            "Plasmarble mouse",
            "Miraculite mouse",
            "Aetherice mouse",
            "Omniplast mouse",
            "Fortune #104",
        ] {
            if self.has(mouse_upg) {
                add += self.cookies_ps * 0.01;
            }
        }

        let mut mult = 1.0;
        if self.has("Santa's helpers") {
            mult *= 1.1;
        }
        if self.has("Cookie egg") {
            mult *= 1.1;
        }
        if self.has("Halo gloves") {
            mult *= 1.1;
        }
        if self.has("Dragon claw") {
            mult *= 1.03;
        }
        if self.has("Aura gloves") {
            let cap = if self.has("Luminous gloves") { 20 } else { 10 };
            mult *= 1.0 + 0.05 * self.buildings[0].level.min(cap) as f64;
        }
        mult *= self.eff("click");
        match self.has_god("labor") {
            1 => mult *= 1.15,
            2 => mult *= 1.1,
            3 => mult *= 1.05,
            _ => {}
        }
        for b in self.buffs.values() {
            if let Some(mc) = b.mult_click {
                mult *= mc;
            }
        }
        mult *= 1.0 + self.aura_mult("Dragon Cursor") * 0.05;

        let exp = self.has("Reinforced index finger") as u32
            + self.has("Carpal tunnel prevention cream") as u32
            + self.has("Ambidextrous") as u32;
        let mut out = mult * compute_cps(1.0, exp, add);
        if let Some(cf) = self.has_buff("Cursed finger") {
            if let Some(pow) = cf.power {
                out = pow;
            }
        }
        out
    }

    /// Exact port of `Game.CalculateGains` (`main.js:4934-5172`).
    pub fn calculate_gains(&mut self) {
        let now = self.current_time_ms();
        self.cookies_ps = 0.0;
        let mut mult = 1.0;

        if self.ascension_mode != 1 {
            mult += self.prestige * 0.01 * self.heavenly_power * self.get_heavenly_multiplier();
        }
        mult *= self.eff("cps");
        if self.has("Heralds") && self.ascension_mode != 1 {
            mult *= 1.0 + 0.01 * self.heralds;
        }

        for &uid in COOKIE_UPGRADE_IDS {
            let id = uid as usize;
            if self.has_id(id) {
                mult *= 1.0 + self.cookie_upgrade_power(id) * 0.01;
            }
        }

        if self.has("Specialized chocolate chips") {
            mult *= 1.01;
        }
        if self.has("Designer cocoa beans") {
            mult *= 1.02;
        }
        if self.has("Underworld ovens") {
            mult *= 1.03;
        }
        if self.has("Exotic nuts") {
            mult *= 1.04;
        }
        if self.has("Arcane sugar") {
            mult *= 1.05;
        }

        if self.has("Increased merriness") {
            mult *= 1.15;
        }
        if self.has("Improved jolliness") {
            mult *= 1.15;
        }
        if self.has("A lump of coal") {
            mult *= 1.01;
        }
        if self.has("An itchy sweater") {
            mult *= 1.01;
        }
        if self.has("Santa's dominion") {
            mult *= 1.2;
        }

        if self.has("Fortune #100") {
            mult *= 1.01;
        }
        if self.has("Fortune #101") {
            mult *= 1.07;
        }
        if self.has("Dragon scale") {
            mult *= 1.03;
        }

        let mut build_mult = 1.0;
        match self.has_god("asceticism") {
            1 => mult *= 1.15,
            2 => mult *= 1.1,
            3 => mult *= 1.05,
            _ => {}
        }
        match self.has_god("ages") {
            1 => mult *= 1.0 + 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 3.0)) * std::f64::consts::PI * 2.0).sin(),
            2 => mult *= 1.0 + 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 12.0)) * std::f64::consts::PI * 2.0).sin(),
            3 => mult *= 1.0 + 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 24.0)) * std::f64::consts::PI * 2.0).sin(),
            _ => {}
        }
        match self.has_god("decadence") {
            1 => build_mult *= 0.93,
            2 => build_mult *= 0.95,
            3 => build_mult *= 0.98,
            _ => {}
        }
        match self.has_god("industry") {
            1 => build_mult *= 1.1,
            2 => build_mult *= 1.06,
            3 => build_mult *= 1.03,
            _ => {}
        }
        match self.has_god("labor") {
            1 => build_mult *= 0.97,
            2 => build_mult *= 0.98,
            3 => build_mult *= 0.99,
            _ => {}
        }

        if self.has("Santa's legacy") {
            mult *= 1.0 + (self.santa_level + 1) as f64 * 0.03;
        }

        self.update_milk_progress();
        let mut milk_mult = 1.0;
        if self.has("Santa's milk and cookies") {
            milk_mult *= 1.05;
        }
        milk_mult *= 1.0 + self.aura_mult("Breath of Milk") * 0.05;
        match self.has_god("mother") {
            1 => milk_mult *= 1.1,
            2 => milk_mult *= 1.05,
            3 => milk_mult *= 1.03,
            _ => {}
        }
        milk_mult *= self.eff("milk");

        let mut cat_mult = 1.0;
        let mp = self.milk_progress;
        for &(name, factor) in &[
            ("Kitten helpers", 0.1),
            ("Kitten workers", 0.125),
            ("Kitten engineers", 0.15),
            ("Kitten overseers", 0.175),
            ("Kitten managers", 0.2),
            ("Kitten accountants", 0.2),
            ("Kitten specialists", 0.2),
            ("Kitten experts", 0.2),
            ("Kitten consultants", 0.2),
            ("Kitten assistants to the regional manager", 0.175),
            ("Kitten marketeers", 0.15),
            ("Kitten analysts", 0.125),
            ("Kitten executives", 0.115),
            ("Kitten admins", 0.11),
            ("Kitten strategists", 0.105),
            ("Kitten angels", 0.1),
            ("Fortune #103", 0.05),
        ] {
            if self.has(name) {
                cat_mult *= 1.0 + mp * factor * milk_mult;
            }
        }
        self.kitten_mult = cat_mult;

        let has_milkhelp = self.has("Milkhelp&reg; lactose intolerance relief tablets");
        for i in 0..self.buildings.len() {
            let mut stored = self.building_cps(i);
            if self.ascension_mode != 1 {
                stored *= (1.0 + self.buildings[i].level as f64 * 0.01) * build_mult;
            }
            if i == 1 && has_milkhelp {
                stored *= 1.0 + 0.05 * self.milk_progress * milk_mult;
            }
            let total = self.buildings[i].amount as f64 * stored;
            self.buildings[i].stored_cps = stored;
            self.buildings[i].stored_total_cps = total;
            self.cookies_ps += total;
        }
        self.building_cps = self.cookies_ps;

        if self.has("\"egg\"") {
            self.cookies_ps += 9.0;
        }

        mult *= cat_mult;

        let mut egg_mult = 1.0;
        for egg_name in [
            "Chicken egg",
            "Duck egg",
            "Turkey egg",
            "Quail egg",
            "Robin egg",
            "Ostrich egg",
            "Cassowary egg",
            "Salmon roe",
            "Frogspawn",
            "Shark egg",
            "Turtle egg",
            "Ant larva",
        ] {
            if self.has(egg_name) {
                egg_mult *= 1.01;
            }
        }
        if self.has("Century egg") {
            let day = (((now - self.start_date) / 1000.0 / 10.0).floor() * 10.0 / 60.0 / 60.0 / 24.0)
                .clamp(0.0, 100.0);
            egg_mult *= 1.0 + (1.0 - (1.0 - day / 100.0).powi(3)) * 0.1;
        }
        self.egg_mult = egg_mult;
        mult *= egg_mult;

        if self.has("Sugar baking") {
            mult *= 1.0 + self.lumps.max(0.0).min(100.0) * 0.01;
        }

        mult *= 1.0 + self.aura_mult("Radiant Appetite");

        let raw_cookies_ps = self.cookies_ps * mult;
        for &(thresh, aid) in CPS_ACHIEVEMENTS {
            if raw_cookies_ps >= thresh {
                self.win_id(aid as usize);
            }
        }
        self.cookies_ps_raw = raw_cookies_ps;
        if raw_cookies_ps > self.cookies_ps_raw_highest {
            self.cookies_ps_raw_highest = raw_cookies_ps;
        }

        let golden_n = self
            .shimmers
            .iter()
            .filter(|s| s.kind == "golden" && !s.no_count)
            .count();
        let df_aura = self.aura_mult("Dragon's Fortune");
        for _ in 0..golden_n {
            mult *= 1.0 + df_aura * 1.23;
        }

        let lname = self.bakery_name.to_lowercase();
        if lname == "orteil" {
            mult *= 0.99;
        } else if lname == "ortiel" {
            mult *= 0.98;
        }

        let sucking = self.wrinklers.iter().filter(|w| w.phase == 2).count();
        let mut suck_rate = 1.0 / 20.0;
        suck_rate *= self.eff("wrinklerEat");
        suck_rate *= 1.0 + self.aura_mult("Dragon Guts") * 0.2;
        self.cps_sucked = (sucking as f64 * suck_rate).min(1.0);

        if self.has("Elder Covenant") {
            mult *= 0.95;
        }
        if self.has("Golden switch [off]") {
            let mut gs_mult = 1.5;
            if self.has("Residual luck") {
                for &gid in GOLDEN_COOKIE_UPGRADE_IDS {
                    if self.has_id(gid as usize) {
                        gs_mult += 0.1;
                    }
                }
            }
            mult *= gs_mult;
        }
        if self.has("Shimmering veil [off]") {
            mult *= 1.0 + self.get_veil_boost();
        }
        if self.has("Magic shenanigans") {
            mult *= 1000.0;
        }
        if self.has("Occult obstruction") {
            mult *= 0.0;
        }

        self.unbuffed_cps = self.cookies_ps * mult;

        for b in self.buffs.values() {
            if let Some(mc) = b.mult_cps {
                mult *= mc;
            }
        }

        self.global_cps_mult = mult;
        self.cookies_ps *= self.global_cps_mult;
        self.computed_mouse_cps = self.mouse_cps();
        self.compute_lump_times();
        self.recalculate_gains = false;
    }

    /* ========================================================================
       Building Pricing & Buy/Sell
       ======================================================================== */

    pub fn modify_building_price(&self, bid: usize, mut price: f64) -> f64 {
        if self.has("Season savings") {
            price *= 0.99;
        }
        if self.has("Santa's dominion") {
            price *= 0.99;
        }
        if self.has("Faberge egg") {
            price *= 0.99;
        }
        if self.has("Divine discount") {
            price *= 0.99;
        }
        if self.has("Fortune #100") {
            price *= 0.99;
        }
        price *= 1.0 - self.aura_mult("Fierce Hoarder") * 0.02;
        if self.has_buff("Everything must go").is_some() {
            price *= 0.95;
        }
        if self.has_buff("Crafty pixies").is_some() {
            price *= 0.98;
        }
        if self.has_buff("Nasty goblins").is_some() {
            price *= 1.02;
        }
        if let Some(fid) = BUILDINGS[bid].fortune_upgrade {
            if self.has_id(fid as usize) {
                price *= 0.93;
            }
        }
        price *= self.eff("buildingCost");
        match self.has_god("creation") {
            1 => price *= 0.93,
            2 => price *= 0.95,
            3 => price *= 0.98,
            _ => {}
        }
        price
    }

    pub fn get_building_price(&self, bid: usize) -> f64 {
        let b = &self.buildings[bid];
        let exp = b.amount.saturating_sub(b.free) as i32;
        let price = BUILDINGS[bid].base_price * PRICE_INCREASE.powi(exp);
        self.modify_building_price(bid, price).ceil()
    }

    pub fn get_building_sum_price(&self, bid: usize, amount: i32) -> f64 {
        let count = if amount <= 0 { 1 } else { amount as u32 };
        let b = &self.buildings[bid];
        let base = BUILDINGS[bid].base_price;
        let mut price = 0.0;
        for i in b.amount..(b.amount + count) {
            let exp = i.saturating_sub(b.free) as i32;
            price += base * PRICE_INCREASE.powi(exp);
        }
        self.modify_building_price(bid, price).ceil()
    }

    pub fn get_building_sell_multiplier(&self) -> f64 {
        0.25 * (1.0 + self.aura_mult("Earth Shatterer"))
    }

    pub fn get_building_reverse_sum_price(&self, bid: usize, amount: i32) -> f64 {
        let b = &self.buildings[bid];
        let count = if amount < 0 { b.amount } else { (amount as u32).min(b.amount) };
        let base = BUILDINGS[bid].base_price;
        let start = b.amount.saturating_sub(count);
        let mut price = 0.0;
        for i in start..b.amount {
            let exp = i.saturating_sub(b.free) as i32;
            price += base * PRICE_INCREASE.powi(exp);
        }
        let price = self.modify_building_price(bid, price) * self.get_building_sell_multiplier();
        price.ceil()
    }

    pub fn refresh_building(&mut self, bid: usize) {
        self.buildings[bid].price = self.get_building_price(bid);
        self.buildings[bid].bulk_price = if self.buy_mode == 1 {
            self.get_building_sum_price(bid, self.buy_bulk)
        } else if self.buy_bulk == -1 {
            self.get_building_reverse_sum_price(bid, 1000)
        } else {
            self.get_building_reverse_sum_price(bid, self.buy_bulk)
        };
    }

    pub fn refresh_store(&mut self) {
        for i in 0..self.buildings.len() {
            self.refresh_building(i);
        }
        self.store_to_refresh = false;
    }

    pub fn store_bulk_button(&mut self, id: i32) {
        match id {
            0 => self.buy_mode = 1,
            1 => self.buy_mode = -1,
            2 => self.buy_bulk = 1,
            3 => self.buy_bulk = 10,
            4 => self.buy_bulk = 100,
            5 => self.buy_bulk = -1,
            _ => {}
        }
        if self.buy_mode == 1 && self.buy_bulk == -1 {
            self.buy_bulk = 100;
        }
        self.store_to_refresh = true;
        self.refresh_store();
        if id != -1 {
            self.play_sound("snd/tick.mp3", 1.0);
        }
    }

    pub fn unlock_tiered(&mut self, bid: usize) {
        let amt = self.buildings[bid].amount as i32;
        let def = &BUILDINGS[bid];
        for &(tier_id, uid_u16) in def.tiered_upgrades {
            let thr = tier_unlock_threshold(tier_id);
            if thr != -1 && amt >= thr {
                self.unlock_id(uid_u16 as usize);
            }
        }
        for &(tier_num, aid_u16) in def.tiered_achievs {
            let thr = tier_achiev_unlock(TierId::Num(tier_num));
            if thr > 0 && amt >= thr {
                self.win_id(aid_u16 as usize);
            }
        }
        for &(uid_u16, t1_u8, t2_u8) in def.synergies {
            let uid = uid_u16 as usize;
            let syn = &UPGRADES[uid];
            let req = match syn.tier {
                TierId::Synergy1 => "Synergies Vol. I",
                TierId::Synergy2 => "Synergies Vol. II",
                _ => continue,
            };
            let thr = tier_unlock_threshold(syn.tier);
            if self.has(req)
                && self.buildings[t1_u8 as usize].amount as i32 >= thr
                && self.buildings[t2_u8 as usize].amount as i32 >= thr
            {
                self.unlock_id(uid);
            }
        }
    }

    pub fn building_buy_function(&mut self, bid: usize) {
        let amt = self.buildings[bid].amount;
        if bid == 0 {
            if amt >= 1 {
                self.unlock("Reinforced index finger");
                self.unlock("Carpal tunnel prevention cream");
            }
            if amt >= 10 {
                self.unlock("Ambidextrous");
            }
            for &(thr, name) in &[
                (25, "Thousand fingers"),
                (50, "Million fingers"),
                (100, "Billion fingers"),
                (150, "Trillion fingers"),
                (200, "Quadrillion fingers"),
                (250, "Quintillion fingers"),
                (300, "Sextillion fingers"),
                (350, "Septillion fingers"),
                (400, "Octillion fingers"),
                (450, "Nonillion fingers"),
                (500, "Decillion fingers"),
                (550, "Undecillion fingers"),
            ] {
                if amt >= thr {
                    self.unlock(name);
                }
            }
            for &(thr, name) in &[
                (1, "Click"),
                (2, "Double-click"),
                (50, "Mouse wheel"),
                (100, "Of Mice and Men"),
                (200, "The Digital"),
                (300, "Extreme polydactyly"),
                (400, "Dr. T"),
                (500, "Thumbs, phalanges, metacarpals"),
                (600, "With her finger and her thumb"),
                (700, "Gotta hand it to you"),
                (800, "The devil's workshop"),
                (900, "All on deck"),
                (1000, "A round of applause"),
            ] {
                if amt >= thr {
                    self.win(name);
                }
            }
        } else {
            self.unlock_tiered(bid);
            // Unlock Grandma synergy when owning >= 15 of building >= 2 and >= 1 Grandma
            if bid >= 2 && amt >= crate::state::SPECIAL_GRANDMA_UNLOCK && self.buildings[1].amount >= 1 {
                if let Some(g_uid) = BUILDINGS[bid].grandma_upgrade {
                    self.unlock_id(g_uid as usize);
                }
            }
        }
    }

    pub fn buy_building(&mut self, bid: usize, amount_arg: Option<i32>) -> u32 {
        if self.buy_mode == -1 && amount_arg.is_none() {
            self.sell_building(bid, Some(self.buy_bulk));
            return 0;
        }
        let mut amount = amount_arg.unwrap_or(self.buy_bulk);
        if amount == -1 {
            amount = 1000;
        }
        let mut bought = 0u32;
        for _ in 0..amount {
            let price = self.get_building_price(bid);
            if self.cookies >= price {
                bought += 1;
                self.spend(price);
                self.buildings[bid].amount += 1;
                self.buildings[bid].bought += 1;
                self.buildings[bid].unlocked = true;
                if self.buildings[bid].amount > self.buildings[bid].highest {
                    self.buildings[bid].highest = self.buildings[bid].amount;
                }
                self.buildings_owned += 1;
                self.buildings[bid].price = self.get_building_price(bid);
                self.building_buy_function(bid);
                self.recalculate_gains = true;
            } else {
                break;
            }
        }
        if bought > 0 {
            let s = (self.rng.next_f64() * 4.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/buy{s}.mp3"), 0.75);
            self.refresh_building(bid);
        }
        bought
    }

    pub fn sell_building(&mut self, bid: usize, amount_arg: Option<i32>) -> u32 {
        let mut amount = amount_arg.unwrap_or(self.buy_bulk);
        if amount == -1 {
            amount = self.buildings[bid].amount as i32;
        }
        let mut sold = 0u32;
        for _ in 0..amount {
            if self.buildings[bid].amount == 0 {
                break;
            }
            let price = (self.get_building_price(bid) * self.get_building_sell_multiplier()).floor();
            sold += 1;
            self.cookies += price;
            if self.cookies > self.cookies_earned {
                self.cookies_earned = self.cookies;
            }
            self.buildings[bid].amount -= 1;
            self.buildings_owned = self.buildings_owned.saturating_sub(1);
            self.buildings[bid].price = self.get_building_price(bid);
            if bid == 1 {
                self.win("Just wrong");
                if self.buildings[1].amount == 0 {
                    self.lock("Elder Pledge");
                    self.pop_all_wrinklers();
                    self.pledge_t = 0.0;
                }
            }
            self.recalculate_gains = true;
        }
        if sold > 0 {
            // Godzamok ('ruin') Devastation buff!
            let god_lvl = self.has_god("ruin");
            if god_lvl > 0 {
                let delta = match god_lvl {
                    1 => sold as f64 * 0.01,
                    2 => sold as f64 * 0.005,
                    3 => sold as f64 * 0.0025,
                    _ => 0.0,
                };
                if let Some(old) = self.has_buff_mut("Devastation") {
                    if let Some(mc) = old.mult_click.as_mut() {
                        *mc += delta;
                    }
                } else {
                    self.gain_buff("devastation", 10.0, 1.0 + delta, 0.0, 0.0);
                }
            }
            // Dragon Orbs aura (`main.js:7902-7916`): selling your highest owned building
            // with no golden cookies on screen and no active buffs has a 10% * auraMult chance
            // to summon a golden cookie!
            let active_golden = self.golden_count();
            let orbs = self.aura_mult("Dragon Orbs");
            if active_golden == 0 && orbs > 0.0 && self.buffs.is_empty() {
                let mut highest_bid: Option<usize> = None;
                for i in 0..self.buildings.len() {
                    if self.buildings[i].amount > 0 {
                        highest_bid = Some(i);
                    }
                }
                if highest_bid == Some(bid) && self.rng.next_f64() < orbs * 0.1 {
                    self.spawn_shimmer("golden", "", None, false, false);
                    let title = self.loc.t("Dragon Orbs!");
                    let desc = self.loc.t("Wish granted. Golden cookie spawned.");
                    self.notify(&title, &desc, [33, 25], 0.0);
                }
            }
            let s = (self.rng.next_f64() * 4.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/sell{s}.mp3"), 0.75);
            self.refresh_building(bid);
        }
        sold
    }

    pub fn sacrifice_building(&mut self, bid: usize, amount: i32) -> u32 {
        let count = if amount < 0 {
            self.buildings[bid].amount
        } else {
            (amount as u32).min(self.buildings[bid].amount)
        };
        for _ in 0..count {
            self.buildings[bid].amount -= 1;
            self.buildings_owned = self.buildings_owned.saturating_sub(1);
            self.buildings[bid].price = self.get_building_price(bid);
            if bid == 1 {
                self.win("Just wrong");
                if self.buildings[1].amount == 0 {
                    self.lock("Elder Pledge");
                    self.pop_all_wrinklers();
                    self.pledge_t = 0.0;
                }
            }
            self.recalculate_gains = true;
        }
        if count > 0 {
            self.refresh_building(bid);
        }
        count
    }

    pub fn get_free_building(&mut self, bid: usize, amount: u32) {
        self.buildings[bid].amount += amount;
        self.buildings[bid].bought += amount;
        self.buildings[bid].free += amount;
        self.buildings[bid].unlocked = true;
        if self.buildings[bid].amount > self.buildings[bid].highest {
            self.buildings[bid].highest = self.buildings[bid].amount;
        }
        self.buildings_owned += amount;
        self.refresh_building(bid);
    }

    /* ========================================================================
       Upgrade Pricing, Buying & Vault
       ======================================================================== */

    pub fn upgrade_raw_price(&self, uid: usize) -> f64 {
        let u = &UPGRADES[uid];
        // Synergy upgrades
        if matches!(u.tier, TierId::Synergy1 | TierId::Synergy2) {
            if let (Some(t1), Some(t2)) = (u.building_tie1, u.building_tie2) {
                let p = (BUILDINGS[t1 as usize].base_price * 10.0 + BUILDINGS[t2 as usize].base_price)
                    * tier_price_mult(u.tier);
                return p * if self.has("Chimera") { 0.98 } else { 1.0 };
            }
        }
        match uid {
            // Elder Pledge
            74 => 8.0_f64.powi((self.pledges + 2).min(14) as i32),
            // Santa drops (153..=166)
            153..=166 => 3.0_f64.powi(self.santa_level as i32) * 2525.0,
            // Season triggers
            182..=185 | 209 => {
                let mut m = 1.0;
                match self.has_god("seasons") {
                    1 => m *= 2.0,
                    2 => m *= 1.5,
                    3 => m *= 1.25,
                    _ => {}
                }
                SEASON_TRIGGER_BASE_PRICE
                    + self.unbuffed_cps * 60.0 * 1.5_f64.powi(self.season_uses as i32) * m
            }
            // Common Easter eggs
            210..=221 => 2.0_f64.powi(self.get_how_many_eggs() as i32) * 999.0,
            // Rare Easter eggs
            222..=229 => 3.0_f64.powi(self.get_how_many_eggs() as i32) * 999.0,
            // Golden switch
            331 | 332 => self.cookies_ps * 60.0 * 60.0,
            // Garden drops (cost * cookiesPs * 60)
            470..=476 => u.base_price * self.cookies_ps * 60.0,
            // Shimmering veil [off]
            563 => self.unbuffed_cps * 60.0 * 60.0 * 24.0,
            // Fortunes #100..#104
            638..=642 => u.base_price.min(self.unbuffed_cps * 60.0 * 60.0 * 24.0),
            // Dragon drops
            648..=651 => {
                let mult = if self.dragon_level < DRAGON_LEVELS.len() - 1 {
                    1.0
                } else {
                    0.1
                };
                self.unbuffed_cps * 60.0 * 30.0 * mult
            }
            _ => u.base_price,
        }
    }

    pub fn upgrade_price(&self, uid: usize) -> f64 {
        let u = &UPGRADES[uid];
        let mut price = self.upgrade_raw_price(uid);
        if price == 0.0 {
            return 0.0;
        }
        if u.pool != Pool::Prestige {
            if self.has("Toy workshop") {
                price *= 0.95;
            }
            if self.has("Five-finger discount") {
                price *= 0.99_f64.powf(self.buildings[0].amount as f64 / 100.0);
            }
            if self.has("Santa's dominion") {
                price *= 0.98;
            }
            if self.has("Faberge egg") {
                price *= 0.99;
            }
            if self.has("Divine sales") {
                price *= 0.99;
            }
            if self.has("Fortune #100") {
                price *= 0.99;
            }
            if u.kitten && self.has("Kitten wages") {
                price *= 0.9;
            }
            if self.has_buff("Haggler's luck").is_some() {
                price *= 0.98;
            }
            if self.has_buff("Haggler's misery").is_some() {
                price *= 1.02;
            }
            price *= 1.0 - self.aura_mult("Master of the Armory") * 0.02;
            price *= self.eff("upgradeCost");
            if u.pool == Pool::Cookie && self.has("Divine bakeries") {
                price /= 5.0;
            }
        }
        price.ceil()
    }

    pub fn upgrade_can_buy(&self, uid: usize) -> bool {
        if uid == 452 {
            // Sugar frenzy
            return self.lumps >= 1.0;
        }
        let u = &UPGRADES[uid];
        if u.pool == Pool::Prestige {
            self.heavenly_chips >= self.upgrade_price(uid)
        } else {
            self.cookies >= self.upgrade_price(uid)
        }
    }

    pub fn is_vaulted(&self, uid: usize) -> bool {
        self.vault.contains(&(uid as u16))
    }

    pub fn toggle_vault(&mut self, uid: usize) {
        let u = &UPGRADES[uid];
        if matches!(u.pool, Pool::Toggle | Pool::Tech) || !self.has("Inspired checklist") {
            return;
        }
        if let Some(pos) = self.vault.iter().position(|&v| v == uid as u16) {
            self.vault.remove(pos);
        } else {
            self.vault.push(uid as u16);
        }
        self.upgrades_to_rebuild = true;
        self.play_sound("snd/tick.mp3", 1.0);
    }

    pub fn store_buy_all(&mut self) -> u32 {
        if !self.has("Inspired checklist") {
            return 0;
        }
        let list = self.upgrades_in_store.clone();
        let mut bought = 0u32;
        for uid in list {
            let u = &UPGRADES[uid];
            if !self.is_vaulted(uid) && u.pool != Pool::Toggle && u.pool != Pool::Tech {
                if self.buy_upgrade(uid, true) {
                    bought += 1;
                }
            }
        }
        bought
    }

    pub fn set_research(&mut self, name: &str) {
        if let Some(id) = upgrade_id_by_name(name) {
            if !self.has_id(id) {
                self.next_research = id as i32;
                let mut t = self.fps * 60.0 * 30.0;
                if self.has("Persistent memory") {
                    t = (t / 10.0).ceil();
                }
                if self.has("Ultrascience") {
                    t = self.fps * 5.0;
                }
                self.research_t = t;
                let title = self.loc.t("Research has begun");
                let desc = self
                    .loc
                    .t("Your bingo center/research facility is conducting experiments.");
                self.notify(&title, &desc, [9, 0], 0.0);
            }
        }
    }

    pub fn close_choice_selector(&mut self) {
        if self.choice_selector_on >= 0 {
            self.choice_selector_on = -1;
            self.play_sound("snd/tickOff.mp3", 1.0);
        }
    }

    pub fn buy_upgrade(&mut self, uid: usize, bypass: bool) -> bool {
        if uid >= UPGRADES.len() {
            return false;
        }
        let u = &UPGRADES[uid];
        if !bypass
            && matches!(uid, 182..=185 | 209)
            && self.upgrades[uid].bought
            && !self.season.is_empty()
        {
            if let Some(sdef) = SEASONS
                .iter()
                .find(|s| s.key == self.season && s.trigger == u.name)
            {
                self.lock_id(uid);
                self.notify(sdef.over_desc, "", u.icon, 0.0);
                if self.has("Season switcher") {
                    self.unlock_id(uid);
                    self.upgrades[uid].bought = false;
                }
                self.upgrades_to_rebuild = true;
                self.recalculate_gains = true;
                self.store_to_refresh = true;
                self.season = self.base_season.clone();
                self.season_t = -1.0;
                self.play_sound("snd/tick.mp3", 1.0);
                return false;
            }
        }
        let selection = match u.name {
            "Milk selector" => Some(self.milk_type),
            "Background selector" => Some(self.bg_type),
            "Golden cookie sound selector" => Some(self.chime_type),
            "Jukebox" => Some(0),
            _ => None,
        };
        if let Some(selected) = selection {
            if self.choice_selector_on == uid as i32 {
                self.close_choice_selector();
            } else {
                self.choice_selector_on = uid as i32;
                self.choice_selector_selected = selected as i32;
                self.play_sound("snd/tick.mp3", 1.0);
            }
            return true;
        }

        if u.pool != Pool::Prestige {
            let price = self.upgrade_price(uid);
            if !self.upgrade_can_buy(uid) || self.upgrades[uid].bought {
                return false;
            }
            if uid == 452 {
                // Sugar frenzy costs 1 lump (`main.js:11040-11045`)
                self.lumps -= 1.0;
                self.gain_buff("sugar frenzy", 60.0 * 60.0, 3.0, 0.0, 0.0);
                let title = self.loc.t("Sugar frenzy!");
                let desc = self.loc.t("CpS x3 for 1 hour!");
                self.notify(&title, &desc, [29, 14], 0.0);
            } else {
                self.spend(price);
            }
            self.upgrades[uid].bought = true;
            if counts_as_upgrade_owned(u.pool) {
                self.upgrades_owned += 1;
            }
            self.run_upgrade_buy_effect(uid);
            self.upgrades_to_rebuild = true;
            self.recalculate_gains = true;
            let s = (self.rng.next_f64() * 4.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/buy{s}.mp3"), 0.75);
            true
        } else {
            let price = self.upgrade_price(uid);
            if self.heavenly_chips < price || self.upgrades[uid].bought {
                return false;
            }
            self.heavenly_chips -= price;
            self.heavenly_chips_spent += price;
            self.upgrades[uid].unlocked = true;
            self.upgrades[uid].bought = true;
            self.run_upgrade_buy_effect(uid);
            self.recalculate_gains = true;
            let s = (self.rng.next_f64() * 4.0).floor() as u8 + 1;
            self.play_sound(&format!("snd/buy{s}.mp3"), 0.75);
            self.play_sound("snd/shimmerClick.mp3", 1.0);
            true
        }
    }

    pub fn earn_upgrade(&mut self, uid: usize) {
        if uid >= UPGRADES.len() {
            return;
        }
        let was_bought = self.upgrades[uid].bought;
        self.upgrades[uid].unlocked = true;
        self.upgrades[uid].bought = true;
        if !was_bought && counts_as_upgrade_owned(UPGRADES[uid].pool) {
            self.upgrades_owned += 1;
        }
        self.run_upgrade_buy_effect(uid);
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
    }

    pub fn toggle_upgrade_cheat(&mut self, uid: usize) {
        if uid >= UPGRADES.len() {
            return;
        }
        if !self.upgrades[uid].bought {
            self.upgrades[uid].unlocked = true;
            self.upgrades[uid].bought = true;
            if counts_as_upgrade_owned(UPGRADES[uid].pool) {
                self.upgrades_owned += 1;
            }
            self.run_upgrade_buy_effect(uid);
        } else {
            self.upgrades[uid].bought = false;
            if counts_as_upgrade_owned(UPGRADES[uid].pool) {
                self.upgrades_owned = self.upgrades_owned.saturating_sub(1);
            }
        }
        self.upgrades_to_rebuild = true;
        self.recalculate_gains = true;
    }

    fn run_upgrade_buy_effect(&mut self, uid: usize) {
        match uid {
            64 => self.set_research("Specialized chocolate chips"),
            65 => self.set_research("Designer cocoa beans"),
            66 => self.set_research("Ritual rolling pins"),
            67 => self.set_research("Underworld ovens"),
            68 => self.set_research("One mind"),
            69 => {
                self.elder_wrath = 1;
                self.set_research("Exotic nuts");
                self.store_to_refresh = true;
            }
            70 => self.set_research("Communal brainsweep"),
            71 => {
                self.elder_wrath = 2;
                self.set_research("Arcane sugar");
                self.store_to_refresh = true;
            }
            72 => self.set_research("Elder Pact"),
            73 => {
                self.elder_wrath = 3;
                self.store_to_refresh = true;
            }
            74 => {
                // Elder Pledge
                self.elder_wrath = 0;
                self.pledges += 1;
                self.pledge_t = self.get_pledge_duration();
                self.unlock("Elder Covenant");
                self.pop_all_wrinklers();
                self.store_to_refresh = true;
            }
            84 => {
                // Elder Covenant
                self.pledge_t = 0.0;
                self.lock("Revoke Elder Covenant");
                self.unlock("Revoke Elder Covenant");
                self.lock("Elder Pledge");
                self.win("Elder calm");
                self.pop_all_wrinklers();
                self.store_to_refresh = true;
            }
            85 => {
                // Revoke Elder Covenant
                self.lock("Elder Covenant");
                self.unlock("Elder Covenant");
            }
            152 => {
                // A festive hat
                let idx = (self.rng.next_f64() * SANTA_DROPS.len() as f64).floor() as usize
                    % SANTA_DROPS.len();
                let drop = SANTA_DROPS[idx];
                self.unlock(drop);
                let icon = upgrade_id_by_name(drop)
                    .map(|id| UPGRADES[id].icon)
                    .unwrap_or([12, 10]);
                let title = self.loc.t("In the festive hat, you find...");
                let desc = self
                    .loc
                    .fmt("a festive test tube<br>and <b>%1</b>.", &[drop]);
                self.notify(&title, &desc, icon, 0.0);
                self.update_special_tabs();
            }
            160 | 168 | 223 | 285 | 638 => {
                self.store_to_refresh = true;
            }
            161 | 368 => {
                self.upgrades_to_rebuild = true;
            }
            181 | 186 => {
                // Season switcher / Eternal seasons
                for s in SEASONS {
                    self.unlock(s.trigger);
                }
            }
            182..=185 | 209 => {
                // Season biscuit toggles
                let target_season = match uid {
                    182 => "christmas",
                    183 => "halloween",
                    184 => "valentines",
                    185 => "fools",
                    209 => "easter",
                    _ => "",
                };
                self.season_uses += 1;
                for s in SEASONS {
                    if s.key != target_season {
                        self.lock(s.trigger);
                        self.unlock(s.trigger);
                    }
                }
                if !self.season.is_empty() && self.season != target_season {
                    if let Some(old_s) = SEASONS.iter().find(|s| s.key == self.season) {
                        let icon = upgrade_id_by_name(old_s.trigger)
                            .map(|id| UPGRADES[id].icon)
                            .unwrap_or([0, 0]);
                        self.notify(old_s.over_desc, "", icon, 4.0);
                    }
                }
                self.season = target_season.to_string();
                self.season_t = self.get_season_duration();
                self.store_to_refresh = true;
                self.upgrades_to_rebuild = true;
                if let Some(new_s) = SEASONS.iter().find(|s| s.key == target_season) {
                    self.notify(new_s.start_desc, "", UPGRADES[uid].icon, 4.0);
                }
            }
            227 => {
                // Chocolate egg
                let cookies = self.cookies * 0.05;
                let msg = self.loc.fmt(
                    "The egg bursts into <b>%1</b> cookies!",
                    &[&beautify(cookies, 0, self.prefs.format)],
                );
                self.notify("Chocolate egg", &msg, UPGRADES[uid].icon, 0.0);
                self.earn(cookies);
            }
            331 => {
                // Golden switch [off] -> [on]
                self.lock("Golden switch [on]");
                self.unlock("Golden switch [on]");
            }
            332 => {
                // Golden switch [on] -> [off]
                self.lock("Golden switch [off]");
                self.unlock("Golden switch [off]");
            }
            563 => {
                // Shimmering veil [off] -> [on]
                self.lock("Shimmering veil [on]");
                self.unlock("Shimmering veil [on]");
            }
            564 => {
                // Shimmering veil [on] -> [off]
                self.lock("Shimmering veil [off]");
                self.unlock("Shimmering veil [off]");
            }
            324 => {
                // A crumbly egg
                self.update_special_tabs();
            }
            459 => {
                // Turbo-charged soil
                self.garden_compute_step_t();
            }
            _ => {}
        }
        if UPGRADES[uid].tier == TierId::Fortune && UPGRADES[uid].building_tie.is_some() {
            self.store_to_refresh = true;
        }
        // Special tabs check (A crumbly egg id might vary; check by name)
        if UPGRADES[uid].name == "A crumbly egg" {
            self.update_special_tabs();
        }
    }

    /// Silently reset all wrinklers without popping rewards (matches `Game.ResetWrinklers()`; Elder Pledge/Covenant use `pop_all_wrinklers()`).
    pub fn collect_wrinklers(&mut self) {
        for w in &mut self.wrinklers {
            w.phase = 0;
            w.close = 0.0;
            w.sucked = 0.0;
            w.hp = self.wrinkler_hp;
            w.kind = 0;
        }
    }
}
