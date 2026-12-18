//! Complete Cookie Clicker v2.053 Stock Market minigame (Bank, building 5) (`minigameMarket.js`).

use crate::data::{MARKET_GOODS, MARKET_LOANS, MARKET_OFFICES};
use crate::format::{beautify, say_time};
use crate::state::GameState;

impl GameState {
    pub fn market_get_resting_val(&self, id: usize) -> f64 {
        10.0 + 10.0 * id as f64 + (self.buildings[5].level.saturating_sub(1)) as f64
    }

    pub fn market_get_good_price(&self, id: usize) -> f64 {
        self.market.goods[id].val
    }

    pub fn market_get_good_max_stock(&self, id: usize) -> u32 {
        let mut bonus = 0.0;
        let ol = self.market.office_level;
        if ol > 0 {
            bonus += 25.0;
        }
        if ol > 1 {
            bonus += 50.0;
        }
        if ol > 2 {
            bonus += 75.0;
        }
        if ol > 3 {
            bonus += 100.0;
        }
        let bid = MARKET_GOODS[id].building_id as usize;
        let b = &self.buildings[bid];
        (b.highest as f64 * if ol > 4 { 1.5 } else { 1.0 } + bonus + b.level as f64 * 10.0).ceil()
            as u32
    }

    pub fn market_good_delta(&self, id: usize, back: usize) -> f64 {
        let g = &self.market.goods[id];
        let mut val = 0.0;
        if g.vals.len() >= 2 + back && g.vals[1 + back] != 0.0 {
            val = g.vals[back] / g.vals[1 + back] - 1.0;
        }
        (val * 10000.0).floor() / 100.0
    }

    pub fn market_get_max_brokers(&self) -> u32 {
        (self.buildings[1].highest as f64 / 10.0 + self.buildings[1].level as f64).ceil() as u32
    }

    pub fn market_get_broker_price(&self) -> f64 {
        self.cookies_ps_raw_highest * 60.0 * 20.0
    }

    pub fn market_buy_good(&mut self, id: usize, mut n: u32) -> bool {
        if id >= self.market.goods.len() {
            return false;
        }
        let cost_in_s = self.market_get_good_price(id);
        let overhead = 1.0 + 0.01 * (20.0 * 0.95_f64.powi(self.market.brokers as i32));
        let cost = self.cookies_ps_raw_highest * cost_in_s * overhead;
        if n == 10000 {
            n = if cost > 0.0 {
                (self.cookies / cost).floor().max(0.0).min(u32::MAX as f64) as u32
            } else {
                0
            };
        }
        let max_stock = self.market_get_good_max_stock(id);
        let cur_stock = self.market.goods[id].stock;
        n = n.min(max_stock.saturating_sub(cur_stock));
        if n > 0
            && self.market.goods[id].last != 2
            && self.cookies >= cost * n as f64
            && cur_stock + n <= max_stock
        {
            if cost_in_s * overhead * n as f64 >= 86400.0 {
                self.win("Buy buy buy");
            }
            self.market.profit -= cost_in_s * overhead * n as f64;
            self.spend(cost * n as f64);
            self.market.goods[id].stock += n;
            let mut min_s = u32::MAX;
            let mut full_wh = false;
            for g in &self.market.goods {
                min_s = min_s.min(g.stock);
                if g.stock >= 1000 {
                    full_wh = true;
                }
            }
            if full_wh {
                self.win("Full warehouses");
            }
            if min_s >= 100 {
                self.win("Rookie numbers");
            }
            if min_s >= 500 {
                self.win("No nobility in poverty");
            }
            self.market.goods[id].last = 1;
            self.market.goods[id].prev = cost_in_s;
            self.play_sound("snd/cashOut.mp3", 0.4);
            return true;
        }
        false
    }

