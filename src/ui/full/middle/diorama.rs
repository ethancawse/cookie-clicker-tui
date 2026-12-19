//! Building canvas contents exactly as `Game.Object.draw` (`main.js:8236`)
//! lays them out: every pic is placed with `Math.seedrandom(seed+' '+id+' '+i)`,
//! so the same save shows the same scene. Grandma name tags and clone titles
//! use the original's seeded draws too.

use cookie_engine::prng::SeedRng;
use cookie_engine::GameState;

use crate::ui::helpers::fmt;
use crate::ui::middle_panel::{romanize, BUILDING_ART, GRANDMA_NAMES, GRANDMA_TYPES};
use crate::ui::state::{DioramaPic, UiState};

/// Marks `UiState::diorama_key` entries built here, so the cell renderer's
/// own layout and this one never reuse each other's pics.
const KEY_PREFIX: &str = "full:";

/// The grandma pics available now, in `Game.Objects['Grandma'].art.pic` order.
fn grandma_list(g: &GameState) -> (Vec<&'static str>, u64) {
    let mut list = vec!["grandma"];
    let mut mask = 0u64;
    for (i, &(upgrade, pic)) in GRANDMA_TYPES.iter().enumerate() {
        if g.has(upgrade) {
            list.push(pic);
            mask |= 1 << i;
        }
    }
    if g.season == "christmas" {
        list.push("elfGrandma");
        mask |= 1 << 30;
    }
    if g.season == "easter" {
        list.push("bunnyGrandma");
        mask |= 1 << 31;
    }
    (list, mask)
}

/// Fill `state.diorama_pics[bid]` for a canvas `canvas_w` px wide.
pub(crate) fn ensure_pics(state: &mut UiState, g: &GameState, bid: usize, canvas_w: f64) {
    let spec = &BUILDING_ART[bid];
    let per = spec.w / spec.rows as f64;
    let max_i = ((canvas_w / per + 1.0).floor() as usize).min(g.buildings[bid].amount as usize);
    let (list, mask) = if spec.grandma { grandma_list(g) } else { (Vec::new(), 0) };
    let (key_seed, count, key_mask) = &state.diorama_key[bid];
    if *count == max_i && *key_mask == mask && key_seed.strip_prefix(KEY_PREFIX) == Some(g.seed.as_str()) {
        return;
    }
    let rows = spec.rows.max(1);
    let mut pics = Vec::with_capacity(max_i);
    let mut prev_frame = 0usize;
    for i in 0..max_i {
        let mut rng = SeedRng::from_seed(&format!("{} {bid} {i}", g.seed));
        let (x, y) = if rows != 1 {
            let x = (i / rows) as f64 * spec.w + ((i % rows) as f64 / rows as f64) * spec.w
                + ((rng.next_f64() - 0.5) * spec.xv).floor()
                + spec.ox;
            let y = 32.0 + ((rng.next_f64() - 0.5) * spec.yv).floor()
                + (-(rows as f64) / 2.0 * 32.0 / 2.0 + (i % rows) as f64 * 32.0 / 2.0)
                + spec.oy;
            (x, y)
        } else {
            let x = i as f64 * spec.w + ((rng.next_f64() - 0.5) * spec.xv).floor() + spec.ox;
            let y = 32.0 + ((rng.next_f64() - 0.5) * spec.yv).floor() + spec.oy;
            (x, y)
        };
        let pic = if spec.grandma {
            format!("{}.png", rng.choose(&list).copied().unwrap_or("grandma"))
        } else {
            spec.pic.to_string()
        };
        let frame = if spec.frames > 1 {
            let f = (prev_frame + (rng.next_f64() * (spec.frames - 1) as f64 + 1.0).floor() as usize) % spec.frames;
            prev_frame = f;
            f as i32
        } else {
            -1
        };
        pics.push(DioramaPic { x: x.floor(), y: y.floor(), z: y, pic, id: i, frame });
    }
    pics.sort_by(|a, b| a.z.total_cmp(&b.z));
    state.diorama_pics[bid] = pics;
    state.diorama_key[bid] = (format!("{KEY_PREFIX}{}", g.seed), max_i, mask);
}

