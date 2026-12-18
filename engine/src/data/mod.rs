//! Exact Cookie Clicker v2.053 static data tables (IDs, prices, icons, tiers, pools, minigames).
//! Zero runtime JavaScript dependencies.

pub mod achievements;
pub mod buildings;
pub mod minigames;
pub mod specials;
pub mod upgrades;

pub use achievements::*;
pub use buildings::*;
pub use minigames::*;
pub use specials::*;
pub use upgrades::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pool {
    Normal,
    Cookie,
    Prestige,
    Toggle,
    Tech,
    Debug,
}

impl Pool {
    pub fn as_str(self) -> &'static str {
        match self {
            Pool::Normal => "",
            Pool::Cookie => "cookie",
            Pool::Prestige => "prestige",
            Pool::Toggle => "toggle",
            Pool::Tech => "tech",
            Pool::Debug => "debug",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AchievPool {
    Normal,
    Shadow,
    Dungeon,
}

impl AchievPool {
    pub fn as_str(self) -> &'static str {
        match self {
            AchievPool::Normal => "normal",
            AchievPool::Shadow => "shadow",
            AchievPool::Dungeon => "dungeon",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TierId {
    Num(u8),
    Synergy1,
    Synergy2,
    Fortune,
}

impl TierId {
    pub fn as_key(self) -> &'static str {
        match self {
            TierId::Num(0) => "0",
            TierId::Num(1) => "1",
            TierId::Num(2) => "2",
            TierId::Num(3) => "3",
            TierId::Num(4) => "4",
            TierId::Num(5) => "5",
            TierId::Num(6) => "6",
            TierId::Num(7) => "7",
            TierId::Num(8) => "8",
            TierId::Num(9) => "9",
            TierId::Num(10) => "10",
            TierId::Num(11) => "11",
            TierId::Num(12) => "12",
            TierId::Num(13) => "13",
            TierId::Num(14) => "14",
            TierId::Num(15) => "15",
            TierId::Num(_) => "0",
            TierId::Synergy1 => "synergy1",
            TierId::Synergy2 => "synergy2",
            TierId::Fortune => "fortune",
        }
    }

    pub fn num(self) -> u8 {
        match self {
            TierId::Num(n) => n,
            _ => 0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PowerKind {
    Fixed,
    HeartBiscuit,
    SugarCrystalCookies,
}

#[derive(Copy, Clone, Debug)]
pub struct BuildingDef {
    pub id: usize,
    pub name: &'static str,
    pub single: &'static str,
    pub plural: &'static str,
    pub action_name: &'static str,
    pub desc: &'static str,
    pub icon: u16,
    pub base_price: f64,
    pub base_cps: f64,
    pub art_bg: &'static str,
    pub art_pic: &'static str,
    pub art_w: u16,
    pub minigame_name: &'static str,
    pub grandma_upgrade: Option<u16>,
    pub fortune_upgrade: Option<u16>,
    pub level10_achiev: Option<u16>,
    pub tiered_upgrades: &'static [(TierId, u16)],
    pub tiered_achievs: &'static [(u8, u16)],
    pub prod_achievs: &'static [(f64, u16)],
    pub synergies: &'static [(u16, u8, u8)],
    pub unshackle_upgrade: Option<u16>,
    pub fool_name: &'static str,
    pub fool_desc: &'static str,
    pub fool_icon: u16,
}

#[derive(Copy, Clone, Debug)]
pub struct UpgradeDef {
    pub id: u16,
    pub name: &'static str,
    pub base_desc: &'static str,
    pub base_price: f64,
    pub icon: [u16; 2],
    pub pool: Pool,
    pub tier: TierId,
    pub order: f64,
    pub building_tie: Option<u8>,
    pub building_tie1: Option<u8>,
    pub building_tie2: Option<u8>,
    pub parents: &'static [u16],
    pub pos_x: f64,
    pub pos_y: f64,
    pub power: f64,
    pub power_kind: PowerKind,
    pub kitten: bool,
    pub no_perm: bool,
    pub unshackled_tier: Option<u8>,
    pub unshackled_building: Option<u8>,
    pub unlock_req_cookies: f64,
    pub unlock_req_upgrade: Option<u16>,
}

#[derive(Copy, Clone, Debug)]
pub struct AchievDef {
    pub id: u16,
    pub name: &'static str,
    pub base_desc: &'static str,
    pub icon: [u16; 2],
    pub pool: AchievPool,
    pub order: f64,
    pub building_tie: Option<u8>,
    pub tier: TierId,
}

#[derive(Copy, Clone, Debug)]
pub struct UnlockAtDef {
    pub cookies: f64,
    pub upgrade_id: u16,
    pub req_upgrade: Option<u16>,
    pub season: &'static str,
}

#[derive(Copy, Clone, Debug)]
pub struct TierDef {
    pub id: TierId,
    pub name: &'static str,
    pub unlock: i32,
    pub achiev_unlock: i32,
    pub price: f64,
    pub color: &'static str,
    pub special: bool,
}

#[derive(Copy, Clone, Debug)]
pub struct MilkDef {
    pub name: &'static str,
    pub pic: &'static str,
    pub icon: [u16; 2],
    pub rank: u8,
}

#[derive(Copy, Clone, Debug)]
pub struct BgDef {
    pub name: &'static str,
    pub pic: &'static str,
    pub icon: [u16; 2],
    pub order: f64,
}

#[derive(Copy, Clone, Debug)]
pub struct SeasonDef {
    pub key: &'static str,
    pub name: &'static str,
    pub trigger: &'static str,
    pub start_desc: &'static str,
    pub over_desc: &'static str,
}

#[derive(Copy, Clone, Debug)]
pub struct DragonLevelDef {
    pub level: u8,
    pub name: &'static str,
    pub action: &'static str,
    pub pic: u8,
}

#[derive(Copy, Clone, Debug)]
pub struct DragonAuraDef {
    pub id: u8,
    pub name: &'static str,
    pub desc: &'static str,
    pub pic: [u16; 2],
}

#[derive(Copy, Clone, Debug)]
pub struct GardenPlantDef {
    pub id: u8,
    pub key: &'static str,
    pub name: &'static str,
    pub icon: u8,
    pub cost: f64,
    pub cost_m: f64,
    pub age_tick: f64,
    pub age_tick_r: f64,
    pub mature: f64,
    pub mature_base: f64,
    pub children: &'static [&'static str],
    pub effs_str: &'static str,
    pub quote: &'static str,
    pub plantable: bool,
    pub weed: bool,
    pub fungus: bool,
    pub immortal: bool,
    pub no_contam: bool,
    pub details_str: &'static str,
}

#[derive(Copy, Clone, Debug)]
pub struct GardenSoilDef {
    pub id: u8,
    pub key: &'static str,
    pub name: &'static str,
    pub icon: u8,
    pub tick: f64,
    pub eff_mult: f64,
    pub weed_mult: f64,
    pub req: u32,
    pub effs_str: &'static str,
    pub quote: &'static str,
}

#[derive(Copy, Clone, Debug)]
pub struct MarketGoodDef {
    pub id: u8,
    pub name: &'static str,
    pub symbol: &'static str,
    pub company: &'static str,
    pub desc: &'static str,
    pub building_id: u8,
    pub icon: [u16; 2],
}

#[derive(Copy, Clone, Debug)]
pub struct MarketOfficeDef {
    pub level: u8,
    pub name: &'static str,
    pub cost_cursors: u32,
    pub cost_cursor_lvl: u32,
    pub desc: &'static str,
    pub icon: [u16; 2],
}

#[derive(Copy, Clone, Debug)]
pub struct MarketLoanDef {
    pub id: u8,
    pub name: &'static str,
    pub desc: &'static str,
    pub office_req: u8,
    pub up_mult: f64,
    pub down_mult: f64,
    pub duration_min: f64,
    pub interest_min: f64,
    pub upfront_pct: f64,
}

#[derive(Copy, Clone, Debug)]
pub struct PantheonGodDef {
    pub id: u8,
    pub key: &'static str,
    pub name: &'static str,
    pub icon: [u16; 2],
    pub desc1: &'static str,
    pub desc2: &'static str,
    pub desc3: &'static str,
    pub desc_before: &'static str,
    pub desc_after: &'static str,
    pub quote: &'static str,
}

#[derive(Copy, Clone, Debug)]
pub struct GrimoireSpellDef {
    pub id: u8,
    pub key: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub fail_desc: &'static str,
    pub icon: [u16; 2],
    pub cost_min: f64,
    pub cost_percent: f64,
    pub has_fail: bool,
}
