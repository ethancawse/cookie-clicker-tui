//! Complete Cookie Clicker v2.053 runtime state in pure Rust.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::data::{
    AchievPool, Pool, TierId, ACHIEVEMENTS, ACHIEV_COUNT, BUILDINGS, DRAGON_AURAS, MARKET_GOODS,
    PANTHEON_GODS, UPGRADES, UPGRADE_COUNT,
};
use crate::format::{make_seed, random_bakery_name};
use crate::loc::Loc;
use crate::prng::SeedRng;

pub const ENGINE_VERSION: f64 = 2.053;
pub const GAME_FPS: f64 = 30.0;
pub const PRICE_INCREASE: f64 = 1.15;
pub const HC_FACTOR: f64 = 3.0;
pub const SPECIAL_GRANDMA_UNLOCK: u32 = 15;

pub fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

static UPGRADE_BY_NAME: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
static ACHIEV_BY_NAME: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
static BUILDING_BY_NAME: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
static AURA_BY_NAME: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();

pub fn upgrade_id_by_name(name: &str) -> Option<usize> {
    let map = UPGRADE_BY_NAME.get_or_init(|| {
        UPGRADES.iter().enumerate().map(|(i, u)| (u.name, i)).collect()
    });
    map.get(name).copied()
}

pub fn achiev_id_by_name(name: &str) -> Option<usize> {
    let map = ACHIEV_BY_NAME.get_or_init(|| {
        ACHIEVEMENTS.iter().enumerate().map(|(i, a)| (a.name, i)).collect()
    });
    map.get(name).copied()
}

pub fn building_id_by_name(name: &str) -> Option<usize> {
    let map = BUILDING_BY_NAME.get_or_init(|| {
        BUILDINGS.iter().enumerate().map(|(i, b)| (b.name, i)).collect()
    });
    map.get(name).copied()
}

pub fn aura_id_by_name(name: &str) -> Option<usize> {
    let map = AURA_BY_NAME.get_or_init(|| {
        DRAGON_AURAS.iter().enumerate().map(|(i, a)| (a.name, i)).collect()
    });
    map.get(name).copied()
}

pub fn counts_as_upgrade_owned(pool: Pool) -> bool {
    !matches!(pool, Pool::Prestige | Pool::Toggle | Pool::Debug)
}

pub fn counts_as_achiev_owned(pool: AchievPool) -> bool {
    !matches!(pool, AchievPool::Shadow | AchievPool::Dungeon)
}