/// A hovered grandma's tag (`main.js:8402-8418`), in canvas px.
pub(crate) struct GrandmaTag {
    pub text: String,
    /// Left edge before clamping; the caller clamps with the measured width.
    pub x_offset: f64,
    pub y: f64,
}

pub(crate) fn grandma_tag(g: &GameState, level: u32, pic_id: usize) -> GrandmaTag {
    let mut rng = SeedRng::from_seed(&format!("{} {pic_id}", g.seed));
    // `new Date(2013,7,8)`, the game's release.
    let years = (g.current_time_ms() - 1_375_920_000_000.0) / (1000.0 * 60.0 * 60.0 * 24.0 * 365.0) + rng.next_f64();
    let name = rng.choose(GRANDMA_NAMES).copied().unwrap_or("Granny");
    let age = (70.0 + rng.next_f64() * 30.0 + years + level as f64).floor();
    let text = g.loc.fmt("%1, age %2", &[name, &fmt(g, age, 0)]);
    let x_offset = rng.next_f64() * 32.0 - 16.0;
    let y = 4.0 + rng.next_f64() * 8.0 - 4.0;
    GrandmaTag { text, x_offset, y }
}

const CLONE_SUFFIXES: &[&str] = &[", Jr.", ", Esq.", ", Etc.", ", Cont'd", ", and so forth"];
const CLONE_NICKNAMES: &[&str] = &[
    "The Menace", "The Artisan", "The Relative", "The Twin", "The Specialist", "The Officer", "The Snitch",
    "The Simpleton", "The Genius", "The Conformist", "The Mistake", "The Accident", "Lab-grown", "Vat Kid",
    "Photocopy", "Cloney", "Ditto", "Accounted For", "Twitchy", "Wacky", "Zen", "Rinse & Repeat",
    "Spitting Image", "Passing Resemblance", "Nickname", "Make It So", "Deja-vu", "Cookie", "Clicky", "Orteil",
    "But Better", "Guess Who", "Transplant Fodder", "Furthermore", "One More Thing", "Liquid", "Second Chance",
    "Offspring", "Mulligan", "Spare Parts",
];

/// A hovered clone's title (`main.js:8423-8445`).
pub(crate) fn clone_title(g: &GameState, pic_id: usize) -> String {
    let mut rng = SeedRng::from_seed(&format!("{} cloneTitle", g.seed));
    let kind = (rng.next_f64() * 3.0).floor() as usize;
    let mut rng = SeedRng::from_seed(&format!("{} clone {pic_id}", g.seed));
    let number = format!("{} #{}", g.loc.t("Clone"), (rng.next_f64() * 500.0 + pic_id as f64 * 500.0 + 1.0).floor());
    // The original builds all three candidates, so each consumes its draws.
    let suffix = if rng.next_f64() < 0.05 { rng.choose(CLONE_SUFFIXES).copied().unwrap_or("") } else { "" };
    let named = format!("{} {}{suffix}", g.bakery_name, romanize(pic_id + 2));
    let titles = [
        "Lil' $".to_string(),
        "Mini-$".into(),
        format!("$ {}", pic_id + 2),
        format!("Attempt {}", pic_id + 1),
        format!("Experiment {}", pic_id + 1),
        "Not $".into(),
        "$, again".into(),
        "$, the sequel".into(),
        format!("$ {} Electric Boogaloo", pic_id + 2),
        "Also $".into(),
        "$ (remixed)".into(),
        "The Other $".into(),
        "$, The Next Generation".into(),
        format!("$, part {}", romanize(pic_id + 2)),
        "Revenge of $".into(),
        "The Return of $".into(),
        "$ reborn".into(),
        "$ in the flesh".into(),
    ];
    let title = rng.choose(&titles).cloned().unwrap_or_default();
    let nick = format!("$ \"{}\" McClone", rng.choose(CLONE_NICKNAMES).copied().unwrap_or(""));
    let fancy = if rng.next_f64() < 0.5 { title } else { nick }.replacen('$', &g.bakery_name, 1);
    match kind {
        0 => number,
        1 => named,
        _ => fancy,
    }
}
