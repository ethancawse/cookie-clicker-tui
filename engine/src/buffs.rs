//! All 27 Cookie Clicker v2.053 Buff archetypes & lifecycle (`main.js:13741-14198`).

use crate::data::{BUFF_TYPE_NAMES, BUILDINGS};
use crate::format::{beautify, say_time};
use crate::state::{Buff, GameState};

/// Exact `Game.goldenCookieBuildingBuffs` names for all 20 buildings (`main.js:5678-5699`).
pub const BUILDING_BUFF_NAMES: &[(&str, &str)] = &[
    ("High-five", "Slap to the face"),
    ("Congregation", "Senility"),
    ("Luxuriant harvest", "Locusts"),
    ("Ore vein", "Cave-in"),
    ("Oiled-up", "Jammed machinery"),
    ("Juicy profits", "Recession"),
    ("Fervent adoration", "Crisis of faith"),
    ("Manabloom", "Magivores"),
    ("Delicious lifeforms", "Black holes"),
    ("Breakthrough", "Lab disaster"),
    ("Righteous cataclysm", "Dimensional calamity"),
    ("Golden ages", "Time jam"),
    ("Extra cycles", "Predictable tragedy"),
    ("Solar flare", "Eclipse"),
    ("Winning streak", "Dry spell"),
    ("Macrocosm", "Microcosm"),
    ("Refactoring", "Antipattern"),
    ("Cosmic nursery", "Big crunch"),
    ("Brainstorm", "Brain freeze"),
    ("Deduplication", "Clone strike"),
];

pub const BUILDING_ICON_COLS: &[u16] = &[
    0, 1, 2, 3, 4, 15, 16, 17, 5, 6, 7, 8, 13, 14, 19, 20, 32, 33, 34, 35,
];

impl GameState {
    pub fn has_buff(&self, name: &str) -> Option<&Buff> {
        self.buffs.get(name)
    }

    pub fn has_buff_mut(&mut self, name: &str) -> Option<&mut Buff> {
        self.buffs.get_mut(name)
    }

    pub fn kill_buff(&mut self, name: &str) {
        if let Some(b) = self.buffs.get_mut(name) {
            b.time = 0.0;
        }
    }

    pub fn kill_buffs(&mut self) {
        self.buffs.clear();
        self.recalculate_gains = true;
        self.store_to_refresh = true;
    }

