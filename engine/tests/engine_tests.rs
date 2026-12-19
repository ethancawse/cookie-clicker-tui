use cookie_engine::{
    data::{minigames::GARDEN_PLANTS, upgrades::UPGRADES},
    gains::how_much_prestige,
    GameState,
};

fn upgrade_id_by_name(name: &str) -> Option<usize> {
    UPGRADES.iter().position(|u| u.name == name)
}

#[test]
fn shimmers_spawn_pop_and_buffs_work() {
    let mut g = GameState::new();
    g.now_override = Some(1_700_000_000_000.0);
    g.earn(1e9);
    g.buy_building(0, Some(20));
    g.buy_building(1, Some(10));
    g.calculate_gains();

    // Force Frenzy (spawn_lead = true -> counts as real golden click)
    let id = g.spawn_shimmer("golden", "frenzy", Some(false), false, true);
    assert_eq!(g.shimmers.len(), 1);
    assert!(g.pop_shimmer(id));
    assert!(g.shimmers.is_empty());
    assert!(g.has_buff("Frenzy").is_some());
    assert_eq!(g.golden_clicks, 1);
    g.calculate_gains();
    let cps_frenzy = g.cookies_ps;
    assert!((cps_frenzy - g.cookies_ps_raw * 7.0).abs() / cps_frenzy < 1e-9);

    // Force Click Frenzy
    let id2 = g.spawn_shimmer("golden", "click frenzy", Some(false), false, true);
    assert!(g.pop_shimmer(id2));
    assert!(g.has_buff("Click frenzy").is_some());
    assert_eq!(g.golden_clicks, 2);

    // Force Reindeer
    let before = g.cookies;
    let rid = g.spawn_shimmer("reindeer", "", None, false, true);
    assert!(g.pop_shimmer(rid));
    assert!(g.cookies > before);
    assert_eq!(g.reindeer_clicked, 1);
}

#[test]
fn wrinklers_spawn_suck_and_pop_with_bonus() {
    let mut g = GameState::new();
    g.now_override = Some(1_700_000_000_000.0);
    g.earn(1e12);
    g.buy_building(1, Some(50));
    g.elder_wrath = 3;
    g.calculate_gains();

    let slot = g.spawn_wrinkler(Some(0)).expect("wrinkler should spawn");
    assert_eq!(slot, 0);
    assert_eq!(g.wrinklers[0].phase, 1);

    // Advance phase to sucking (phase 2) and tick a few seconds
    g.wrinklers[0].phase = 2;
    g.wrinklers[0].close = 1.0;
    for _ in 0..60 {
        g.logic();
    }
    assert!(g.wrinklers[0].sucked > 0.0);
    let sucked = g.wrinklers[0].sucked;
    let before = g.cookies;

    // Popping takes 3 clicks by default
    g.click_wrinkler(0);
    g.click_wrinkler(0);
    let popped = g.click_wrinkler(0);
    assert!(popped);
    assert_eq!(g.wrinklers[0].phase, 0);
    assert!(g.cookies >= before + sucked * 1.09);
    assert_eq!(g.wrinklers_popped, 1);
}

#[test]
fn idle_ticks_follow_milk_thresholds_and_replaced_special_tabs() {
    let mut g = GameState::new();
    let hat = upgrade_id_by_name("A festive hat").unwrap();
    let egg = upgrade_id_by_name("A crumbly egg").unwrap();
    g.upgrades[egg].bought = true;
    g.achievements_owned = 12;
    g.logic();
    assert!(!g.has_unlocked("Kitten helpers"));
    assert_eq!(g.special_tabs, ["dragon"]);
    g.special_tab = "dragon".into();
    g.upgrades[hat].bought = true;
    g.achievements_owned = 13;
    g.logic();
    assert!(g.has_unlocked("Kitten helpers") && !g.has_unlocked("Kitten workers"));
    assert_eq!(g.special_tabs, ["santa", "dragon"]);
    assert_eq!(g.special_tab, "dragon");
    g.upgrades[egg].bought = false;
    g.achievements_owned = 350;
    g.logic();
    assert!(g.has_unlocked("Kitten strategists"));
    assert_eq!(g.special_tabs, ["santa"]);
    assert!(g.special_tab.is_empty());
}

#[test]
fn specials_santa_dragon_gifts_and_sesame() {
    let mut g = GameState::new();
    g.now_override = Some(1_700_000_000_000.0);
    g.earn(1e18);

    // Bakery name & Open Sesame
    g.bakery_name_set("Test saysopensesame");
    assert!(g.sesame);

    // Santa upgrade chain
    g.earn_upgrade(upgrade_id_by_name("A festive hat").unwrap());
    assert!(g.upgrade_santa());
    assert_eq!(g.santa_level, 1);

    // Dragon upgrade chain + aura setting
    g.earn_upgrade(upgrade_id_by_name("A crumbly egg").unwrap());
    g.buy_building(0, Some(100));
    assert!(g.upgrade_dragon()); // 0 -> 1 (1e6 cookies)
    assert_eq!(g.dragon_level, 1);
    g.dragon_level = 5;
    assert!(g.set_dragon_aura(1, 0)); // Breath of Milk in slot 0
    assert_eq!(g.dragon_aura, 1);

    // Gift wrap + decode + redeem round-trip
    g.earn_upgrade(upgrade_id_by_name("Wrapping paper").unwrap());
    let code = g.wrap_gift(1000, "Hello Cookie!", 0).expect("wrap gift");
    let decoded = g.decode_gift_code(&code).expect("decode gift");
    assert_eq!(decoded.cookies, 1000);
    assert_eq!(decoded.message, "Hello Cookie!");
    assert!(g.has_buff("Gifted out").is_some());
    // Clear hourly cooldown before redeeming in test
    g.kill_buff("Gifted out");
    g.update_buffs();
    let before = g.cookies;
    let redeemed = g.redeem_gift(&code).expect("redeem gift");
    assert_eq!(redeemed.cookies, 1000);
    assert!((g.cookies - (before + 1000.0)).abs() < 1e-6);
}

