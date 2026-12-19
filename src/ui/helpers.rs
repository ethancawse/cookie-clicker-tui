//! Formatting, Milk/Wallpaper palettes, Building badges, Language table, and UI helpers.

use cookie_engine::data::{Pool, ALL_BGS, ALL_MILKS, BUILDINGS, MILKS, UPGRADES};
use cookie_engine::format::{beautify, say_time};
use cookie_engine::gains::{how_many_cookies_reset, how_much_prestige};
use cookie_engine::state::GAME_FPS;
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::THEME;

/// Keep the original upgrade order for seeded particles. Only membership in
/// the cookie pool is static; purchases can change on import or ascension.
pub(crate) fn cookie_icons<'a>(g: &GameState, icons: &'a mut Vec<[u16; 2]>) -> &'a [[u16; 2]] {
    static COOKIES: std::sync::LazyLock<Vec<(usize, [u16; 2])>> = std::sync::LazyLock::new(|| {
        UPGRADES.iter().enumerate().filter(|(_, u)| u.pool == Pool::Cookie)
            .map(|(id, u)| (id, u.icon)).collect()
    });
    icons.clear();
    icons.push([10, 0]);
    for &(id, icon) in COOKIES.iter() {
        if g.upgrades[id].bought {
            icons.push(icon);
        }
    }
    icons
}

pub fn fmt(g: &GameState, val: f64, floats: usize) -> String {
    beautify(val, floats, g.prefs.format)
}

pub fn fmt_time(g: &GameState, frames: f64) -> String {
    let s = strip_html(&say_time(frames, -1, GAME_FPS, &g.loc, g.prefs.format));
    if s.is_empty() {
        "0s".to_string()
    } else {
        s
    }
}

pub fn fmt_seconds(sec: f64) -> String {
    if !sec.is_finite() || sec <= 0.0 {
        return "0s".to_string();
    }
    let s = sec.ceil() as u64;
    if s < 60 {
        return format!("{s}s");
    }
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let rem = s % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m {rem:02}s")
    }
}

pub fn get_loc(g: &GameState, key: &str) -> String {
    strip_html(&g.loc.t(key))
}

