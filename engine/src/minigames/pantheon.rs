//! Complete Cookie Clicker v2.053 Pantheon minigame (Temple, building 6) (`minigamePantheon.js`).

use crate::data::PANTHEON_GODS;
use crate::format::{beautify, say_time};
use crate::state::GameState;

pub const PANTHEON_SLOT_NAMES: [&str; 3] = ["Diamond", "Ruby", "Jade"];

impl GameState {
    pub fn pantheon_use_swap(&mut self, n: u32) {
        self.pantheon.swap_t = self.current_time_ms();
        self.pantheon.swaps = self.pantheon.swaps.saturating_sub(n);
    }

    pub fn pantheon_slot_god_raw(&mut self, god_id: usize, slot: i32) -> bool {
        if god_id >= PANTHEON_GODS.len() {
            return false;
        }
        let prev_slot = self.pantheon.god_slot[god_id];
        if prev_slot == slot {
            return false;
        }
        if prev_slot >= 0 {
            self.pantheon.slot[prev_slot as usize] = -1;
        }
        if slot >= 0 && (slot as usize) < 3 {
            let existing = self.pantheon.slot[slot as usize];
            if existing >= 0 {
                self.pantheon.god_slot[existing as usize] = prev_slot;
                if prev_slot >= 0 {
                    self.pantheon.slot[prev_slot as usize] = existing;
                }
            }
            self.pantheon.slot[slot as usize] = god_id as i32;
            self.pantheon.god_slot[god_id] = slot;
        } else {
            self.pantheon.god_slot[god_id] = -1;
        }
        self.recalculate_gains = true;
        true
    }

    /// Player-initiated spirit placement (consumes 1 worship swap when placing into a slot; free to unslot!).
    pub fn pantheon_place_god(&mut self, god_id: usize, target_slot: i32) -> bool {
        if god_id >= PANTHEON_GODS.len() {
            return false;
        }
        let cur_slot = self.pantheon.god_slot[god_id];
        if cur_slot == target_slot {
            return false;
        }
        if target_slot >= 0 && (target_slot as usize) < 3 {
            if self.pantheon.swaps == 0 {
                self.play_sound("snd/sell1.mp3", 0.75);
                return false;
            }
            self.pantheon_use_swap(1);
            self.pantheon.last_swap_t = 0.0;
            self.pantheon_slot_god_raw(god_id, target_slot);
            self.play_sound("snd/tick.mp3", 1.0);
            self.play_sound("snd/spirit.mp3", 0.5);
            true
        } else {
            // Unslot is free!
            self.pantheon_slot_god_raw(god_id, -1);
            self.play_sound("snd/sell1.mp3", 0.75);
            true
        }
    }

    pub fn pantheon_refill_lump(&mut self) -> bool {
        if self.pantheon.swaps >= 3 {
            return false;
        }
        if !self.spend_lump_for_refill(1.0) {
            return false;
        }
        self.pantheon.swaps = 3;
        self.pantheon.swap_t = self.current_time_ms();
        let p = (self.rng.next_f64() * 3.0).floor() as u8 + 1;
        self.play_sound(&format!("snd/pop{p}.mp3"), 0.75);
        true
    }

    pub fn pantheon_swap_cooldown_ms(&self) -> f64 {
        let hour = 1000.0 * 60.0 * 60.0;
        let t = match self.pantheon.swaps {
            0 => hour * 16.0,
            1 => hour * 4.0,
            _ => hour,
        };
        (self.pantheon.swap_t + t - self.current_time_ms()).max(0.0)
    }

    pub fn pantheon_logic(&mut self) {
        let hour = 1000.0 * 60.0 * 60.0;
        let t = match self.pantheon.swaps {
            0 => hour * 16.0,
            1 => hour * 4.0,
            _ => hour,
        };
        let now = self.current_time_ms();
        if self.pantheon.swaps < 3 && (self.pantheon.swap_t + t - now) <= 0.0 {
            self.pantheon.swaps += 1;
            self.pantheon.swap_t = now;
        }
        self.pantheon.last_swap_t += 1.0;
    }

    pub fn pantheon_save(&self) -> String {
        let p = &self.pantheon;
        format!(
            "{}/{}/{} {} {} {}",
            p.slot[0],
            p.slot[1],
            p.slot[2],
            p.swaps,
            p.swap_t,
            if self.buildings[6].on_minigame { 1 } else { 0 }
        )
    }