    pub fn market_sell_good(&mut self, id: usize, mut n: u32) -> bool {
        if id >= self.market.goods.len() {
            return false;
        }
        let cur_stock = self.market.goods[id].stock;
        if n == 10000 {
            n = cur_stock;
        }
        n = n.min(cur_stock);
        if n > 0 && self.market.goods[id].last != 1 && cur_stock > 0 {
            let cost_in_s = self.market_get_good_price(id);
            if cost_in_s * n as f64 >= 86400.0 {
                self.win("Make my day");
            }
            self.market.profit += cost_in_s * n as f64;
            if self.market.profit > 0.0 {
                self.win("Initial public offering");
            }
            if self.market.profit >= 10_000_000.0 {
                self.win("Liquid assets");
            }
            if self.market.profit >= 31_536_000.0 {
                self.win("Gaseous assets");
            }
            self.cookies += self.cookies_ps_raw_highest * cost_in_s * n as f64;
            if self.cookies > self.cookies_earned {
                self.cookies_earned = self.cookies;
            }
            self.market.goods[id].stock -= n;
            self.market.goods[id].last = 2;
            self.play_sound("snd/cashIn.mp3", 0.4);
            return true;
        }
        false
    }

    pub fn market_upgrade_office(&mut self) -> bool {
        if self.market.office_level >= MARKET_OFFICES.len() - 1 {
            return false;
        }
        let off = &MARKET_OFFICES[self.market.office_level];
        if off.cost_cursors == 0 {
            return false;
        }
        if self.buildings[0].amount >= off.cost_cursors
            && self.buildings[0].level >= off.cost_cursor_lvl
        {
            self.sacrifice_building(0, off.cost_cursors as i32);
            self.market.office_level += 1;
            if self.market.office_level >= MARKET_OFFICES.len() - 1 {
                self.win("Pyramid scheme");
            }
            self.play_sound("snd/cashIn2.mp3", 0.6);
            return true;
        }
        false
    }

    pub fn market_buy_broker(&mut self) -> bool {
        let price = self.market_get_broker_price();
        if self.market.brokers < self.market_get_max_brokers() && self.cookies >= price {
            self.spend(price);
            self.market.brokers += 1;
            self.play_sound("snd/cashIn2.mp3", 0.6);
            return true;
        }
        false
    }

    pub fn market_take_loan(&mut self, id: u8) -> bool {
        if !(1..=3).contains(&id) {
            return false;
        }
        let loan = &MARKET_LOANS[(id - 1) as usize];
        if self.market.office_level < loan.office_req as usize {
            return false;
        }
        let active_name = format!("Loan {id}");
        let interest_name = format!("Loan {id} (interest)");
        if self.has_buff(&active_name).is_some() || self.has_buff(&interest_name).is_some() {
            return false;
        }
        let down = self.cookies * loan.upfront_pct;
        self.spend(down);
        let type_name = format!("loan {id}");
        let (_, duration_min, _, _) = loan_steam_spec(id);
        self.gain_buff(&type_name, duration_min * 60.0, loan.up_mult, 0.0, 0.0);
        self.play_sound("snd/cashIn2.mp3", 0.6);
        true
    }

    pub fn market_take_loan_interest(&mut self, id: u8) -> bool {
        if !(1..=3).contains(&id) {
            return false;
        }
        let loan = &MARKET_LOANS[(id - 1) as usize];
        let type_name = format!("loan {id} interest");
        let (_, _, interest_min, _) = loan_steam_spec(id);
        self.gain_buff(&type_name, interest_min * 60.0, loan.down_mult, 0.0, 0.0);
        self.notify("Loan over", "Your loan has expired, and you must now repay the interest.", [1, 33], 0.0);
        true
    }