pub fn bakery_title(g: &GameState) -> String {
    if g.loc.is_en {
        if g.bakery_name.ends_with(['s', 'S']) {
            format!("{}' bakery", g.bakery_name)
        } else {
            format!("{}'s bakery", g.bakery_name)
        }
    } else {
        strip_html(&g.loc.fmt("%1's bakery", &[&g.bakery_name]))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MilkVisual {
    pub name: &'static str,
    pub pic: &'static str,
    pub color: i32,
}

pub fn milk_color(pic: &str) -> i32 {
    match pic {
        "milkPlain.png" => 0xe8e4dc,
        "milkChocolate.png" => 0x825031,
        "milkRaspberry.png" => 0xd15278,
        "milkOrange.png" => 0xeb8c38,
        "milkCaramel.png" => 0xc78136,
        "milkBanana.png" => 0xedda68,
        "milkLime.png" => 0x85d450,
        "milkBlueberry.png" => 0x5278cf,
        "milkStrawberry.png" => 0xeb80a3,
        "milkVanilla.png" => 0xf2e6c9,
        "milkHoney.png" => 0xe3a829,
        "milkCoffee.png" => 0x63412b,
        "milkTea.png" => 0x99b86c,
        "milkCoconut.png" => 0xeef0f2,
        "milkCherry.png" => 0xbd2a45,
        "milkSpiced.png" => 0xbd663a,
        "milkMaple.png" => 0xa35624,
        "milkMint.png" => 0x70e3ba,
        "milkLicorice.png" => 0x3b3645,
        "milkRose.png" => 0xe38eab,
        "milkDragonfruit.png" => 0xdb3d8c,
        "milkMelon.png" => 0x91d973,
        "milkBlackcurrant.png" => 0x643080,
        "milkPeach.png" => 0xf2ad80,
        "milkHazelnut.png" => 0x9e6e44,
        "milkSoy.png" => 0xe3d9bc,
        "milkZebra.png" => 0xc8ccd4,
        "milkStars.png" => 0x3c2d8a,
        "milkFire.png" => 0xe85620,
        "milkBlood.png" => 0xab1d1d,
        "milkGold.png" => 0xf2ca46,
        "milkBlack.png" => 0x21242e,
        "milkGreenFire.png" => 0x3ee064,
        "milkBlueFire.png" => 0x4ab8ff,
        _ => 0xe8e4dc,
    }
}

pub fn get_milk_visual(g: &GameState) -> MilkVisual {
    let idx = (g.milk_progress.floor().max(0.0) as usize).min(MILKS.len() - 1);
    let mut m = &MILKS[idx];
    if g.milk_type != 0 && g.ascension_mode != 1 && (g.milk_type as usize) < ALL_MILKS.len() {
        m = &ALL_MILKS[g.milk_type as usize];
    }
    MilkVisual {
        name: m.name,
        pic: m.pic,
        color: milk_color(m.pic),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BuildingBadge {
    pub glyph: &'static str,
    pub color: i32,
}

pub const BUILDING_BADGES: [BuildingBadge; 20] = [
    BuildingBadge { glyph: ">", color: 0xd9e6f2 }, // Cursor
    BuildingBadge { glyph: "♀", color: 0xf0c8b0 }, // Grandma
    BuildingBadge { glyph: "♣", color: 0x6ee06e }, // Farm
    BuildingBadge { glyph: "^", color: 0xa3b0bf }, // Mine
    BuildingBadge { glyph: "F", color: 0xd4a64a }, // Factory
    BuildingBadge { glyph: "$", color: 0x62e685 }, // Bank
    BuildingBadge { glyph: "♦", color: 0xf2d06b }, // Temple
    BuildingBadge { glyph: "*", color: 0xb37cff }, // Wizard tower
    BuildingBadge { glyph: "▲", color: 0xff8c5a }, // Shipment
    BuildingBadge { glyph: "L", color: 0xffd55a }, // Alchemy lab
    BuildingBadge { glyph: "o", color: 0xd95cff }, // Portal
    BuildingBadge { glyph: "T", color: 0x66e0ff }, // Time machine
    BuildingBadge { glyph: "A", color: 0xff6688 }, // Antimatter condenser
    BuildingBadge { glyph: "+", color: 0x9ef5ff }, // Prism
    BuildingBadge { glyph: "$", color: 0xffe066 }, // Chancemaker
    BuildingBadge { glyph: "^", color: 0x8ca8ff }, // Fractal engine
    BuildingBadge { glyph: "J", color: 0xf7df1e }, // Javascript console
    BuildingBadge { glyph: "∞", color: 0xc280ff }, // Idleverse
    BuildingBadge { glyph: "O", color: 0xff99b8 }, // Cortex baker
    BuildingBadge { glyph: "☻", color: 0x80ffd4 }, // You
];

pub fn get_building_badge(id: usize) -> BuildingBadge {
    BUILDING_BADGES.get(id).copied().unwrap_or(BuildingBadge {
        glyph: "■",
        color: THEME.text,
    })
}

pub fn get_sugar_lump_type_name(kind: u8) -> &'static str {
    match kind {
        1 => "Bifurcated",
        2 => "Golden",
        3 => "Meaty",
        4 => "Caramelized",
        _ => "Normal",
    }
}

pub fn get_sugar_lump_color(kind: u8) -> i32 {
    match kind {
        1 => 0xffe5a3,
        2 => THEME.gold,
        3 => 0xd96859,
        4 => 0xe69b45,
        _ => THEME.lump,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BgTheme {
    pub pic: &'static str,
    pub base: i32,
    pub stripe: i32,
    pub vignette: i32,
    pub ray: i32,
}

pub fn bg_palette(pic: &'static str) -> BgTheme {
    match pic {
        "bgRed" => BgTheme { pic, base: 0x591717, stripe: 0x732020, vignette: 0x210707, ray: 0xff8a6b },
        "bgWhite" => BgTheme { pic, base: 0x8a8e94, stripe: 0x9fa4ab, vignette: 0x3b4047, ray: 0xffffff },
        "bgBlack" => BgTheme { pic, base: 0x121418, stripe: 0x1c2026, vignette: 0x050608, ray: 0x7b8a9e },
        "bgGold" => BgTheme { pic, base: 0x6e5318, stripe: 0x8c6b23, vignette: 0x2b1e07, ray: 0xffe47a },
        "bgSilver" => BgTheme { pic, base: 0x4f5761, stripe: 0x636d78, vignette: 0x1e2329, ray: 0xd9e4f0 },
        "bgCandy" => BgTheme { pic, base: 0x6b294c, stripe: 0x8c3863, vignette: 0x2b0d1d, ray: 0xff99cc },
        "bgChoco" => BgTheme { pic, base: 0x4a2d1b, stripe: 0x5e3b24, vignette: 0x1c0f08, ray: 0xe6a873 },
        "bgChocoDark" => BgTheme { pic, base: 0x29180f, stripe: 0x382216, vignette: 0x0f0804, ray: 0xb87c52 },
        "bgMint" => BgTheme { pic, base: 0x1c5948, stripe: 0x26735d, vignette: 0x0a241c, ray: 0x80ffda },
        "bgPink" => BgTheme { pic, base: 0x6e2c4e, stripe: 0x8c3a65, vignette: 0x2b0f1e, ray: 0xffa6d2 },
        "bgPurple" => BgTheme { pic, base: 0x3c1f63, stripe: 0x4f2b80, vignette: 0x160a26, ray: 0xc799ff },
        "bgSky" => BgTheme { pic, base: 0x245c8a, stripe: 0x3073ab, vignette: 0x0c2438, ray: 0xa6e4ff },
        "bgSnowy" => BgTheme { pic, base: 0x2c4d69, stripe: 0x3a6487, vignette: 0x10202e, ray: 0xd6f2ff },
        "bgStars" => BgTheme { pic, base: 0x0f1633, stripe: 0x18224d, vignette: 0x050714, ray: 0x85b6ff },
        "bgSpectrum" => BgTheme { pic, base: 0x332b5c, stripe: 0x4a3c7d, vignette: 0x141029, ray: 0xffe07a },
        "bgMoney" => BgTheme { pic, base: 0x1e4d29, stripe: 0x286636, vignette: 0x0a1f0f, ray: 0x8cff9c },
        "bgCoarse" => BgTheme { pic, base: 0x473b30, stripe: 0x594b3d, vignette: 0x1c1611, ray: 0xd9c2a3 },
        "bgFoil" => BgTheme { pic, base: 0x4a4f59, stripe: 0x616875, vignette: 0x1a1d24, ray: 0xe0ecff },
        "bgPaint" => BgTheme { pic, base: 0x334766, stripe: 0x466087, vignette: 0x121b29, ray: 0xffcf80 },
        "bgYellowBlue" => BgTheme { pic, base: 0x21456b, stripe: 0x6b5e21, vignette: 0x0c1b2b, ray: 0xffe873 },
        "bgBW" => BgTheme { pic, base: 0x2e2e2e, stripe: 0x454545, vignette: 0x0e0e0e, ray: 0xcccccc },
        "grandmas1" => BgTheme { pic, base: 0x3d1c24, stripe: 0x4f2530, vignette: 0x17090d, ray: 0xd96b7a },
        "grandmas2" => BgTheme { pic, base: 0x4d161b, stripe: 0x631c23, vignette: 0x1f0709, ray: 0xe85454 },
        "grandmas3" => BgTheme { pic, base: 0x5e0f12, stripe: 0x781418, vignette: 0x260405, ray: 0xff3d3d },
        _ => BgTheme { pic: "bgBlue", base: 0x163759, stripe: 0x1d4873, vignette: 0x081321, ray: 0x68b8ff },
    }
}

pub fn get_background_theme(g: &GameState) -> BgTheme {
    let selected = ALL_BGS.get(g.bg_type).filter(|bg| {
        g.bg_type != 0 && g.ascension_mode != 1 && !(g.prefs.not_scary && bg.pic.starts_with("grandmas"))
    });
    let pic = if let Some(bg) = selected {
        bg.pic
    } else if !g.prefs.not_scary && g.elder_wrath >= 3 {
        "grandmas3"
    } else if !g.prefs.not_scary && g.elder_wrath == 2 {
        "grandmas2"
    } else if !g.prefs.not_scary && g.elder_wrath == 1 {
        "grandmas1"
    } else if g.season == "fools" {
        "bgMoney"
    } else {
        "bgBlue"
    };
    bg_palette(pic)
}

pub fn building_name(g: &GameState, id: usize) -> String {
    let def = &BUILDINGS[id];
    if g.season == "fools" {
        def.fool_name.to_string()
    } else {
        let key = format!("[Building name {}]{}", id + 1, def.name);
        let t = g.loc.t(&key);
        if t.is_empty() || t == key {
            def.name.to_string()
        } else {
            strip_html(&t)
        }
    }
}

pub fn get_pending_prestige(g: &GameState) -> (f64, f64, f64) {
    let total = g.cookies_reset + g.cookies_earned;
    let total_ascend = how_much_prestige(total).floor();
    let pending = (total_ascend - g.prestige).max(0.0);
    let cur_need = how_many_cookies_reset(total_ascend);
    let next_need = how_many_cookies_reset(total_ascend + 1.0);
    let span = (next_need - cur_need).max(1.0);
    let frac = ((total - cur_need) / span).clamp(0.0, 1.0);
    (pending, frac, next_need - total)
}

pub const ASCENSION_MODES: &[(&str, &str)] = &[
    (
        "Standard",
        "Play with your full heavenly upgrades, prestige bonus, and permanent upgrade slots.",
    ),
    (
        "Born again",
        "Start fresh with no prestige bonuses or heavenly upgrades. Unlocks challenge achievements (True Neverclick, Hardcore, Speed Baking I-III).",
    ),
];

pub const MUSIC_TRACKS: &[(&str, &str)] = &[
    ("click.mp3", "Click (Main Theme)"),
    ("preclick.mp3", "Preclick (Intro)"),
    ("grandmapocalypse.mp3", "Grandmapocalypse"),
    ("ascend.mp3", "Ascend (Heavenly)"),
];