    pub fn pantheon_load(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.pantheon.slot = [-1, -1, -1];
        self.pantheon.god_slot = [-1; 11];
        let parts: Vec<&str> = s.split(' ').collect();
        if let Some(slots) = parts.first() {
            for (slot_idx, tok) in slots.split('/').take(3).enumerate() {
                if let Ok(gid) = tok.parse::<i32>() {
                    if gid >= 0 && (gid as usize) < PANTHEON_GODS.len() {
                        self.pantheon_slot_god_raw(gid as usize, slot_idx as i32);
                    }
                }
            }
        }
        self.pantheon.swaps = parts
            .get(1)
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(3.0) as u32;
        self.pantheon.swap_t = parts
            .get(2)
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or_else(|| self.current_time_ms());
        if let Some(on) = parts.get(3).and_then(|x| x.parse::<i32>().ok()) {
            if on != 0 && self.ascension_mode != 1 {
                self.buildings[6].on_minigame = true;
            }
        }
    }

    pub fn pantheon_reset(&mut self) {
        self.pantheon.swaps = 3;
        self.pantheon.swap_t = self.current_time_ms();
        self.pantheon.slot = [-1, -1, -1];
        self.pantheon.god_slot = [-1; 11];
    }

    pub fn pantheon_active_desc(&self, god_id: usize) -> Option<String> {
        let key = PANTHEON_GODS.get(god_id)?.key;
        match key {
            "ages" => {
                let god_lvl = self.has_god("ages");
                let now = self.current_time_ms();
                let mult = match god_lvl {
                    1 => 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 3.0)) * std::f64::consts::PI * 2.0).sin(),
                    2 => 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 12.0)) * std::f64::consts::PI * 2.0).sin(),
                    3 => 0.15 * ((now / 1000.0 / (60.0 * 60.0 * 24.0)) * std::f64::consts::PI * 2.0).sin(),
                    _ => 0.0,
                };
                Some(format!(
                    "Current bonus: {}{}%",
                    if mult < 0.0 { "-" } else { "+" },
                    beautify(mult.abs() * 100.0, 2, self.prefs.format)
                ))
            }
            "order" => {
                let active = if self.buildings_owned % 10 == 0 {
                    "Effect is active."
                } else {
                    "Effect is inactive."
                };
                Some(format!(
                    "Buildings owned: {}<br>{active}",
                    beautify(self.buildings_owned as f64, 0, self.prefs.format)
                ))
            }
            _ => None,
        }
    }

    pub fn pantheon_god_tooltip(&self, id: usize) -> String {
        let g = &PANTHEON_GODS[id];
        let bg = format!(
            "background-position:{}px {}px;",
            -(g.icon[0] as i32) * 48,
            -(g.icon[1] as i32) * 48
        );
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipGod\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">{}</div><div class=\"line\"></div><div class=\"description\">{}<div>Diamond: {}</div><div>Ruby: {}</div><div>Jade: {}</div>{}<q>{}</q></div></div>",
            g.name, g.desc_before, g.desc1, g.desc2, g.desc3, g.desc_after, g.quote
        )
    }

    pub fn pantheon_slot_tooltip(&self, slot_idx: usize) -> String {
        let gid = self.pantheon.slot[slot_idx];
        if gid < 0 {
            return format!(
                "<div style=\"padding:8px 4px;min-width:300px;\"><div class=\"name\">{} slot (empty)</div><div class=\"line\"></div><div class=\"description\">Drag a spirit onto this slot to assign it.</div></div>",
                PANTHEON_SLOT_NAMES[slot_idx]
            );
        }
        let g = &PANTHEON_GODS[gid as usize];
        let bg = format!(
            "background-position:{}px {}px;",
            -(g.icon[0] as i32) * 48,
            -(g.icon[1] as i32) * 48
        );
        let eff_slot = if self.has_aura("Supreme Intellect") {
            slot_idx.saturating_sub(1)
        } else {
            slot_idx
        };
        let active = self
            .pantheon_active_desc(gid as usize)
            .map(|s| format!("<div class=\"templeEffectOn\">{s}</div>"))
            .unwrap_or_default();
        let tier = |idx: usize, label: &str, desc: &str| -> String {
            if idx == eff_slot {
                format!("<div><b class=\"green\">&bull; {label} (active):</b> {desc}</div>")
            } else {
                format!("<div style=\"opacity:0.65;\">{label}: {desc}</div>")
            }
        };
        format!(
            "<div style=\"padding:8px 4px;min-width:350px;\" id=\"tooltipPantheonSlot\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;{bg}\"></div><div class=\"name\">{} slot — {}</div><div class=\"line\"></div>{active}<div class=\"description\">{}{}{}{}{}<q>{}</q></div></div>",
            PANTHEON_SLOT_NAMES[slot_idx],
            g.name,
            g.desc_before,
            tier(0, "Diamond", g.desc1),
            tier(1, "Ruby", g.desc2),
            tier(2, "Jade", g.desc3),
            g.desc_after,
            g.quote
        )
    }

    pub fn pantheon_refill_tooltip(&self) -> String {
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
            "<div style=\"padding:8px;width:300px;font-size:11px;text-align:center;\">Click to refill all your worship swaps for <span class=\"price lump\">1 sugar lump</span>.<br><small>{cd}</small></div>"
        )
    }
}