    /// Exact port of `M.tick()` (`minigameMarket.js:803-877`).
    pub fn market_tick(&mut self) {
        let dragon_boost = self.aura_mult("Supreme Intellect");
        let glob_p = self.rng.next_f64();
        let glob_d = if self.rng.next_f64() < 0.1 + 0.1 * dragon_boost {
            (self.rng.next_f64() - 0.5) * 2.0
        } else {
            0.0
        };
        let bank_lvl = self.buildings[5].level.saturating_sub(1) as f64;

        for i in 0..self.market.goods.len() {
            let resting = 10.0 + 10.0 * i as f64 + bank_lvl;
            let g = &mut self.market.goods[i];
            g.last = 0;
            g.d *= 0.97 + 0.01 * dragon_boost;

            match g.mode {
                0 => {
                    g.d *= 0.95;
                    g.d += 0.05 * (self.rng.next_f64() - 0.5);
                }
                1 => {
                    g.d *= 0.99;
                    g.d += 0.05 * (self.rng.next_f64() - 0.1);
                }
                2 => {
                    g.d *= 0.99;
                    g.d -= 0.05 * (self.rng.next_f64() - 0.1);
                }
                3 => {
                    g.d += 0.15 * (self.rng.next_f64() - 0.1);
                    g.val += self.rng.next_f64() * 5.0;
                }
                4 => {
                    g.d -= 0.15 * (self.rng.next_f64() - 0.1);
                    g.val -= self.rng.next_f64() * 5.0;
                }
                5 => {
                    g.d += 0.3 * (self.rng.next_f64() - 0.5);
                }
                _ => {}
            }

            g.val += (resting - g.val) * 0.01;

            if glob_d != 0.0 && self.rng.next_f64() < glob_p {
                let r1 = self.rng.next_f64().powi(3) * 7.0;
                let r2 = self.rng.next_f64().powi(3) * 7.0;
                let r3 = self.rng.next_f64() * 4.0;
                g.val -= (1.0 + g.d * r1) * glob_d;
                g.val -= glob_d * (1.0 + r2);
                g.d += glob_d * (1.0 + r3);
                g.dur = 0;
            }

            g.val += ((self.rng.next_f64() - 0.5) * 2.0).powi(11) * 3.0;
            g.d += 0.1 * (self.rng.next_f64() - 0.5);
            if self.rng.next_f64() < 0.15 {
                g.val += (self.rng.next_f64() - 0.5) * 3.0;
            }
            if self.rng.next_f64() < 0.03 {
                g.val += (self.rng.next_f64() - 0.5) * (10.0 + 10.0 * dragon_boost);
            }
            if self.rng.next_f64() < 0.1 {
                g.d += (self.rng.next_f64() - 0.5) * (0.3 + 0.2 * dragon_boost);
            }
            if g.mode == 5 {
                if self.rng.next_f64() < 0.5 {
                    g.val += (self.rng.next_f64() - 0.5) * 10.0;
                }
                if self.rng.next_f64() < 0.2 {
                    g.d = (self.rng.next_f64() - 0.5) * (2.0 + 6.0 * dragon_boost);
                }
            }
            if g.mode == 3 && self.rng.next_f64() < 0.3 {
                g.d += (self.rng.next_f64() - 0.5) * 0.1;
                g.val += (self.rng.next_f64() - 0.7) * 10.0;
            }
            if g.mode == 3 && self.rng.next_f64() < 0.03 {
                g.mode = 4;
            }
            if g.mode == 4 && self.rng.next_f64() < 0.3 {
                g.d += (self.rng.next_f64() - 0.5) * 0.1;
                g.val += (self.rng.next_f64() - 0.3) * 10.0;
            }

            if g.val > (100.0 + bank_lvl * 3.0) && g.d > 0.0 {
                g.d *= 0.9;
            }

            g.val += g.d;
            if g.val < 5.0 {
                g.val += (5.0 - g.val) * 0.5;
            }
            if g.val < 5.0 && g.d < 0.0 {
                g.d *= 0.95;
            }
            if g.val < 1.0 {
                g.val = 1.0;
            }

            g.vals.insert(0, g.val);
            if g.vals.len() > 65 {
                g.vals.pop();
            }

            g.dur -= 1;
            if g.dur <= 0 {
                g.dur = (10.0 + self.rng.next_f64() * (690.0 - 200.0 * dragon_boost)).floor() as i32;
                if self.rng.next_f64() < dragon_boost && self.rng.next_f64() < 0.5 {
                    g.mode = 5;
                } else if self.rng.next_f64() < 0.7 && (g.mode == 3 || g.mode == 4) {
                    g.mode = 5;
                } else {
                    let modes = [0u8, 1, 1, 2, 2, 3, 4, 5];
                    g.mode = modes[(self.rng.next_f64() * modes.len() as f64).floor() as usize % modes.len()];
                }
            }
        }
        self.market.ticks += 1;
    }