#[derive(Clone, Debug)]
pub struct Prefs {
    pub particles: bool,
    pub numbers: bool,
    pub autosave: bool,
    pub autoupdate: bool,
    pub milk: bool,
    pub fancy: bool,
    pub warn: bool,
    pub cursors: bool,
    pub focus: bool,
    pub format: bool,
    pub notifs: bool,
    pub wobbly: bool,
    pub monospace: bool,
    pub filters: bool,
    pub cookiesound: bool,
    pub crates: bool,
    pub show_backup_warning: bool,
    pub extra_buttons: bool,
    pub ask_lumps: bool,
    pub custom_grandmas: bool,
    pub timeout: bool,
    pub cloud_save: bool,
    pub bg_music: bool,
    pub not_scary: bool,
    pub fullscreen: bool,
    pub screenreader: bool,
    pub discord_presence: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            particles: true,
            numbers: true,
            autosave: true,
            autoupdate: true,
            milk: true,
            fancy: true,
            warn: false,
            cursors: true,
            focus: false,
            format: false,
            notifs: false,
            wobbly: true,
            monospace: false,
            filters: true,
            cookiesound: true,
            crates: false,
            show_backup_warning: true,
            extra_buttons: true,
            ask_lumps: false,
            custom_grandmas: true,
            timeout: false,
            cloud_save: true,
            bg_music: true,
            not_scary: false,
            fullscreen: false,
            screenreader: false,
            discord_presence: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuildingState {
    pub id: usize,
    pub amount: u32,
    pub bought: u32,
    pub highest: u32,
    pub free: u32,
    pub total_cookies: f64,
    pub level: u32,
    pub stored_cps: f64,
    pub stored_total_cps: f64,
    pub price: f64,
    pub bulk_price: f64,
    pub unlocked: bool,
    pub muted: bool,
    pub on_minigame: bool,
    pub minigame_save: String,
}

impl BuildingState {
    pub fn new(id: usize, base_price: f64) -> Self {
        Self {
            id,
            amount: 0,
            bought: 0,
            highest: 0,
            free: 0,
            total_cookies: 0.0,
            level: 0,
            stored_cps: 0.0,
            stored_total_cps: 0.0,
            price: base_price,
            bulk_price: base_price,
            unlocked: false,
            muted: false,
            on_minigame: false,
            minigame_save: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UpgradeState {
    pub unlocked: bool,
    pub bought: bool,
    pub can_be_purchased: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AchievState {
    pub won: bool,
}

#[derive(Clone, Debug)]
pub struct Buff {
    pub id: u32,
    pub type_id: u8,
    pub type_name: String,
    pub name: String,
    pub dname: String,
    pub desc: String,
    pub icon: [u16; 2],
    pub time: f64,
    pub max_time: f64,
    pub mult_cps: Option<f64>,
    pub mult_click: Option<f64>,
    pub power: Option<f64>,
    pub arg1: f64,
    pub arg2: f64,
    pub arg3: f64,
    pub aura: u8,
    pub add: bool,
    pub max: bool,
    pub visible: bool,
}

#[derive(Clone, Debug)]
pub struct Shimmer {
    pub id: u32,
    pub kind: String, // "golden" | "reindeer"
    pub x: f64,
    pub y: f64,
    pub life: f64,
    pub dur: f64,
    pub size_mult: f64,
    pub wrath: bool,
    pub force: String,
    pub force_obj_no_count: bool,
    pub spawn_lead: bool,
    pub chain: u32,
    pub no_count: bool,
    pub opacity: f64,
}

#[derive(Clone, Debug)]
pub struct Wrinkler {
    pub id: usize,
    pub phase: u8, // 0=none, 1=approaching, 2=sucking
    pub close: f64,
    pub sucked: f64,
    pub hp: f64,
    pub kind: u8, // 0=normal, 1=shiny
    pub hurt: f64,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub clicks: u32,
    pub selected: bool,
}

impl Wrinkler {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            phase: 0,
            close: 0.0,
            sucked: 0.0,
            hp: 3.0,
            kind: 0,
            hurt: 0.0,
            x: 0.0,
            y: 0.0,
            r: 0.0,
            clicks: 0,
            selected: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Note {
    pub id: u32,
    pub title: String,
    pub desc: String,
    pub pic: [u16; 2],
    pub quick: f64,
    pub life: f64,
    pub tooltip: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PopupEvent {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub created_at: f64,
}

#[derive(Clone, Debug)]
pub struct SoundEvent {
    pub url: String,
    pub vol: f64,
}

#[derive(Clone, Debug)]
pub struct PromptOption {
    pub label: String,
    pub action: String,
}

#[derive(Clone, Debug)]
pub struct PromptState {
    pub id: String,
    pub raw_content: String,
    pub options: Vec<PromptOption>,
    pub no_close: bool,
    pub serial: u32,
    pub opened_at: f64,
}

#[derive(Clone, Debug)]
pub struct YouCustomizerState {
    /// Genes: [hair, hairCol, skinCol, head, face, acc1, acc2]
    pub genes: [i32; 7],
}

impl Default for YouCustomizerState {
    fn default() -> Self {
        Self {
            genes: [0, 0, 0, 0, 0, 0, 0],
        }
    }
}

impl YouCustomizerState {
    pub fn save(&self) -> String {
        self.genes
            .iter()
            .map(|g| g.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn load(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        for (i, part) in s.split(',').take(7).enumerate() {
            if let Ok(v) = part.trim().parse::<i32>() {
                self.genes[i] = v;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct JukeboxState {
    pub on_sound: usize,
    pub on_track: usize,
    pub track_looped: bool,
    pub track_auto: bool,
    pub track_shuffle: bool,
}

impl Default for JukeboxState {
    fn default() -> Self {
        Self {
            on_sound: 0,
            on_track: 0,
            track_looped: true,
            track_auto: true,
            track_shuffle: false,
        }
    }
}

/* ============================================================================
   Minigame Runtime State Structs
   ============================================================================ */

#[derive(Clone, Debug)]
pub struct GardenEffs {
    pub cps: f64,
    pub click: f64,
    pub cursor_cps: f64,
    pub grandma_cps: f64,
    pub golden_cookie_gain: f64,
    pub golden_cookie_freq: f64,
    pub golden_cookie_dur: f64,
    pub golden_cookie_eff_dur: f64,
    pub wrath_cookie_gain: f64,
    pub wrath_cookie_freq: f64,
    pub wrath_cookie_dur: f64,
    pub wrath_cookie_eff_dur: f64,
    pub reindeer_gain: f64,
    pub reindeer_freq: f64,
    pub reindeer_dur: f64,
    pub item_drops: f64,
    pub milk: f64,
    pub wrinkler_spawn: f64,
    pub wrinkler_eat: f64,
    pub upgrade_cost: f64,
    pub building_cost: f64,
}

impl Default for GardenEffs {
    fn default() -> Self {
        Self {
            cps: 1.0,
            click: 1.0,
            cursor_cps: 1.0,
            grandma_cps: 1.0,
            golden_cookie_gain: 1.0,
            golden_cookie_freq: 1.0,
            golden_cookie_dur: 1.0,
            golden_cookie_eff_dur: 1.0,
            wrath_cookie_gain: 1.0,
            wrath_cookie_freq: 1.0,
            wrath_cookie_dur: 1.0,
            wrath_cookie_eff_dur: 1.0,
            reindeer_gain: 1.0,
            reindeer_freq: 1.0,
            reindeer_dur: 1.0,
            item_drops: 1.0,
            milk: 1.0,
            wrinkler_spawn: 1.0,
            wrinkler_eat: 1.0,
            upgrade_cost: 1.0,
            building_cost: 1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GardenState {
    pub plot: [[[i32; 2]; 6]; 6],         // [plant_id+1, age]
    pub plot_boost: [[[f64; 3]; 6]; 6],   // [age_mult, power_mult, weed_mult]
    pub unlocked_seeds: [bool; 34],
    pub plants_unlocked_n: u32,
    pub soil: usize,
    pub next_soil: f64,
    pub step_t: f64,
    pub next_step: f64,
    pub freeze: bool,
    pub next_freeze: f64,
    pub harvests: u32,
    pub harvests_total: u32,
    pub convert_times: u32,
    pub seed_selected: i32,
    pub loops_mult: u32,
    pub effs: GardenEffs,
    pub to_compute: bool,
    pub to_rebuild: bool,
}

impl Default for GardenState {
    fn default() -> Self {
        let mut unlocked_seeds = [false; 34];
        unlocked_seeds[0] = true; // Baker's wheat always unlocked
        Self {
            plot: [[[0; 2]; 6]; 6],
            plot_boost: [[[1.0; 3]; 6]; 6],
            unlocked_seeds,
            plants_unlocked_n: 1,
            soil: 0,
            next_soil: 0.0,
            step_t: 300.0,
            next_step: now_ms() + 300_000.0,
            freeze: false,
            next_freeze: 0.0,
            harvests: 0,
            harvests_total: 0,
            convert_times: 0,
            seed_selected: -1,
            loops_mult: 1,
            effs: GardenEffs::default(),
            to_compute: true,
            to_rebuild: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MarketGoodState {
    pub id: usize,
    pub val: f64,
    pub prev: f64,
    pub d: f64,
    pub mode: u8,
    pub dur: i32,
    pub stock: u32,
    pub hidden: bool,
    pub active: bool,
    pub last: u8, // 0=none, 1=bought, 2=sold
    pub vals: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct MarketState {
    pub office_level: usize,
    pub brokers: u32,
    pub graph_lines: u8,
    pub graph_cols: u8,
    pub profit: f64,
    pub tick_t: f64,
    pub ticks: u32,
    pub seconds_per_tick: f64,
    pub goods: Vec<MarketGoodState>,
}

impl Default for MarketState {
    fn default() -> Self {
        let goods = MARKET_GOODS
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let base = 10.0 + i as f64 * 10.0;
                MarketGoodState {
                    id: i,
                    val: base,
                    prev: 0.0,
                    d: 0.0,
                    mode: 0,
                    dur: 10,
                    stock: 0,
                    hidden: false,
                    active: false,
                    last: 0,
                    vals: vec![base, base],
                }
            })
            .collect();
        Self {
            office_level: 0,
            brokers: 0,
            graph_lines: 1,
            graph_cols: 0,
            profit: 0.0,
            tick_t: 0.0,
            ticks: 0,
            seconds_per_tick: 60.0,
            goods,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PantheonState {
    pub slot: [i32; 3], // Diamond, Ruby, Jade -> god_id or -1
    pub god_slot: [i32; 11],
    pub swaps: u32,
    pub swap_t: f64,
    pub last_swap_t: f64,
}

impl Default for PantheonState {
    fn default() -> Self {
        Self {
            slot: [-1, -1, -1],
            god_slot: [-1; 11],
            swaps: 3,
            swap_t: now_ms(),
            last_swap_t: 0.0,
        }
    }
}

impl PantheonState {
    pub fn has_god(&self, key: &str, temple_ready: bool, born_again: bool) -> u8 {
        if !temple_ready || born_again {
            return 0;
        }
        if let Some(g) = PANTHEON_GODS.iter().find(|g| g.key == key) {
            let s = self.god_slot[g.id as usize];
            if s >= 0 {
                return (s + 1) as u8;
            }
        }
        0
    }
}

#[derive(Clone, Debug)]
pub struct PendingGamblerSpell {
    pub spell_id: usize,
    pub ticks_remaining: u8,
    pub half_cost: f64,
    pub refund: f64,
}

#[derive(Clone, Debug)]
pub struct GrimoireState {
    pub magic: f64,
    pub magic_m: f64,
    pub magic_ps: f64,
    pub spells_cast: u32,
    pub spells_cast_total: u32,
    pub pending_gambler_spells: VecDeque<PendingGamblerSpell>,
}

impl Default for GrimoireState {
    fn default() -> Self {
        Self {
            magic: 0.0,
            magic_m: 15.0,
            magic_ps: 0.002,
            spells_cast: 0,
            spells_cast_total: 0,
            pending_gambler_spells: VecDeque::new(),
        }
    }
}

/* ============================================================================
   Main GameState (1:1 Cookie Clicker v2.053)
   ============================================================================ */

#[derive(Clone, Debug)]
pub struct GameState {
    pub version: f64,
    pub fps: f64,
    pub t: u64,
    pub time: f64,
    pub now_override: Option<f64>,
    pub forced_lucky_roll: Option<f64>,
    pub start_date: f64,
    pub full_date: f64,
    pub last_date: f64,
    pub last_activity: f64,
    pub bakery_name: String,
    pub seed: String,
    pub you_customizer: YouCustomizerState,
    pub prefs: Prefs,
    pub loc: Loc,
    pub rng: SeedRng,

    // Core counters & currencies
    pub cookies: f64,
    pub cookies_earned: f64,
    pub cookies_reset: f64,
    pub cookie_clicks: u64,
    pub handmade_cookies: f64,
    pub golden_clicks: u64,
    pub golden_clicks_local: u64,
    pub missed_golden_clicks: u64,
    pub cookies_ps: f64,
    pub cookies_ps_raw: f64,
    pub cookies_ps_raw_highest: f64,
    pub unbuffed_cps: f64,
    pub building_cps: f64,
    pub global_cps_mult: f64,
    pub computed_mouse_cps: f64,
    pub cps_sucked: f64,
    pub kitten_mult: f64,
    pub egg_mult: f64,

    // Prestige & Ascension
    pub prestige: f64,
    pub gained_prestige: f64,
    pub heavenly_chips: f64,
    pub heavenly_chips_spent: f64,
    pub heavenly_cookies: f64,
    pub heavenly_power: f64,
    pub resets: u32,
    pub ascension_mode: u8,
    pub next_ascension_mode: u8,
    pub permanent_upgrades: [i32; 5],
    pub selecting_permanent_upgrade: i32,
    pub on_ascend: bool,
    pub ascend_timer: u32,
    pub ascend_duration: u32,
    pub reincarnate_timer: u32,
    pub reincarnate_duration: u32,
    pub ascend_meter_percent: f64,
    pub ascend_meter_percent_t: f64,
    pub ascend_meter_level: f64,

    // Visuals & Audio
    pub bg_type: usize,
    pub milk_type: usize,
    pub milk_progress: f64,
    pub milk_h: f64,
    pub milk_hd: f64,
    pub cookies_d: f64,
    pub big_cookie_size: f64,
    pub big_cookie_size_d: f64,
    pub big_cookie_state: u8,
    pub chime_type: usize,
    pub volume: f64,
    pub volume_music: f64,
    pub jukebox: JukeboxState,

    // Grandmapocalypse & Wrinklers
    pub elder_wrath: u8,
    pub elder_wrath_old: u8,
    pub elder_wrath_d: f64,
    pub pledges: u32,
    pub pledge_t: f64,
    pub next_research: i32,
    pub research_t: f64,
    pub cookies_sucked: f64,
    pub wrinklers_popped: u64,
    pub wrinkler_hp: f64,
    pub wrinkler_squish_sound: u8,
    pub wrinklers: Vec<Wrinkler>,

    // Seasons, Santa, Dragon, Heralds, Fortunes, Gifts
    pub season: String,
    pub base_season: String,
    pub season_t: f64,
    pub season_uses: u32,
    pub santa_level: usize,
    pub reindeer_clicked: u64,
    pub dragon_level: usize,
    pub dragon_aura: usize,
    pub dragon_aura2: usize,
    pub selecting_dragon_aura: usize,
    pub special_tab: String,
    pub special_tabs: Vec<String>,
    pub heralds: f64,
    pub fortune_gc: bool,
    pub fortune_cps: bool,
    pub cookies_sent: u64,
    pub cookies_received: u64,

    // Sugar Lumps
    pub lumps: f64,
    pub lumps_total: f64,
    pub lump_t: f64,
    pub lump_refill: f64,
    pub lump_current_type: u8,
    pub lump_mature_age: f64,
    pub lump_ripe_age: f64,
    pub lump_overripe_age: f64,

    // Store & Collections
    pub buildings: Vec<BuildingState>,
    pub buildings_owned: u32,
    pub upgrades: Vec<UpgradeState>,
    pub upgrades_owned: u32,
    pub upgrades_in_store: Vec<usize>,
    pub vault: Vec<u16>,
    pub achievements: Vec<AchievState>,
    pub achievements_owned: u32,
    pub buy_mode: i8,   // 1=Buy, -1=Sell
    pub buy_bulk: i32,  // 1, 10, 100, -1(All)

    // Shimmers & Buffs
    pub buffs: BTreeMap<String, Buff>,
    pub next_buff_id: u32,
    pub shimmers: Vec<Shimmer>,
    pub next_shimmer_id: u32,
    pub golden_time: f64,
    pub golden_min_time: f64,
    pub golden_max_time: f64,
    pub golden_spawned: bool,
    pub golden_chain: u32,
    pub golden_total_from_chain: f64,
    pub golden_last: String,
    pub reindeer_time: f64,
    pub reindeer_min_time: f64,
    pub reindeer_max_time: f64,
    pub reindeer_spawned: bool,

    // News Ticker
    pub ticker: String,
    pub ticker_n: u64,
    pub ticker_age: f64,
    pub ticker_clicks: u64,
    pub ticker_effect: Option<(String, String)>, // (type, sub)

    // UI / Prompts / Notifications / Events
    pub on_menu: String,
    pub choice_selector_on: i32,
    pub choice_selector_selected: i32,
    pub prompt_on: bool,
    pub prompt_option_focus: usize,
    pub prompt_serial: u32,
    pub active_prompt: Option<PromptState>,
    pub notes: Vec<Note>,
    pub next_note_id: u32,
    pub popups: Vec<PopupEvent>,
    pub sounds: Vec<SoundEvent>,
    pub timedout: bool,
    pub sesame: bool,
    pub popups_enabled: bool,
    pub recalculate_gains: bool,
    pub upgrades_to_rebuild: bool,
    pub store_to_refresh: bool,
    pub to_save: bool,
    pub last_click: f64,
    pub clicks_this_session: u64,
    pub last_clicked_special_pic: f64,
    pub autoclicker_detected: f64,
    pub cookie_click_sound: u8,
    pub window_w: f64,
    pub window_h: f64,
    pub mouse_x: f64,
    pub mouse_y: f64,

    // Minigames
    pub garden: GardenState,
    pub market: MarketState,
    pub pantheon: PantheonState,
    pub grimoire: GrimoireState,

    // Mod Save Data (preserved losslessly in section 9 of save!)
    pub mod_save_data: BTreeMap<String, String>,
}

impl GameState {
    pub fn new() -> Self {
        let now = now_ms();
        let mut rng = SeedRng::from_entropy();
        let seed = make_seed(&mut rng);
        let bakery_name = random_bakery_name(&mut rng);

        let buildings: Vec<BuildingState> = BUILDINGS
            .iter()
            .map(|b| BuildingState::new(b.id, b.base_price))
            .collect();
        let wrinklers = (0..14).map(Wrinkler::new).collect();

        let mut g = Self {
            version: ENGINE_VERSION,
            fps: GAME_FPS,
            t: 0,
            time: now,
            now_override: None,
            forced_lucky_roll: None,
            start_date: now,
            full_date: now,
            last_date: now,
            last_activity: now,
            bakery_name,
            seed,
            you_customizer: YouCustomizerState::default(),
            prefs: Prefs::default(),
            loc: Loc::default(),
            rng,

            cookies: 0.0,
            cookies_earned: 0.0,
            cookies_reset: 0.0,
            cookie_clicks: 0,
            handmade_cookies: 0.0,
            golden_clicks: 0,
            golden_clicks_local: 0,
            missed_golden_clicks: 0,
            cookies_ps: 0.0,
            cookies_ps_raw: 0.0,
            cookies_ps_raw_highest: 0.0,
            unbuffed_cps: 0.0,
            building_cps: 0.0,
            global_cps_mult: 1.0,
            computed_mouse_cps: 1.0,
            cps_sucked: 0.0,
            kitten_mult: 1.0,
            egg_mult: 1.0,

            prestige: 0.0,
            gained_prestige: 0.0,
            heavenly_chips: 0.0,
            heavenly_chips_spent: 0.0,
            heavenly_cookies: 0.0,
            heavenly_power: 1.0,
            resets: 0,
            ascension_mode: 0,
            next_ascension_mode: 0,
            permanent_upgrades: [-1; 5],
            selecting_permanent_upgrade: -1,
            on_ascend: false,
            ascend_timer: 0,
            ascend_duration: (GAME_FPS * 5.0) as u32,
            reincarnate_timer: 0,
            reincarnate_duration: (GAME_FPS * 1.0) as u32,
            ascend_meter_percent: 0.0,
            ascend_meter_percent_t: 0.0,
            ascend_meter_level: 1e29,

            bg_type: 0,
            milk_type: 0,
            milk_progress: 0.0,
            milk_h: 0.0,
            milk_hd: 0.0,
            cookies_d: 0.0,
            big_cookie_size: 1.0,
            big_cookie_size_d: 0.0,
            big_cookie_state: 0,
            chime_type: 0,
            volume: 75.0,
            volume_music: 50.0,
            jukebox: JukeboxState::default(),

            elder_wrath: 0,
            elder_wrath_old: 0,
            elder_wrath_d: 0.0,
            pledges: 0,
            pledge_t: 0.0,
            next_research: 0,
            research_t: 0.0,
            cookies_sucked: 0.0,
            wrinklers_popped: 0,
            wrinkler_hp: 2.1,
            wrinkler_squish_sound: 1,
            wrinklers,

            season: String::new(),
            base_season: detect_base_season(),
            season_t: 0.0,
            season_uses: 0,
            santa_level: 0,
            reindeer_clicked: 0,
            dragon_level: 0,
            dragon_aura: 0,
            dragon_aura2: 0,
            selecting_dragon_aura: 0,
            special_tab: String::new(),
            special_tabs: Vec::new(),
            heralds: 0.0,
            fortune_gc: false,
            fortune_cps: false,
            cookies_sent: 0,
            cookies_received: 0,

            lumps: -1.0,
            lumps_total: -1.0,
            lump_t: now,
            lump_refill: 0.0,
            lump_current_type: 0,
            lump_mature_age: 20.0 * 3_600_000.0,
            lump_ripe_age: 23.0 * 3_600_000.0,
            lump_overripe_age: 24.0 * 3_600_000.0,

            buildings,
            buildings_owned: 0,
            upgrades: vec![UpgradeState::default(); UPGRADE_COUNT],
            upgrades_owned: 0,
            upgrades_in_store: Vec::new(),
            vault: Vec::new(),
            achievements: vec![AchievState::default(); ACHIEV_COUNT],
            achievements_owned: 0,
            buy_mode: 1,
            buy_bulk: 1,

            buffs: BTreeMap::new(),
            next_buff_id: 0,
            shimmers: Vec::new(),
            next_shimmer_id: 0,
            golden_time: 0.0,
            golden_min_time: GAME_FPS * 60.0 * 5.0,
            golden_max_time: GAME_FPS * 60.0 * 15.0,
            golden_spawned: false,
            golden_chain: 0,
            golden_total_from_chain: 0.0,
            golden_last: String::new(),
            reindeer_time: 0.0,
            reindeer_min_time: GAME_FPS * 60.0 * 3.0,
            reindeer_max_time: GAME_FPS * 60.0 * 6.0,
            reindeer_spawned: false,

            ticker: "You feel like making cookies. But nobody wants to eat your cookies.".to_string(),
            ticker_n: 0,
            ticker_age: GAME_FPS * 10.0,
            ticker_clicks: 0,
            ticker_effect: None,

            on_menu: String::new(),
            choice_selector_on: -1,
            choice_selector_selected: 0,
            prompt_on: false,
            prompt_option_focus: 0,
            prompt_serial: 0,
            active_prompt: None,
            notes: Vec::new(),
            next_note_id: 1,
            popups: Vec::new(),
            sounds: Vec::new(),
            timedout: false,
            sesame: false,
            popups_enabled: true,
            recalculate_gains: true,
            upgrades_to_rebuild: true,
            store_to_refresh: true,
            to_save: false,
            last_click: 0.0,
            clicks_this_session: 0,
            last_clicked_special_pic: 0.0,
            autoclicker_detected: 0.0,
            cookie_click_sound: 1,
            window_w: 1200.0,
            window_h: 720.0,
            mouse_x: 0.0,
            mouse_y: 0.0,

            garden: GardenState::default(),
            market: MarketState::default(),
            pantheon: PantheonState::default(),
            grimoire: GrimoireState::default(),

            mod_save_data: BTreeMap::new(),
        };

        g.season = g.base_season.clone();
        g.compute_lump_times();
        g.calculate_gains();
        g.rebuild_upgrades();
        g
    }

    pub fn current_time_ms(&self) -> f64 {
        self.now_override.unwrap_or_else(now_ms)
    }

    pub fn has(&self, name: &str) -> bool {
        if let Some(id) = upgrade_id_by_name(name) {
            self.has_id(id)
        } else {
            false
        }
    }

    #[inline]
    pub fn has_id(&self, id: usize) -> bool {
        if id >= self.upgrades.len() {
            return false;
        }
        let u = &UPGRADES[id];
        if self.ascension_mode == 1 && (u.pool == Pool::Prestige || u.tier == TierId::Fortune) {
            return false;
        }
        self.upgrades[id].bought
    }

    pub fn has_unlocked(&self, name: &str) -> bool {
        upgrade_id_by_name(name)
            .map(|id| self.upgrades[id].unlocked)
            .unwrap_or(false)
    }

    pub fn has_achiev(&self, name: &str) -> bool {
        achiev_id_by_name(name)
            .map(|id| self.achievements[id].won)
            .unwrap_or(false)
    }

    pub fn unlock(&mut self, name: &str) {
        if let Some(id) = upgrade_id_by_name(name) {
            self.unlock_id(id);
        }
    }

    pub fn unlock_id(&mut self, id: usize) {
        if id < self.upgrades.len() && !self.upgrades[id].unlocked {
            self.upgrades[id].unlocked = true;
            self.upgrades_to_rebuild = true;
        }
    }

    pub fn lock(&mut self, name: &str) {
        if let Some(id) = upgrade_id_by_name(name) {
            self.lock_id(id);
        }
    }

    pub fn lock_id(&mut self, id: usize) {
        if id < self.upgrades.len() {
            if self.upgrades[id].bought && counts_as_upgrade_owned(UPGRADES[id].pool) {
                self.upgrades_owned = self.upgrades_owned.saturating_sub(1);
            }
            self.upgrades[id].unlocked = false;
            self.upgrades[id].bought = false;
            self.upgrades_to_rebuild = true;
            self.recalculate_gains = true;
        }
    }

    pub fn win(&mut self, name: &str) -> bool {
        if let Some(id) = achiev_id_by_name(name) {
            self.win_id(id)
        } else {
            false
        }
    }

    pub fn win_id(&mut self, id: usize) -> bool {
        if id >= self.achievements.len() || self.achievements[id].won {
            return false;
        }
        self.achievements[id].won = true;
        let def = &ACHIEVEMENTS[id];
        if counts_as_achiev_owned(def.pool) {
            self.achievements_owned += 1;
        }
        self.recalculate_gains = true;
        let title = self.loc.t("Achievement unlocked");
        let desc = def.name.to_string();
        let tip = Some(format!("achiev:{id}"));
        self.notify_with_tooltip(&title, &desc, def.icon, 0.0, tip);
        true
    }

    pub fn earn(&mut self, amount: f64) {
        if amount.is_nan() || amount <= 0.0 {
            return;
        }
        self.cookies += amount;
        self.cookies_earned += amount;
    }

    pub fn spend(&mut self, amount: f64) {
        self.cookies -= amount;
    }

    pub fn is_minigame_ready(&self, building_id: usize) -> bool {
        matches!(building_id, 2 | 5 | 6 | 7)
            && self.buildings[building_id].level > 0
            && self.ascension_mode != 1
    }

    pub fn has_god(&self, key: &str) -> u8 {
        if !self.is_minigame_ready(6) || self.ascension_mode == 1 {
            return 0;
        }
        let Some(g) = PANTHEON_GODS.iter().find(|g| g.key == key) else {
            return 0;
        };
        let slot = self.pantheon.god_slot[g.id as usize];
        if slot < 0 {
            return 0;
        }
        if self.has_aura("Supreme Intellect") {
            slot.max(1) as u8
        } else {
            (slot + 1) as u8
        }
    }

    pub fn play_sound(&mut self, url: &str, vol: f64) {
        if self.sounds.len() >= 32 {
            self.sounds.remove(0);
        }
        self.sounds.push(SoundEvent {
            url: url.to_string(),
            vol,
        });
    }

    pub fn popup(&mut self, text: &str, x: f64, y: f64) {
        if self.popups.len() >= 16 {
            self.popups.remove(0);
        }
        self.popups.push(PopupEvent {
            text: text.to_string(),
            x,
            y,
            created_at: now_ms(),
        });
    }

    pub fn notify(&mut self, title: &str, desc: &str, pic: [u16; 2], quick: f64) {
        self.notify_with_tooltip(title, desc, pic, quick, None);
    }

    pub fn notify_with_tooltip(
        &mut self,
        title: &str,
        desc: &str,
        pic: [u16; 2],
        quick: f64,
        tooltip: Option<String>,
    ) {
        let id = self.next_note_id;
        self.next_note_id += 1;
        let life = if quick > 0.0 {
            quick * self.fps
        } else {
            6.0 * self.fps
        };
        // Game.Notes uses unshift(), so index 0 is newest!
        self.notes.insert(
            0,
            Note {
                id,
                title: title.to_string(),
                desc: desc.to_string(),
                pic,
                quick,
                life,
                tooltip,
            },
        );
        if self.notes.len() > 25 {
            self.notes.truncate(25);
        }
    }

    pub fn close_note(&mut self, id: u32) {
        self.notes.retain(|n| n.id != id);
    }

    pub fn close_notes(&mut self) {
        self.notes.clear();
    }

    pub fn open_prompt(
        &mut self,
        id: &str,
        content: String,
        options: Vec<PromptOption>,
        no_close: bool,
    ) {
        self.prompt_serial += 1;
        self.prompt_on = true;
        self.prompt_option_focus = 0;
        self.active_prompt = Some(PromptState {
            id: id.to_string(),
            raw_content: content,
            options,
            no_close,
            serial: self.prompt_serial,
            opened_at: now_ms(),
        });
    }

    pub fn close_prompt(&mut self) {
        self.prompt_on = false;
        self.active_prompt = None;
    }

    pub fn update_special_tabs(&mut self) {
        let tabs: &[&str] = match (self.has("A festive hat"), self.has("A crumbly egg")) {
            (true, true) => &["santa", "dragon"],
            (true, false) => &["santa"],
            (false, true) => &["dragon"],
            (false, false) => &[],
        };
        if self.special_tabs.as_slice() != tabs {
            self.special_tabs.clear();
            self.special_tabs.extend(tabs.iter().map(|&tab| tab.to_owned()));
        }
        if !self.special_tab.is_empty() && !self.special_tabs.contains(&self.special_tab) {
            self.special_tab.clear();
        }
    }

    pub fn rebuild_upgrades(&mut self) {
        self.upgrades_to_rebuild = false;
        let mut list: Vec<usize> = Vec::new();
        for (id, st) in self.upgrades.iter().enumerate() {
            let u = &UPGRADES[id];
            let display_when_owned = matches!(id, 74 | 182 | 183 | 184 | 185 | 209);
            let lasting = matches!(id, 470..=476);
            if !st.bought
                && u.pool != Pool::Debug
                && u.pool != Pool::Prestige
                && (self.ascension_mode != 1 || (!lasting && u.tier != TierId::Fortune))
            {
                if st.unlocked {
                    list.push(id);
                }
            } else if display_when_owned && st.bought {
                list.push(id);
            }
        }
        list.sort_by(|&a, &b| {
            let ua = &UPGRADES[a];
            let ub = &UPGRADES[b];
            let pa = if ua.pool == Pool::Toggle {
                ua.order
            } else {
                self.upgrade_price(a)
            };
            let pb = if ub.pool == Pool::Toggle {
                ub.order
            } else {
                self.upgrade_price(b)
            };
            pa.partial_cmp(&pb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(&b))
        });
        self.upgrades_in_store = list;
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

/// Detect calendar base season identically to `main.js:1296-1309` (including Gregorian Easter).
pub fn detect_base_season() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    let (year, month, day) = civil_from_days(days);
    let leap = i64::from((year % 4 == 0 && year % 100 != 0) || year % 400 == 0);
    let doy = day_of_year(year, month, day);
    if (41..=46).contains(&doy) {
        "valentines".to_string()
    } else if doy + leap >= 90 && doy <= 92 + leap {
        "fools".to_string()
    } else if doy >= 304 - 7 + leap && doy <= 304 + leap {
        "halloween".to_string()
    } else if doy >= 349 + leap && doy <= 365 + leap {
        "christmas".to_string()
    } else {
        // Exact Easter Sunday formula from `main.js:1306-1308`
        let c = year / 100;
        let n = year - 19 * (year / 19);
        let k = (c - 17) / 25;
        let mut i = c - c / 4 - (c - k) / 3 + 19 * n + 15;
        i -= 30 * (i / 30);
        i -= (i / 28) * (1 - (i / 28) * (29 / (i + 1)) * ((21 - n) / 11));
        let mut j = year + year / 4 + i + 2 - c + c / 4;
        j -= 7 * (j / 7);
        let l = i - j;
        let em = (3 + (l + 40) / 44) as u32;
        let ed = (l + 28 - 31 * (em as i64 / 4)) as u32;
        let easter_doy = day_of_year(year, em, ed);
        if doy >= easter_doy - 7 && doy <= easter_doy {
            "easter".to_string()
        } else {
            String::new()
        }
    }
}

fn day_of_year(year: i64, month: u32, day: u32) -> i64 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    const PREFIX: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let idx = (month.saturating_sub(1) as usize).min(11);
    PREFIX[idx] + i64::from(leap && month > 2) + day as i64
}

/// Howard Hinnant's civil date from Unix day count.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}