#[test]
fn ascend_reincarnate_and_born_again() {
    let mut g = GameState::new();
    g.now_override = Some(1_700_000_000_000.0);
    // Earn 1.01e15 cookies -> floor(cbrt(1.01e15 / 1e12)) = 10
    g.earn(1.01e15);
    let expected_prestige = how_much_prestige(1.01e15).floor();
    assert!((expected_prestige - 10.0).abs() < 1e-9);

    g.ascend(true);
    // Advance through the ascend intro animation (`ascend_duration` ticks)
    for _ in 0..(g.ascend_duration + 5) {
        g.logic();
    }
    assert!(g.on_ascend);
    assert!((g.prestige - 10.0).abs() < 1e-9);
    assert!((g.heavenly_chips - 10.0).abs() < 1e-9);

    // Purchase Legacy (uid 263, price 1)
    let legacy_id = upgrade_id_by_name("Legacy").unwrap();
    assert!(g.purchase_heavenly_upgrade(legacy_id));
    assert!(g.upgrades[legacy_id].bought);
    assert!((g.heavenly_chips - 9.0).abs() < 1e-9);

    // Reincarnate in Born Again mode (ascension_mode = 1)
    g.next_ascension_mode = 1;
    g.reincarnate(true);
    assert!(!g.on_ascend);
    assert_eq!(g.ascension_mode, 1);
    assert_eq!(g.resets, 1);
    // In Born Again, prestige upgrades are disabled by `has`
    assert!(!g.has_id(legacy_id));
    assert_eq!(g.cookies, 0.0);
}

#[test]
fn minigames_garden_market_pantheon_grimoire() {
    let mut g = GameState::new();
    g.now_override = Some(1_700_000_000_000.0);
    g.earn(1e24);
    g.lumps = 100.0;
    g.lumps_total = 100.0;
    for bid in 0..10 {
        g.buy_building(bid, Some(100));
    }
    g.level_up_building(0, false); // Cursor lv1
    g.level_up_building(0, false); // Cursor lv2 (needed for Stock Market office upgrade)
    g.level_up_building(2, false); // Farm lv1 -> Garden
    g.level_up_building(5, false); // Bank lv1 -> Market
    g.level_up_building(6, false); // Temple lv1 -> Pantheon
    g.level_up_building(7, false); // Wizard tower lv1 -> Grimoire
    g.calculate_gains();

    // 1. Garden: plant Baker's wheat (0) at center tile (2,2), mature, harvest, soil switch, sacrifice
    assert!(g.garden_is_tile_unlocked(2, 2));
    g.garden.seed_selected = 0;
    assert!(g.garden_click_tile(2, 2, false));
    assert_eq!(g.garden.plot[2][2][0], 1); // plant_id + 1
    // Mature and harvest
    g.garden.plot[2][2][1] = 100;
    assert!(g.garden_harvest(2, 2));
    assert_eq!(g.garden.plot[2][2][0], 0);
    assert_eq!(g.garden.harvests, 1);
    // Unlock all seeds and test sacrifice (+10 lumps)
    for p in 0..GARDEN_PLANTS.len() {
        g.garden.unlocked_seeds[p] = true;
    }
    g.garden_get_unlocked_n();
    let lumps_before = g.lumps;
    assert!(g.garden_convert());
    assert!((g.lumps - (lumps_before + 10.0)).abs() < 1e-9);
    assert_eq!(g.garden.convert_times, 1);

    // 2. Stock Market: tick, buy/sell, office upgrade, broker, loan
    g.market_tick();
    assert!(g.market.ticks >= 1);
    assert!(g.market_buy_broker());
    assert_eq!(g.market.brokers, 1);
    assert!(g.market_buy_good(0, 10));
    assert_eq!(g.market.goods[0].stock, 10);
    // Same-tick sell blocked until next tick
    assert!(!g.market_sell_good(0, 5));
    g.market_tick();
    assert!(g.market_sell_good(0, 5));
    assert_eq!(g.market.goods[0].stock, 5);
    assert!(g.market_upgrade_office());
    assert_eq!(g.market.office_level, 1);
    g.market.office_level = 2; // Palace of Greed unlocks Loan 1
    assert!(g.market_take_loan(1));
    assert!(g.has_buff("Loan 1").is_some());

    // 3. Pantheon: slot god in Diamond (0), verify has_god, unslot, refill
    assert!(g.pantheon_place_god(0, 0)); // Holobore into Diamond
    assert_eq!(g.has_god("asceticism"), 1);
    assert_eq!(g.pantheon.swaps, 2);
    assert!(g.pantheon_place_god(0, -1)); // unslot free
    assert_eq!(g.has_god("asceticism"), 0);
    assert_eq!(g.pantheon.swaps, 2);

    // 4. Grimoire: magicM, deterministic cast of Conjure Baked Goods & Force the Hand of Fate
    g.grimoire_compute_magic_m();
    assert!(g.grimoire.magic_m > 20.0);
    g.grimoire.magic = g.grimoire.magic_m;
    let cast_ok = g.grimoire_cast_spell(0, None, None, false); // Conjure Baked Goods
    assert!(cast_ok);
    assert_eq!(g.grimoire.spells_cast, 1);
    g.grimoire.magic = g.grimoire.magic_m;
    let fthof_ok = g.grimoire_cast_spell(1, None, None, false); // Force the Hand of Fate
    assert!(fthof_ok);
    assert!(!g.shimmers.is_empty());
}