    pub fn market_logic(&mut self) {
        self.market.tick_t += 1.0;
        if self.market.tick_t >= self.fps * self.market.seconds_per_tick {
            self.market.tick_t = 0.0;
            self.market_tick();
        }
        if self.t % 10 == 0 {
            for i in 0..self.market.goods.len() {
                let bid = MARKET_GOODS[i].building_id as usize;
                if !self.market.goods[i].active && self.buildings[bid].highest > 0 {
                    self.market.goods[i].active = true;
                    self.market.goods[i].hidden = false;
                }
            }
        }
    }

    pub fn market_save(&self) -> String {
        let m = &self.market;
        let mut s = format!(
            "{}:{}:{}:{}:{}: ",
            m.office_level, m.brokers, m.graph_lines, m.profit, m.graph_cols
        );
        for g in &m.goods {
            s.push_str(&format!(
                "{}:{}:{}:{}:{}:{}:{}:{}!",
                (g.val * 100.0) as i64,
                g.mode,
                (g.d * 100.0) as i64,
                g.dur,
                g.stock,
                if g.hidden { 1 } else { 0 },
                g.last,
                (g.prev * 100.0) as i64
            ));
        }
        s.push_str(&format!(
            " {}",
            if self.buildings[5].on_minigame { 1 } else { 0 }
        ));
        s
    }