    /// Exact port of `Game.gainBuff(type, time_secs, arg1, arg2, arg3)` (`main.js:13748-13793`).
    pub fn gain_buff(
        &mut self,
        type_name: &str,
        time_secs: f64,
        arg1: f64,
        arg2: f64,
        arg3: f64,
    ) -> Option<String> {
        let type_id = BUFF_TYPE_NAMES.iter().position(|&n| n == type_name)? as u8;
        let raw_fmt = self.prefs.format;
        let fps = self.fps;
        let dur_frames = time_secs * fps;
        let time_str = say_time(dur_frames, -1, fps, &self.loc, raw_fmt);
        let has_dragon_fang = self.has("Dragon fang");

        let mut pow = arg1;
        let (name, dname, desc, icon, add, max, mult_cps, mult_click, power, aura) = match type_name {
            "frenzy" => (
                "Frenzy".to_string(),
                self.loc.t("Frenzy"),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [10, 14],
                true, false, Some(pow), None, None, 1,
            ),
            "blood frenzy" => (
                "Elder frenzy".to_string(),
                self.loc.t("Elder frenzy"),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [29, 6],
                true, false, Some(pow), None, None, 1,
            ),
            "clot" => (
                "Clot".to_string(),
                self.loc.t("Clot"),
                self.loc.fmt("Cookie production halved for %1!", &[&time_str]),
                [15, 5],
                true, false, Some(pow), None, None, 2,
            ),
            "dragon harvest" => {
                if has_dragon_fang {
                    pow = (pow * 1.1).ceil();
                }
                (
                    "Dragon Harvest".to_string(),
                    self.loc.t("Dragon Harvest"),
                    self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                    [10, 25],
                    true, false, Some(pow), None, None, 1,
                )
            }
            "everything must go" => (
                "Everything must go".to_string(),
                self.loc.t("Everything must go"),
                self.loc.fmt("All buildings are %1% cheaper for %2!", &[&format!("{pow}"), &time_str]),
                [17, 6],
                true, false, None, None, Some(pow), 1,
            ),
            "cursed finger" => (
                "Cursed finger".to_string(),
                self.loc.t("Cursed finger"),
                self.loc.fmt(
                    "Cookie production halted for %1,<br>but each click is worth %2 of CpS.",
                    &[&time_str, &time_str],
                ),
                [12, 17],
                true, false, Some(0.0), None, Some(pow), 1,
            ),
            "click frenzy" => (
                "Click frenzy".to_string(),
                self.loc.t("Click frenzy"),
                self.loc.fmt("Clicking power x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [0, 14],
                true, false, None, Some(pow), None, 1,
            ),
            "dragonflight" => {
                if has_dragon_fang {
                    pow = (pow * 1.1).ceil();
                }
                (
                    "Dragonflight".to_string(),
                    self.loc.t("Dragonflight"),
                    self.loc.fmt("Clicking power x%1 for %2!", &[&format!("{pow}"), &time_str]),
                    [0, 25],
                    true, false, None, Some(pow), None, 1,
                )
            }
            "cookie storm" => (
                "Cookie storm".to_string(),
                self.loc.t("Cookie storm"),
                self.loc.t("Cookies everywhere!"),
                [22, 6],
                true, false, None, None, Some(pow), 1,
            ),
            "building buff" => {
                let bid = (arg2 as usize).min(BUILDINGS.len() - 1);
                let bname = BUILDING_BUFF_NAMES[bid].0;
                let pct = beautify((pow * 100.0 - 100.0).ceil(), 0, raw_fmt);
                let amt = self.buildings[bid].amount;
                let amt_str = beautify(amt as f64, 0, raw_fmt);
                let amt_label = self.loc.plural(&format!("%1 {}", BUILDINGS[bid].single), amt as f64, &amt_str);
                let desc = format!(
                    "Your {amt_label} are boosting your CpS!<br>Cookie production +{pct}% for {time_str}!"
                );
                (
                    bname.to_string(),
                    bname.to_string(),
                    desc,
                    [BUILDING_ICON_COLS[bid], 14],
                    true, false, Some(pow), None, None, 1,
                )
            }
            "building debuff" => {
                let bid = (arg2 as usize).min(BUILDINGS.len() - 1);
                let bname = BUILDING_BUFF_NAMES[bid].1;
                let pct = beautify((pow * 100.0 - 100.0).ceil(), 0, raw_fmt);
                let amt = self.buildings[bid].amount;
                let amt_str = beautify(amt as f64, 0, raw_fmt);
                let amt_label = self.loc.plural(&format!("%1 {}", BUILDINGS[bid].single), amt as f64, &amt_str);
                let desc = format!(
                    "Your {amt_label} are rusting your CpS!<br>Cookie production {pct}% slower for {time_str}!"
                );
                (
                    bname.to_string(),
                    bname.to_string(),
                    desc,
                    [BUILDING_ICON_COLS[bid], 15],
                    true, false, Some(1.0 / pow.max(0.0001)), None, None, 2,
                )
            }
            "sugar blessing" => (
                "Sugar blessing".to_string(),
                self.loc.t("Sugar blessing"),
                self.loc.fmt("You find %1% more golden cookies for the next %2.", &["10", &time_str]),
                [29, 16],
                false, false, None, None, None, 0,
            ),
            "haggler luck" => (
                "Haggler's luck".to_string(),
                self.loc.t("Haggler's luck"),
                self.loc.fmt("All upgrades are %1% cheaper for %2!", &[&format!("{pow}"), &time_str]),
                [25, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "haggler misery" => (
                "Haggler's misery".to_string(),
                self.loc.t("Haggler's misery"),
                self.loc.fmt("All upgrades are %1% pricier for %2!", &[&format!("{pow}"), &time_str]),
                [25, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "pixie luck" => (
                "Crafty pixies".to_string(),
                self.loc.t("Crafty pixies"),
                self.loc.fmt("All buildings are %1% cheaper for %2!", &[&format!("{pow}"), &time_str]),
                [26, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "pixie misery" => (
                "Nasty goblins".to_string(),
                self.loc.t("Nasty goblins"),
                self.loc.fmt("All buildings are %1% pricier for %2!", &[&format!("{pow}"), &time_str]),
                [26, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "magic adept" => (
                "Magic adept".to_string(),
                self.loc.t("Magic adept"),
                self.loc.fmt("Spells backfire %1 times less for %2.", &[&format!("{pow}"), &time_str]),
                [29, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "magic inept" => (
                "Magic inept".to_string(),
                self.loc.t("Magic inept"),
                self.loc.fmt("Spells backfire %1 times more for %2.", &[&format!("{pow}"), &time_str]),
                [29, 11],
                false, true, None, None, Some(pow), 0,
            ),
            "devastation" => (
                "Devastation".to_string(),
                self.loc.t("Devastation"),
                self.loc.fmt(
                    "Clicking power +%1% for %2!",
                    &[&format!("{}", (pow * 100.0 - 100.0).floor() as i64), &time_str],
                ),
                [23, 18],
                false, true, None, Some(pow), None, 1,
            ),
            "sugar frenzy" => (
                "Sugar frenzy".to_string(),
                self.loc.t("Sugar frenzy"),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [29, 14],
                true, false, Some(pow), None, None, 0,
            ),
            "loan 1" => (
                "Loan 1".to_string(),
                self.loc.fmt("Loan %1", &["1"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "loan 1 interest" => (
                "Loan 1 (interest)".to_string(),
                self.loc.fmt("Loan %1 (interest)", &["1"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "loan 2" => (
                "Loan 2".to_string(),
                self.loc.fmt("Loan %1", &["2"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "loan 2 interest" => (
                "Loan 2 (interest)".to_string(),
                self.loc.fmt("Loan %1 (interest)", &["2"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "loan 3" => (
                "Loan 3".to_string(),
                self.loc.fmt("Loan %1", &["3"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "loan 3 interest" => (
                "Loan 3 (interest)".to_string(),
                self.loc.fmt("Loan %1 (interest)", &["3"]),
                self.loc.fmt("Cookie production x%1 for %2!", &[&format!("{pow}"), &time_str]),
                [1, 33],
                false, true, Some(pow), None, Some(pow), 0,
            ),
            "gifted out" => (
                "Gifted out".to_string(),
                self.loc.t("Gifted out"),
                self.loc.fmt("Can't send or receive gifts again for %1.", &[&time_str]),
                [34, 6],
                false, true, None, None, Some(pow), 0,
            ),
            _ => return None,
        };

        if let Some(existing) = self.buffs.get_mut(&name) {
            if max {
                existing.time = existing.time.max(dur_frames);
            }
            if add {
                existing.time += dur_frames;
            }
            if !max && !add {
                existing.time = dur_frames;
            }
            existing.max_time = existing.time;
        } else {
            let id = self.next_buff_id;
            self.next_buff_id += 1;
            self.buffs.insert(
                name.clone(),
                Buff {
                    id,
                    type_id,
                    type_name: type_name.to_string(),
                    name: name.clone(),
                    dname,
                    desc,
                    icon,
                    time: dur_frames,
                    max_time: dur_frames,
                    mult_cps,
                    mult_click,
                    power,
                    arg1,
                    arg2,
                    arg3,
                    aura,
                    add,
                    max,
                    visible: true,
                },
            );
        }

        self.recalculate_gains = true;
        self.store_to_refresh = true;
        Some(name)
    }

    pub fn update_buffs(&mut self) {
        let mut expired: Vec<(String, String)> = Vec::new();
        for (k, b) in self.buffs.iter_mut() {
            b.time -= 1.0;
            if b.time <= 0.0 {
                expired.push((k.clone(), b.type_name.clone()));
            }
        }
        if !expired.is_empty() {
            for (k, tname) in expired {
                self.buffs.remove(&k);
                // Loan 1/2/3 onDie triggers the corresponding interest debuff!
                match tname.as_str() {
                    "loan 1" => {
                        self.gain_buff("loan 1 interest", 60.0 * 240.0, 0.25, 0.0, 0.0);
                        let title = self.loc.t("Loan over");
                        let desc = self.loc.t("Your loan has expired, and you must now repay the interest.");
                        self.notify(&title, &desc, [1, 33], 0.0);
                    }
                    "loan 2" => {
                        self.gain_buff("loan 2 interest", 60.0 * 40.0, 0.1, 0.0, 0.0);
                        let title = self.loc.t("Loan over");
                        let desc = self.loc.t("Your loan has expired, and you must now repay the interest.");
                        self.notify(&title, &desc, [1, 33], 0.0);
                    }
                    "loan 3" => {
                        self.gain_buff("loan 3 interest", 60.0 * 7200.0, 0.8, 0.0, 0.0);
                        let title = self.loc.t("Loan over");
                        let desc = self.loc.t("Your loan has expired, and you must now repay the interest.");
                        self.notify(&title, &desc, [1, 33], 0.0);
                    }
                    _ => {}
                }
            }
            self.recalculate_gains = true;
            self.store_to_refresh = true;
        }
    }
}