    pub fn market_load(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let parts: Vec<&str> = s.split(' ').collect();
        if let Some(p0) = parts.first() {
            let f: Vec<&str> = p0.split(':').collect();
            if let Some(v) = f.first().and_then(|x| x.parse::<usize>().ok()) {
                self.market.office_level = v.min(5);
            }
            if let Some(v) = f.get(1).and_then(|x| x.parse::<u32>().ok()) {
                self.market.brokers = v;
            }
            if let Some(v) = f.get(2).and_then(|x| x.parse::<u8>().ok()) {
                self.market.graph_lines = v;
            }
            if let Some(v) = f.get(3).and_then(|x| x.parse::<f64>().ok()) {
                self.market.profit = v;
            }
            if let Some(v) = f.get(4).and_then(|x| x.parse::<u8>().ok()) {
                self.market.graph_cols = v;
            }
        }
        self.market.tick_t = 0.0;
        if let Some(gstr) = parts.get(1) {
            for (i, entry) in gstr.split('!').enumerate() {
                if i >= self.market.goods.len() || entry.is_empty() {
                    continue;
                }
                let f: Vec<&str> = entry.split(':').collect();
                let val = f.first().and_then(|x| x.parse::<i64>().ok()).unwrap_or(1000) as f64 / 100.0;
                let mode = f.get(1).and_then(|x| x.parse::<u8>().ok()).unwrap_or(0);
                let d = f.get(2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) as f64 / 100.0;
                let dur = f.get(3).and_then(|x| x.parse::<i32>().ok()).unwrap_or(10);
                let stock = f.get(4).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
                let hidden = f.get(5).and_then(|x| x.parse::<i32>().ok()).unwrap_or(0) != 0;
                let last = f.get(6).and_then(|x| x.parse::<u8>().ok()).unwrap_or(0);
                let prev = f.get(7).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) as f64 / 100.0;
                let bid = MARKET_GOODS[i].building_id as usize;
                let g = &mut self.market.goods[i];
                g.val = val;
                g.mode = mode;
                g.d = d;
                g.vals = vec![val, val - d];
                g.dur = dur;
                g.stock = stock;
                g.hidden = hidden;
                g.last = last;
                g.prev = prev;
                g.active = self.buildings[bid].highest > 0;
            }
        }
        if let Some(on) = parts.get(2).and_then(|x| x.parse::<i32>().ok()) {
            if on != 0 && self.ascension_mode != 1 {
                self.buildings[5].on_minigame = true;
            }
        }
    }

    pub fn market_reset(&mut self, hard: bool) {
        self.market.tick_t = 0.0;
        self.market.office_level = 0;
        self.market.brokers = 0;
        if hard {
            self.market.graph_lines = 1;
            self.market.graph_cols = 0;
        }
        self.market.ticks = 0;
        self.market.profit = 0.0;
        let modes = [0u8, 1, 1, 2, 2, 3, 4, 5];
        for i in 0..self.market.goods.len() {
            let rv = self.market_get_resting_val(i);
            let mode = modes[(self.rng.next_f64() * modes.len() as f64).floor() as usize % modes.len()];
            let dur = (10.0 + self.rng.next_f64() * 690.0).floor() as i32;
            let d = self.rng.next_f64() * 0.2 - 0.1;
            let g = &mut self.market.goods[i];
            g.stock = 0;
            g.mode = mode;
            g.dur = dur;
            g.val = rv;
            g.d = d;
            g.vals = vec![rv, rv - d];
            g.hidden = true;
            g.active = false;
            g.last = 0;
            g.prev = 0.0;
        }
        for _ in 0..15 {
            self.market_tick();
        }
    }

    pub fn market_good_tooltip(&self, id: usize) -> String {
        let def = &MARKET_GOODS[id];
        let g = &self.market.goods[id];
        let b = &self.buildings[def.building_id as usize];
        let b_def = &crate::data::BUILDINGS[def.building_id as usize];
        let name = def.name.replace("%1", &self.bakery_name);
        let company = def.company.replace("%1", &self.bakery_name);
        let desc = def.desc.replace("%1", &self.bakery_name);
        let val_num = self.market_get_good_price(id);
        let val = beautify(val_num, 2, self.prefs.format);
        let owned_val = beautify(val_num * g.stock as f64, 2, self.prefs.format);
        let max_s = self.market_get_good_max_stock(id);
        let delta = self.market_good_delta(id, 0);
        let delta_cls = if delta >= 0.0 { "green" } else { "red" };
        let delta_arrow = if delta >= 0.0 { "▲" } else { "▼" };
        let bg = format!(
            "background-position:{}px {}px;",
            -(def.icon[0] as i32) * 48,
            -(def.icon[1] as i32) * 48
        );
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipMarketGood\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">{name} <small>(from {company})</small> <span class=\"{delta_cls}\">{} {delta:.2}%{delta_arrow}</span></div><div class=\"line\"></div><div class=\"description\"><q>{desc}</q></div><div class=\"line\"></div><div style=\"font-size:11px;\">&bull; {name}: currently worth <b>${val}</b> per unit.<br>&bull; You currently own <b>{}</b>x {name} (worth <b>${owned_val}</b>).<br>&bull; Your warehouses can store up to <b>{}</b>x {name}.<br>&bull; Increase storage via offices, more {}, and {} levels (currently: <b>+{}</b>).<br>&bull; Worth depends on {} and Bank level.</div><div style=\"font-size:11px;opacity:0.5;margin-top:3px;\">Shift-click the hide button to toggle all other stocks.</div></div>",
            def.symbol,
            beautify(g.stock as f64, 0, self.prefs.format),
            beautify(max_s as f64, 0, self.prefs.format),
            b_def.plural,
            b_def.single,
            b.level * 10,
            b_def.plural,
        )
    }

    pub fn market_loan_tooltip(&self, id: u8) -> String {
        let lid = id.clamp(1, 3);
        let loan = &MARKET_LOANS[(lid - 1) as usize];
        let (loan_name, duration_min, interest_min, quote) = loan_steam_spec(lid);
        let up_pct = ((loan.up_mult - 1.0) * 100.0).round() as i32;
        let dn_pct = ((loan.down_mult - 1.0) * 100.0).round() as i32;
        let t1 = say_time(60.0 * duration_min * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        let t2 = say_time(60.0 * interest_min * self.fps, -1, self.fps, &self.loc, self.prefs.format);
        let down = beautify(self.cookies * loan.upfront_pct, 0, self.prefs.format);
        let bg = format!("background-position:{}px {}px;", -48, -(33 * 48));
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipMarketLoan\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">Take out {loan_name}</div><div class=\"line\"></div><div class=\"description\" style=\"font-size:11px;\">By taking this loan, you will get <b class=\"green\">+{up_pct}%</b> CpS for the next <b>{t1}</b>.<br>However, you will get <b class=\"red\">{dn_pct}%</b> CpS for the next <b>{t2}</b> after that.<br>You must also pay an immediate downpayment of <b class=\"red\">{down}</b> (<b>{:.0}%</b> of your current bank).<q>{quote}</q></div></div>",
            loan.upfront_pct * 100.0
        )
    }

    pub fn market_office_tooltip(&self) -> String {
        let lvl = self.market.office_level.min(MARKET_OFFICES.len() - 1);
        let off = &MARKET_OFFICES[lvl];
        let bg = format!(
            "background-position:{}px {}px;",
            -(off.icon[0] as i32) * 48,
            -(off.icon[1] as i32) * 48
        );
        let upgrade_note = if off.cost_cursors > 0 {
            let amt_cls = if self.buildings[0].amount >= off.cost_cursors { "green" } else { "red" };
            let lvl_cls = if self.buildings[0].level >= off.cost_cursor_lvl { "green" } else { "red" };
            format!(
                "<div class=\"line\"></div><div style=\"font-size:11px;\">Upgrading will cost you <b class=\"{amt_cls}\">{} Cursors</b>.<br>Upgrading requires <b class=\"{lvl_cls}\">Level {} Cursors</b>.</div>",
                off.cost_cursors, off.cost_cursor_lvl
            )
        } else {
            String::new()
        };
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipMarketOffice\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">{} <small>[Level {} offices]</small></div><div class=\"line\"></div><div class=\"description\" style=\"font-size:11px;\">{}</div>{upgrade_note}</div>",
            off.name,
            lvl + 1,
            off.desc
        )
    }

    pub fn market_brokers_tooltip(&self) -> String {
        let max_b = self.market_get_max_brokers();
        let price = self.market_get_broker_price();
        let overhead = 20.0 * 0.95_f64.powi(self.market.brokers as i32);
        let bg = format!("background-position:{}px {}px;", -48, -(33 * 48));
        let price_cls = if self.cookies >= price { "green" } else { "red" };
        let max_cls = if self.market.brokers < max_b { "green" } else { "red" };
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipMarketBrokers\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">Stockbrokers <small>(you have {})</small></div><div class=\"line\"></div><div class=\"description\" style=\"font-size:11px;\">A nice broker to trade more cookies.<br>&bull; Buying goods normally incurs overhead costs of <b>20% extra</b>. Each broker you hire reduces that cost by <b>5%</b>.<br>&bull; Current overhead costs thanks to your brokers: <b>+{overhead:.2}%</b><br>&bull; Buying a broker costs <b class=\"{price_cls}\">20 minutes</b> of CpS (that's $1,200).<br>&bull; Maximum number of brokers you can own: <b class=\"{max_cls}\">{max_b}</b> (highest grandmas / 10 + grandma level)<q>Brokers are Wall Street-class grandmas versed in the ways of finance. Stockbroker grandmas work hard and play hard, and will fight telephone in hand to get your clients the best possible deals - with a sizeable profit margin for you, of course.</q><div class=\"line\"></div><div style=\"text-align:center;\">Hiring a new broker will cost you <b class=\"{price_cls}\">{} cookies</b>.</div></div></div>",
            beautify(self.market.brokers as f64, 0, self.prefs.format),
            beautify(price, 0, self.prefs.format)
        )
    }

    pub fn market_trade_tooltip(&self, id: usize, n: i32) -> String {
        let def = &MARKET_GOODS[id];
        let g = &self.market.goods[id];
        let name = def.name.replace("%1", &self.bakery_name);
        let price = self.market_get_good_price(id);
        let max_s = self.market_get_good_max_stock(id);
        let buy_or_sell = n > 0;
        let overhead_pct = 20.0 * 0.95_f64.powi(self.market.brokers as i32);
        let overhead = if buy_or_sell { 1.0 + 0.01 * overhead_pct } else { 1.0 };
        let unit_cost = self.cookies_ps_raw_highest * price * overhead;
        let raw_count: u32 = if n == 10000 {
            if unit_cost > 0.0 {
                (self.cookies / unit_cost).floor().max(0.0).min(u32::MAX as f64) as u32
            } else {
                0
            }
        } else if n == -10000 {
            g.stock
        } else {
            n.unsigned_abs()
        };
        let count = if buy_or_sell {
            raw_count.min(max_s.saturating_sub(g.stock))
        } else {
            raw_count.min(g.stock)
        };
        let total_sec = price * overhead * count as f64;
        let total_cookies = unit_cost * count as f64;
        let stock_cls = if !buy_or_sell && g.stock == 0 { " class=\"red\"" } else { "" };
        let max_cls = if buy_or_sell && g.stock >= max_s { " class=\"red\"" } else { "" };
        let prev_html = if g.prev > 0.0 {
            format!("<div class=\"line\"></div><div>last bought at <b>${}</b> each</div>", beautify(g.prev, 2, self.prefs.format))
        } else {
            String::new()
        };
        let overhead_html = if overhead > 1.0 {
            format!("<div>(+<b>{overhead_pct:.2}%</b> overhead)</div>")
        } else {
            String::new()
        };
        let amt_cls = if count == 0 {
            "gray"
        } else if !buy_or_sell || self.cookies >= total_cookies {
            "green"
        } else {
            "red"
        };
        let extra_buy = if count > 0 {
            let cps_time = say_time(total_sec * self.fps, -1, self.fps, &self.loc, self.prefs.format);
            format!(
                "<div>(${})</div><div>({cps_time} of CpS)</div>",
                beautify(total_sec, 2, self.prefs.format)
            )
        } else {
            String::new()
        };
        let lock_html = if (g.last == 1 && !buy_or_sell) || (g.last == 2 && buy_or_sell) {
            "<div class=\"line\"></div><div class=\"red\">You cannot buy and sell this stock in the same tick.</div>"
        } else {
            ""
        };
        format!(
            "<div style=\"padding:8px 4px;min-width:220px;text-align:center;font-size:11px;\" id=\"tooltipMarketTrade\"><div>Stock: <b{stock_cls}>{}</b>/<b{max_cls}>{max_s}</b></div>{prev_html}<div class=\"line\"></div><div>{} <b>{count}</b>x {name}</div><div>for ${} each</div>{overhead_html}<div class=\"line\"></div><div>{}</div><div><b class=\"{amt_cls}\">{} cookies</b></div>{extra_buy}{lock_html}</div>",
            g.stock,
            if buy_or_sell { "Buy" } else { "Sell" },
            beautify(price, 2, self.prefs.format),
            if buy_or_sell { "you spend:" } else { "you earn:" },
            beautify(total_cookies, 0, self.prefs.format),
        )
    }
}

/// Exact Steam v2.053 loan names, durations (minutes), payback durations (minutes), and quotes
/// (`minigameMarket.js:348-353`).
fn loan_steam_spec(id: u8) -> (&'static str, f64, f64, &'static str) {
    match id {
        1 => (
            "a modest loan",
            120.0,
            240.0,
            "Buy that vintage car you've always wanted. Just pay us back.",
        ),
        2 => (
            "a pawnshop loan",
            0.67,
            40.0,
            "Bad credit? No problem. It's your money, and you need it now.",
        ),
        _ => (
            "a retirement loan",
            60.0 * 24.0 * 2.0,
            60.0 * 24.0 * 5.0,
            "Finance your next house, boat, spouse, etc. You've earned it.",
        ),
    }
}
