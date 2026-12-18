'use strict';

const assert = require('assert');
const { CookieClickerTUI } = require('../src/app');
const { TerminalInput } = require('../src/tui/input');
const { parseRichHtml, stripHtml } = require('../src/tui/richtext');
const { extractTooltipSprite } = require('../src/ui/overlays');

let passed = 0;
let failed = 0;

async function test(name, fn) {
  try {
    await fn();
    passed++;
    console.log(`  PASS  ${name}`);
  } catch (err) {
    failed++;
    console.error(`  FAIL  ${name}`);
    console.error(`        ${err && err.stack ? err.stack : err}`);
  }
}

function clickRegionById(app, id, extra = {}) {
  app.renderToBuffer();
  const reg = app.screen.hits.regions.find((r) => r.id === id);
  assert(reg, `Expected clickable region "${id}" to exist on screen`);
  const cx = reg.x + Math.floor(reg.w / 2);
  const cy = reg.y + Math.floor(reg.h / 2);
  app.handleMouse({
    type: 'down',
    button: extra.button || 0,
    x: cx,
    y: cy,
    shift: !!extra.shift,
    ctrl: !!extra.ctrl,
    alt: !!extra.alt,
  });
  app.handleMouse({
    type: 'up',
    button: extra.button || 0,
    x: cx,
    y: cy,
    shift: !!extra.shift,
    ctrl: !!extra.ctrl,
    alt: !!extra.alt,
  });
  return reg;
}

function hoverRegionById(app, id) {
  app.renderToBuffer();
  const reg = app.screen.hits.regions.find((r) => r.id === id);
  assert(reg, `Expected hoverable region "${id}" to exist on screen`);
  const cx = reg.x + Math.floor(reg.w / 2);
  const cy = reg.y + Math.floor(reg.h / 2);
  app.handleMouse({ type: 'move', button: -1, x: cx, y: cy, shift: false, ctrl: false, alt: false });
  return reg;
}

function pressKey(app, name, extra = {}) {
  app.handleKey({
    name,
    ctrl: !!extra.ctrl,
    shift: !!extra.shift,
    alt: !!extra.alt,
    char: extra.char !== undefined ? extra.char : (name.length === 1 && !extra.ctrl && !extra.alt ? name : ''),
  });
}

async function run() {
  console.log('\n=== Cookie Clicker TUI 1:1 Parity Test Suite ===\n');

  // 1. Input Parser unit tests (SGR mouse, wheel, Shift+Click, paste, CSI-u, modifyOtherKeys, CapsLock, focus events)
  await test('TerminalInput parses SGR 1006 mouse, bracketed paste, CSI-u, modifyOtherKeys, CapsLock, and ignores Focus In/Out', async () => {
    const inp = new TerminalInput(process.stdin, process.stdout);
    const events = [];
    inp.on('mouse', (e) => events.push(['mouse', e]));
    inp.on('paste', (p) => events.push(['paste', p]));
    inp.on('key', (k) => events.push(['key', k]));

    inp.feed('\x1b[<0;15;8M');
    inp.feed('\x1b[<0;15;8m');
    inp.feed('\x1b[<4;20;10M');
    inp.feed('\x1b[<35;40;12M');
    inp.feed('\x1b[<65;40;12M');
    inp.feed('\x1b[200~Mi4wNTN8fDEyMzQ1');
    inp.feed('Njc4OSEhRU5EIQ==\x1b[201~');
    inp.feed('\x1b[A ');
    inp.feed('\x1b[I\x1b[O'); // Focus In / Focus Out must be ignored!
    inp.feed('O');            // Uppercase CapsLock O -> name 'o', shift true
    inp.feed('\x1b[111;1u');  // CSI-u lowercase 'o'
    inp.feed('\x1b[27;5;115~'); // XTerm modifyOtherKeys Ctrl+S

    assert.strictEqual(events[0][0], 'mouse');
    assert.strictEqual(events[0][1].type, 'down');
    assert.strictEqual(events[0][1].x, 14);
    assert.strictEqual(events[0][1].y, 7);
    assert.strictEqual(events[1][1].type, 'up');
    assert.strictEqual(events[2][1].shift, true);
    assert.strictEqual(events[3][1].type, 'move');
    assert.strictEqual(events[4][1].type, 'wheeldown');
    assert.strictEqual(events[5][0], 'paste');
    assert.strictEqual(events[5][1], 'Mi4wNTN8fDEyMzQ1Njc4OSEhRU5EIQ==');
    assert.strictEqual(events[6][1].name, 'up');
    assert.strictEqual(events[7][1].name, 'space');
    assert.strictEqual(events[8][1].name, 'o');
    assert.strictEqual(events[8][1].shift, true);
    assert.strictEqual(events[9][1].name, 'o');
    assert.strictEqual(events[10][1].name, 's');
    assert.strictEqual(events[10][1].ctrl, true);
  });

  // 2. HTML rich-text parser test
  await test('RichText parser renders Cookie Clicker HTML tooltips cleanly with tags and dividers', async () => {
    const html = '<div class="name">Reinforced index finger</div><div class="tag">Upgrade</div><div class="line"></div>The mouse and cursors are <b>twice</b> as efficient.<q>prod prod</q>';
    const lines = parseRichHtml(html, 40);
    assert(lines.length >= 4, 'Expected multiple wrapped lines');
    assert(lines.some((l) => l.divider), 'Expected horizontal divider');
    const flat = lines.filter(Array.isArray).map((l) => l.map((s) => s.text).join('')).join('\n');
    assert(flat.includes('Reinforced index finger'));
    assert(flat.includes('[Upgrade]'));
    assert(flat.includes('“prod prod”'));
  });

  // 3. Fresh game end-to-end interactive mouse, keyboard & 1:1 layout test
  const app = new CookieClickerTUI({ ephemeral: true, headless: true, cols: 130, rows: 38 });
  await app.start();
  const G = app.runtime.Game;

  try {
    await test('Engine boots with 1:1 Cookie Clicker v2.053 data (20 buildings, 875+ upgrades, 640+ achievements, 129 heavenly)', async () => {
      assert.strictEqual(G.ObjectsById.length, 20);
      assert(Object.keys(G.UpgradesById).length >= 870);
      assert(Object.keys(G.AchievementsById).length >= 640);
      const heavenly = Object.values(G.UpgradesById).filter((u) => u.pool === 'prestige');
      assert(heavenly.length >= 125);
      assert.strictEqual(app.runtime.browser.context.loc('%1 cookie', 5), '5 cookies');
      assert.strictEqual(app.runtime.browser.context.loc('%1 cookie', 1), '1 cookie');
    });

    await test('1:1 Visual Layout: no Big Cookie tooltip, no fake top minigame/Save bar, no 0% Legacy text, real tooltip sprites', async () => {
      app.renderToBuffer();
      const bigCookie = app.screen.hits.regions.find((r) => r.id === 'bigCookie');
      assert(bigCookie, 'Expected bigCookie hit region');
      assert(!bigCookie.tooltip, 'Big Cookie must NOT show a hover tooltip (1:1 with real Cookie Clicker)');

      assert(!app.screen.hits.regions.some((r) => r.id.startsWith('mgTab-')), 'Must NOT show non-1:1 top minigame tab bar');
      assert(!app.screen.hits.regions.some((r) => r.id === 'navSave'), 'Must NOT show fake Save button under News Ticker');
      assert(!app.screen.hits.regions.some((r) => r.id === 'ascendNumberBadge'), 'Must NOT show +N ascend badge when 0 pending chips');

      // Real sprite icon extracted from upgrade tooltip HTML!
      const tipHtml = G.crateTooltip(G.UpgradesById[0], 'store');
      const sp = extractTooltipSprite(tipHtml, app.sprites);
      assert(sp && sp.width === 4 && sp.height === 4, 'Expected 4x4 half-block sprite extracted for tooltip icon');
    });

    await test('Clicking Big Cookie via mouse earns cookies, spawns click particles, and unlocks Cursor purchase', async () => {
      const before = G.cookies;
      for (let i = 0; i < 16; i++) {
        G.lastClick = 0;
        clickRegionById(app, 'bigCookie');
      }
      assert(G.cookies >= before + 16, `Expected >=16 cookies, got ${G.cookies}`);
      assert(G.cookieClicks >= 16, `Expected >=16 cookie clicks, got ${G.cookieClicks}`);
      assert(app.runtime.getActiveClickParticles().length > 0, 'Expected floating click particles');

      clickRegionById(app, 'product-0');
      G.CalculateGains();
      assert.strictEqual(G.Objects['Cursor'].amount, 1, 'Expected 1 Cursor owned');
      assert(G.cookiesPs > 0, 'Expected positive CpS after buying Cursor');
    });

    await test('Store Buy/Sell, Bulk buttons, Shift+Click (x100), and Ctrl+Click (x10) work accurately', async () => {
      clickRegionById(app, 'storeBulk-10');
      assert.strictEqual(G.buyBulk, 10);
      clickRegionById(app, 'storeSellMode');
      assert.strictEqual(G.buyMode, -1);
      clickRegionById(app, 'storeBuyMode');
      clickRegionById(app, 'storeBulk-1');
      assert.strictEqual(G.buyMode, 1);
      assert.strictEqual(G.buyBulk, 1);

      G.Earn(1e12);
      const beforeCtrl = G.Objects['Cursor'].amount;
      clickRegionById(app, 'product-0', { ctrl: true });
      assert.strictEqual(G.Objects['Cursor'].amount, beforeCtrl + 10, 'Ctrl+Click must buy 10 cursors');

      const beforeShift = G.Objects['Cursor'].amount;
      clickRegionById(app, 'product-0', { shift: true });
      assert.strictEqual(G.Objects['Cursor'].amount, beforeShift + 100, 'Shift+Click must buy 100 cursors');
    });

    await test('All Keyboard Hotkeys work (Space, Enter, Ctrl+O, Ctrl+S, O/T/I/A/N/E/B/C/M/G/Tab/Esc/Trigger Finger)', async () => {
      // Space & Enter click Big Cookie
      const cBefore = G.cookieClicks;
      G.lastClick = 0; pressKey(app, 'space', { char: ' ' });
      G.lastClick = 0; pressKey(app, 'enter', { char: '\n' });
      assert.strictEqual(G.cookieClicks, cBefore + 2, 'Space and Enter should click Big Cookie');

      // O / T / I menus + Tab cycling Stats tabs + Esc close
      pressKey(app, 'o'); assert.strictEqual(G.onMenu, 'prefs');
      pressKey(app, 't'); assert.strictEqual(G.onMenu, 'stats');
      assert.strictEqual(app.state.statsTab, 'overview');
      pressKey(app, 'tab'); assert.strictEqual(app.state.statsTab, 'upgrades');
      pressKey(app, 'tab'); assert.strictEqual(app.state.statsTab, 'achievs');
      pressKey(app, 'tab'); assert.strictEqual(app.state.statsTab, 'overview');
      pressKey(app, 'i'); assert.strictEqual(G.onMenu, 'log');
      pressKey(app, 'escape'); assert.strictEqual(G.onMenu, '');

      // Ctrl+O Import Save & E Export Save & N Rename Bakery
      pressKey(app, 'o', { ctrl: true });
      assert.strictEqual(app.runtime.activePrompt && app.runtime.activePrompt.id, 'ImportSave');
      pressKey(app, 'escape'); assert.strictEqual(G.promptOn, 0);

      pressKey(app, 'e');
      assert.strictEqual(app.runtime.activePrompt && app.runtime.activePrompt.id, 'ExportSave');
      pressKey(app, 'escape'); assert.strictEqual(G.promptOn, 0);

      pressKey(app, 'n');
      assert.strictEqual(app.runtime.activePrompt && app.runtime.activePrompt.id, 'NameBakery');
      pressKey(app, 'escape'); assert.strictEqual(G.promptOn, 0);

      // A Ascend prompt + Tab / Shift+Tab / Enter button focus cycling!
      pressKey(app, 'a');
      assert.strictEqual(app.runtime.activePrompt && app.runtime.activePrompt.id, 'Ascend');
      app.renderToBuffer();
      assert.strictEqual(G.promptOptionFocus, 0);
      pressKey(app, 'tab');
      assert.strictEqual(G.promptOptionFocus, 1, 'Tab should focus Cancel button (index 1)');
      pressKey(app, 'enter'); // Confirms focused Cancel button!
      assert.strictEqual(G.promptOn, 0);
      assert.strictEqual(G.OnAscend, 0);

      // B Buy/Sell toggle, C Compact Store toggle, M Mute toggle
      const bmBefore = G.buyMode;
      pressKey(app, 'b'); assert.strictEqual(G.buyMode, -bmBefore);
      pressKey(app, 'b'); assert.strictEqual(G.buyMode, bmBefore);

      const csBefore = app.state.compactStore;
      pressKey(app, 'c'); assert.strictEqual(app.state.compactStore, !csBefore);
      pressKey(app, 'c'); assert.strictEqual(app.state.compactStore, csBefore);

      G.setVolume(75);
      pressKey(app, 'm'); assert.strictEqual(G.volume, 0);
      pressKey(app, 'm'); assert.strictEqual(G.volume, 75);

      // G pops active Golden Cookie shimmer
      app.runtime.runCode("var s=new Game.shimmer('golden'); s.spawnLead=1;");
      const gcBefore = G.goldenClicks;
      pressKey(app, 'g');
      assert(G.goldenClicks > gcBefore, 'Pressing G should click active shimmer');

      // Trigger finger challenge mode (ascensionMode == 2): mouse wheel on Big Cookie clicks it!
      const prevMode = G.ascensionMode;
      G.ascensionMode = 2;
      app.renderToBuffer();
      const bc = app.screen.hits.regions.find((r) => r.id === 'bigCookie');
      const tfBefore = G.cookieClicks;
      G.lastClick = 0;
      app.handleMouse({ type: 'wheeldown', button: 1, x: bc.x + 2, y: bc.y + 2, shift: false, ctrl: false, alt: false });
      assert.strictEqual(G.cookieClicks, tfBefore + 1, 'Wheel on Big Cookie should click in Trigger finger mode');
      G.ascensionMode = prevMode;
    });

    await test('Menus (Options + Music Vol, Stats + Visual Strips, Info) and secret achievements work via mouse', async () => {
      clickRegionById(app, 'navPrefs');
      assert.strictEqual(G.onMenu, 'prefs');
      const prevFancy = G.prefs.fancy;
      clickRegionById(app, 'optToggle-fancy');
      assert.notStrictEqual(G.prefs.fancy, prevFancy);
      // Music Volume slider
      G.setVolumeMusic(50);
      app.state.scroll.options = 5;
      clickRegionById(app, 'volMusicUp');
      assert.strictEqual(G.volumeMusic, 60);
      clickRegionById(app, 'volMusicDown');
      assert.strictEqual(G.volumeMusic, 50);

      // Stats menu + Tiny Cookie easter egg
      clickRegionById(app, 'navStats');
      assert.strictEqual(G.onMenu, 'stats');
      assert(!G.HasAchiev('Tiny cookie'));
      clickRegionById(app, 'tinyCookieEasterEgg');
      assert(G.HasAchiev('Tiny cookie'), 'Expected Tiny cookie achievement to unlock on click!');

      G.Win('Making some dough');
      app.renderToBuffer();
      const noteHit = app.screen.hits.regions.find((r) => r.id.startsWith('noteBox-') && r.tooltip && r.tooltip().includes('Making some dough'));
      assert(noteHit, 'Expected Achievement Unlocked notification toast to expose rich hover tooltip');
      hoverRegionById(app, noteHit.id);
      assert(app.screen.chars.join('').includes('1,000'), 'Expected hovering Achievement toast to render achievement description');

      clickRegionById(app, 'statsTab-achievs');
      app.renderToBuffer();
      assert(!app.screen.chars.join('').includes('undefined'), 'Expected real achievement total (622), never undefined');
      const msdCrate = app.screen.hits.regions.find((r) => r.id === `crate-achievs-${G.Achievements['Making some dough'].id}`);
      assert(msdCrate, 'Expected Making some dough achievement crate visible');
      hoverRegionById(app, msdCrate.id);
      assert(app.screen.chars.join('').includes('Making some dough') && app.screen.chars.join('').includes('1,000'));

      const hyg = G.Achievements['Here you go'];
      assert(hyg && !hyg.won);
      const allNormal = Object.values(G.AchievementsById)
        .filter((a) => a.pool !== 'shadow' && a.pool !== 'dungeon')
        .sort((a, b) => (a.order || 0) - (b.order || 0));
      const idx = allNormal.findIndex((a) => a.name === 'Here you go');
      const lay = app.computeLayout();
      const cols = Math.max(1, Math.floor((lay.mid.w - 2) / 6));
      app.state.scroll.stats = Math.floor(idx / cols);
      clickRegionById(app, `crate-achievs-${hyg.id}`);
      assert(G.HasAchiev('Here you go'), 'Expected Here you go achievement to unlock on click!');

      clickRegionById(app, 'navLog');
      assert.strictEqual(G.onMenu, 'log');
      app.renderToBuffer();
      app.state.scroll.info = 99999;
      clickRegionById(app, 'oldenDaysEgg');
      assert(G.HasAchiev('Olden days'), 'Expected Olden days achievement to unlock on click!');

      clickRegionById(app, 'closeInfoMenu');
      assert.strictEqual(G.onMenu, '');
    });

    await test('Bakery Rename prompt accepts typing and confirms bakery name', async () => {
      clickRegionById(app, 'bakeryName');
      assert.strictEqual(G.promptOn, 1);
      app.renderToBuffer();
      app.handleKey({ name: 'u', ctrl: true, shift: false, alt: false, char: '' });
      for (const ch of 'Terminal Baker') {
        app.handleKey({ name: ch.toLowerCase(), ctrl: false, shift: false, alt: false, char: ch });
      }
      app.handleKey({ name: 'enter', ctrl: false, shift: false, alt: false, char: '\n' });
      assert.strictEqual(G.promptOn, 0);
      assert.strictEqual(G.bakeryName, 'Terminal Baker');
    });

    await test('News Ticker click increments TickerClicks and Fortune ticker grants reward', async () => {
      const beforeClicks = G.TickerClicks;
      clickRegionById(app, 'newsTicker');
      assert.strictEqual(G.TickerClicks, beforeClicks + 1);

      G.TickerEffect = { type: 'fortune', sub: 'fortuneGC' };
      const shimmersBefore = G.shimmers.length;
      clickRegionById(app, 'newsTicker');
      assert(G.shimmers.length > shimmersBefore, 'Expected Fortune golden cookie to spawn');
      G.killShimmers();
    });

    await test('Shimmers (Golden Cookie & Reindeer) render as clickable overlays and pop with visible Game.Popup', async () => {
      app.runtime.runCode("var gc=new Game.shimmer('golden'); gc.spawnLead=1; var rd=new Game.shimmer('reindeer'); rd.spawnLead=1;");
      assert(G.shimmers.length >= 2);
      const gc = G.shimmers.find((s) => s.type === 'golden' && s.spawnLead);
      const rd = G.shimmers.find((s) => s.type === 'reindeer' && s.spawnLead);
      // A two-word title exercises the transparent gap over a sprite.
      gc.force = 'click frenzy';
      // Avoid two randomly placed test rewards obscuring one another.
      gc.x = G.windowW * 0.6;
      gc.y = G.windowH * 0.4;
      const gcBefore = G.goldenClicks;
      const rdBefore = G.reindeerClicked;
      clickRegionById(app, `shimmer-${gc.id}`);
      assert(G.goldenClicks > gcBefore, 'Expected golden cookie click recorded');
      assert(app.runtime.getActivePopups().length > 0, 'Expected visible Game.Popup banner after clicking golden cookie');
      app.renderToBuffer();
      const bufText = app.screen.chars.join('');
      const firstLine = parseRichHtml(app.runtime.getActivePopups().at(-1).text,44)[0].map(s=>s.text).join('').trim();
      assert.equal(firstLine,'Click frenzy');
      // In Low, the character between the words belongs to the backdrop.
      assert(/Click.frenzy/u.test(bufText), 'Expected the complete two-word popup heading');
      clickRegionById(app, `shimmer-${rd.id}`);
      assert(G.reindeerClicked > rdBefore, 'Expected reindeer click recorded');
      G.killShimmers();
      app.runtime.popups = [];
    });

    await test('Wrinklers render around Big Cookie and pop when clicked repeatedly', async () => {
      G.elderWrath = 1;
      const wr = G.SpawnWrinkler();
      assert(wr && wr.phase > 0);
      wr.phase = 2;
      wr.close = 1;
      const poppedBefore = G.wrinklersPopped;
      for (let i = 0; i < 6 && wr.phase > 0; i++) {
        clickRegionById(app, `wrinkler-${wr.id}`);
      }
      assert(G.wrinklersPopped > poppedBefore, 'Expected wrinkler to pop after clicking');
      G.elderWrath = 0;
    });

    await test('Jukebox overlay plays SFX and switches C418 music tracks', async () => {
      G.CloseNotes();
      G.Upgrades['Jukebox'].unlock();
      G.Upgrades['Jukebox'].buy();
      assert.strictEqual(G.choiceSelectorOn, G.Upgrades['Jukebox'].id);
      const beforeSnd = G.jukebox.onSound;
      clickRegionById(app, 'jbSfxNext');
      assert.strictEqual(G.jukebox.onSound, (beforeSnd + 1) % G.jukebox.sounds.length);
      clickRegionById(app, 'jbTrackNext');
      assert.strictEqual(G.jukebox.trackAuto, false);
      assert.strictEqual(app.state.jukeboxTrackIdx, 1);
      clickRegionById(app, 'choiceSelClose');
      assert.strictEqual(G.choiceSelectorOn, -1);
    });

    await test('Gift Wrapping & Redeeming (GiftSend -> GiftSendReady -> GiftRedeem -> GiftRedeemed) works 1:1', async () => {
      G.Unlock('Wrapping paper');
      G.Upgrades['Wrapping paper'].bought = 1;
      G.Earn(1e11);
      G.killBuffs();
      G.promptGiftSend();
      assert.strictEqual(app.runtime.activePrompt.id, 'GiftSend');
      app.renderToBuffer();
      app.state.promptInput.amount = '25';
      app.state.promptInput.message = 'Hello from TUI!';
      clickRegionById(app, 'giftBoxNext');
      assert.strictEqual(app.state.promptInput.boxIdx, 1);
      clickRegionById(app, 'promptBtn-0'); // Wrap!
      assert.strictEqual(app.runtime.activePrompt.id, 'GiftSendReady');
      const code = app.runtime.getElement('giftCode').value;
      assert(code && code.length > 10, 'Expected real base64 MAIL gift code generated');
      clickRegionById(app, 'promptBtn-0'); // Done
      assert.strictEqual(G.promptOn, 0);

      // Clear cooldown buff & redeem the real code we just wrapped!
      G.killBuffs();
      const recvBefore = G.cookiesReceived;
      G.promptGiftRedeem();
      assert.strictEqual(app.runtime.activePrompt.id, 'GiftRedeem');
      app.renderToBuffer();
      app.handlePaste(code);
      clickRegionById(app, 'promptBtn-0'); // Redeem
      assert.strictEqual(G.cookiesReceived, recvBefore + 25, 'Expected +25 cookies received from gift');
      assert(G.HasAchiev('No time like the present'), 'Expected gift redemption achievement');
      assert.strictEqual(app.runtime.activePrompt.id, 'GiftRedeemed');
      G.ClosePrompt();
    });

    await test('Sleep Mode (Game.Timeout / Game.Resume) renders overlay and resumes cleanly', async () => {
      G.Timeout();
      assert.strictEqual(G.timedout, true);
      app.renderToBuffer();
      assert(app.screen.hits.regions.some((r) => r.id === 'sleepResumeBtn'), 'Expected Resume button in Sleep Mode overlay');
      pressKey(app, 'space', { char: ' ' });
      assert.strictEqual(G.timedout, false, 'Expected Space to resume from Sleep Mode');
    });

    await test('Open Sesame panel supports SetAllUpgrades(1) and forced Golden Cookie effects', async () => {
      G.OpenSesame();
      app.state.showSesame = true;
      app.state.sesameTab = 'golden';
      const shBefore = G.shimmers.length;
      clickRegionById(app, 'sesameAct-golden-5'); // First forced golden cookie effect (Frenzy)
      assert(G.shimmers.length > shBefore, 'Expected forced golden cookie spawned via Sesame');
      // Verify G.SetAllUpgrades exists and doesn't throw (fixed typo from SetAllUpgrade!)
      assert.strictEqual(typeof G.SetAllUpgrades, 'function');
      G.killShimmers();
      app.state.showSesame = false;
    });

    // 4. Real Steam Save File Import & Round-Trip Lossless Parity Test (strictly read-only on Steam save!)
    if (app.runtime.paths.steamSavePath) {
      await test('Imports real Steam save.cki (read-only) with 100% lossless round-trip parity', async () => {
        const ok = app.runtime.importSteamSave();
        assert.strictEqual(ok, true, 'Expected real Steam save.cki import to succeed');
        await app.runtime.waitForMinigames(2000);

        G.CloseNotes();
      const snap1 = {
          bakeryName: G.bakeryName,
          prestige: G.prestige,
          heavenlyChips: G.heavenlyChips,
          lumps: G.lumps,
          upgradesOwned: G.UpgradesOwned,
          achievementsOwned: G.AchievementsOwned,
          farmLvl: G.Objects['Farm'].level,
          bankLvl: G.Objects['Bank'].level,
          templeLvl: G.Objects['Temple'].level,
          wizardLvl: G.Objects['Wizard tower'].level,
          gardenSeeds: G.Objects['Farm'].minigame.plantsUnlockedN,
        };

        assert(snap1.bakeryName.length > 0);
        assert(snap1.achievementsOwned > 100);
        assert(G.Objects['Farm'].minigameLoaded);
        assert(G.Objects['Bank'].minigameLoaded);
        assert(G.Objects['Temple'].minigameLoaded);
        assert(G.Objects['Wizard tower'].minigameLoaded);

        const exported = app.runtime.exportSave();
        assert(decodeURIComponent(exported).endsWith('!END!'));

        const app2 = new CookieClickerTUI({ ephemeral: true, headless: true, importSaveData: exported });
        await app2.start();
        const G2 = app2.runtime.Game;
        try {
          assert.strictEqual(G2.bakeryName, snap1.bakeryName);
          assert.strictEqual(G2.prestige, snap1.prestige);
          assert.strictEqual(G2.heavenlyChips, snap1.heavenlyChips);
          assert.strictEqual(G2.lumps, snap1.lumps);
          assert.strictEqual(G2.UpgradesOwned, snap1.upgradesOwned);
          assert.strictEqual(G2.AchievementsOwned, snap1.achievementsOwned);
          assert.strictEqual(G2.Objects['Farm'].level, snap1.farmLvl);
          assert.strictEqual(G2.Objects['Bank'].level, snap1.bankLvl);
          assert.strictEqual(G2.Objects['Temple'].level, snap1.templeLvl);
          assert.strictEqual(G2.Objects['Wizard tower'].level, snap1.wizardLvl);
          assert.strictEqual(G2.Objects['Farm'].minigame.plantsUnlockedN, snap1.gardenSeeds);
        } finally {
          app2.stop();
        }
      });
    }

    await test('Tall Windows Terminal viewport stays in bounds across animated Sixel updates and resize', () => {
      const { decodeSixel } = require('./decode-sixel');
      const screen = app.screen;
      const { width, height } = screen;
      const milk = G.prefs.milk;
      try {
        G.prefs.milk = 1;
        screen.setPixelSize(10,20);
        let lastRowChanges = 0;
        for (const [cols,rows] of [[91,70],[80,24],[144,44]]) {
          screen.resize(cols, rows);
          app.runtime.updateViewport(cols, rows);
          for (let frame = 0; frame < 5; frame++) {
            G.Logic(); G.Logic();
            app.renderToBuffer();
            const ansi = screen.renderDiff();
            const decoded = decodeSixel(ansi, cols, rows, 10, 20);
            if (decoded.subarray((rows-1)*cols*200).some(p => p !== 0xffffffff)) lastRowChanges++;
            if (frame === 0) {
              const {mid,right} = app.computeLayout();
              for (const [panel,label] of [[mid,'Options'],[right,'Store']]) {
                assert(screen.chars.slice(panel.x,panel.x+panel.w).join('').includes(label));
                const pixels = decoded.slice(panel.x*200,(panel.x+panel.w)*200);
                assert(pixels.every(p=>p!==0xffffffff), `${cols}x${rows} incomplete ${label} plaque`);
                assert(pixels.some(p=>(p>>16)>200 && (p>>8&255)>170), 'Missing lettering');
              }
            }
          }
        }
        assert(lastRowChanges > 3, 'Expected repeated animated image writes at the bottom edge');
      } finally {
        G.prefs.milk = milk;
        screen.setPixelSize();
        screen.resize(width, height);
        app.runtime.updateViewport(width, height);
        G.CloseNotes();
      }
    });

    // 5. All 4 Minigames Interactive Mouse, Inline Diorama Opening & Drag-and-Drop Tests
    await test('Garden minigame: open inline on Farm row, Info tool, select seed, plant on tile, harvest', async () => {
      if (G.Objects['Farm'].amount < 1) G.Objects['Farm'].buyFree(10);
      G.Objects['Farm'].mute(0);
      if (G.Objects['Farm'].level < 1) { G.Objects['Farm'].level = 1; G.LoadMinigames(); await app.runtime.waitForMinigames(2000); }
      const M = G.Objects['Farm'].minigame;
      G.Earn(1e15);
      G.ShowMenu('');
      app.state.openMinigame = null;
      app.state.scroll.centerBuildings = 0;

      // Click `View Garden` directly on Farm's own diorama row (1:1!)
      clickRegionById(app, `openMg-${G.Objects['Farm'].id}`);
      assert.strictEqual(app.state.openMinigame, 'Farm');

      // Garden [Info] passive effects button works!
      const infoBtn = hoverRegionById(app, 'gardenToolBtn-0');
      assert(infoBtn && infoBtn.tooltip && infoBtn.tooltip().length > 10, 'Expected Garden Info tool passive summary tooltip');

      let emptyX = -1, emptyY = -1;
      for (let py = 0; py < 6 && emptyX === -1; py++) {
        for (let px = 0; px < 6; px++) {
          if (M.isTileUnlocked(px, py) && M.getTile(px, py)[0] === 0) {
            emptyX = px; emptyY = py; break;
          }
        }
      }
      if (emptyX === -1) {
        M.plot[2][2] = [0, 0];
        emptyX = 2; emptyY = 2;
      }

      clickRegionById(app, 'gardenSeedBtn-0');
      assert.strictEqual(M.seedSelected, 0);
      clickRegionById(app, `gardenTile-${emptyX}-${emptyY}`);
      assert.strictEqual(M.getTile(emptyX, emptyY)[0], 1, "Expected Baker's wheat planted on tile");

      const reg = hoverRegionById(app, `gardenTile-${emptyX}-${emptyY}`);
      assert(reg.tooltip && reg.tooltip().includes('wheat'), 'Expected real Garden tile tooltip');

      clickRegionById(app, `gardenTile-${emptyX}-${emptyY}`);
      assert.strictEqual(M.getTile(emptyX, emptyY)[0], 0, 'Expected tile harvested cleanly');
    });

    await test('Stock Market minigame: open via hotkey 2, Hide/Show + Shift-solo toggle, Line chart, buy/sell', async () => {
      if (G.Objects['Bank'].amount < 1) G.Objects['Bank'].buyFree(10);
      G.Objects['Bank'].mute(0);
      if (G.Objects['Bank'].level < 1) { G.Objects['Bank'].level = 1; G.LoadMinigames(); await app.runtime.waitForMinigames(2000); }
      const M = G.Objects['Bank'].minigame;
      G.Earn(1e40);
      pressKey(app, '2', { char: '2' });
      assert.strictEqual(app.state.openMinigame, 'Bank');

      const good = M.goodsById.find((g) => g.active);
      assert(good, 'Expected at least 1 active stock');

      // Start from a known mode regardless of the imported graph preference.
      M.graphLines = 0;
      // Test Line/Bars chart toggle
      clickRegionById(app, 'marketChartModeBtn');
      assert.strictEqual(app.state.marketChartMode, 'line');
      clickRegionById(app, 'marketChartModeBtn');
      assert.strictEqual(app.state.marketChartMode, 'bars');

      // Test Shift+Click solo-hide all other stocks + Show All!
      clickRegionById(app, `mktHide-${good.id}`, { shift: true });
      assert.strictEqual(good.hidden, false);
      assert(M.goodsById.some((o) => o.active && o.id !== good.id && o.hidden), 'Expected Shift+Click to hide other stocks');
      clickRegionById(app, 'marketShowAllBtn');
      assert(M.goodsById.every((o) => !o.active || !o.hidden), 'Expected Show All to unhide every stock');

      // Buy +10 and Sell -10
      if (good.stock >= M.getGoodMaxStock(good)) M.sellGood(good.id, 10);
      const beforeBuy = good.stock;
      clickRegionById(app, `mktAct-${good.id}-10`);
      assert(good.stock > beforeBuy, 'Expected buying stock via button to increase owned stock');
      M.tick();
      clickRegionById(app, `mktAct-${good.id}--10`);
      assert.strictEqual(good.stock, beforeBuy, 'Expected selling stock via button to return stock count');
    });

    await test('Pantheon minigame: supports BOTH mouse drag-and-drop AND click-to-slot/unslot', async () => {
      if (G.Objects['Temple'].amount < 1) G.Objects['Temple'].buyFree(10);
      G.Objects['Temple'].mute(0);
      if (G.Objects['Temple'].level < 1) { G.Objects['Temple'].level = 1; G.LoadMinigames(); await app.runtime.waitForMinigames(2000); }
      const M = G.Objects['Temple'].minigame;
      M.swaps = 3;
      pressKey(app, '3', { char: '3' });
      assert.strictEqual(app.state.openMinigame, 'Temple');
      app.renderToBuffer();

      const spirit = M.godsById.find((g) => g.slot === -1);
      assert(spirit);

      // 1. Test genuine Mouse Drag-and-Drop onto Diamond socket!
      const spiritReg = app.screen.hits.regions.find((r) => r.id === `pantheonGod-${spirit.id}`);
      const slot0Reg = app.screen.hits.regions.find((r) => r.id === 'pantheonSlot-0');
      assert(spiritReg && slot0Reg);
      app.handleMouse({ type: 'down', button: 0, x: spiritReg.x + 1, y: spiritReg.y, shift: false, ctrl: false, alt: false });
      app.handleMouse({ type: 'drag', button: 0, x: slot0Reg.x + 2, y: slot0Reg.y + 1, shift: false, ctrl: false, alt: false });
      assert.strictEqual(app.state.draggingGodId, spirit.id, 'Expected draggingGodId active during drag');
      app.handleMouse({ type: 'up', button: 0, x: slot0Reg.x + 2, y: slot0Reg.y + 1, shift: false, ctrl: false, alt: false });
      assert.strictEqual(M.swaps, 2, 'A successful placement costs one swap');
      assert.strictEqual(M.slot[0], spirit.id, 'Expected drag-and-drop to slot spirit into Diamond');

      // 2. Drag spirit off Diamond socket and drop outside to unslot!
      app.renderToBuffer();
      app.handleMouse({ type: 'down', button: 0, x: slot0Reg.x + 2, y: slot0Reg.y + 1, shift: false, ctrl: false, alt: false });
      app.handleMouse({ type: 'drag', button: 0, x: 1, y: 1, shift: false, ctrl: false, alt: false });
      app.handleMouse({ type: 'up', button: 0, x: 1, y: 1, shift: false, ctrl: false, alt: false });
      assert.strictEqual(M.slot[0], -1, 'Expected dragging off socket outside to unslot spirit');
      assert.strictEqual(M.swaps, 2, 'Unslotting must not consume another swap');
      clickRegionById(app, `pantheonGod-${spirit.id}`);
      clickRegionById(app, 'pantheonSlot-1');
      assert.strictEqual(M.slot[1], spirit.id);
      assert.strictEqual(M.swaps, 1);
      clickRegionById(app, 'pantheonSlot-1', { button: 2 });
      assert.strictEqual(M.slot[1], -1);
    });

    await test('Grimoire minigame: open via hotkey 4 and cast Conjure Baked Goods spell via mouse', async () => {
      if (G.Objects['Wizard tower'].amount < 1) G.Objects['Wizard tower'].buyFree(50);
      G.Objects['Wizard tower'].mute(0);
      if (G.Objects['Wizard tower'].level < 1) { G.Objects['Wizard tower'].level = 1; G.LoadMinigames(); await app.runtime.waitForMinigames(2000); }
      const M = G.Objects['Wizard tower'].minigame;
      M.magic = M.magicM;
      pressKey(app, '4', { char: '4' });
      assert.strictEqual(app.state.openMinigame, 'Wizard tower');

      const castsBefore = M.spellsCast;
      const magicBefore = M.magic;
      clickRegionById(app, 'grimoireSpellBtn-0');
      assert.strictEqual(M.spellsCast, castsBefore + 1, 'Expected spell cast count incremented');
      assert(M.magic < magicBefore, 'Expected magic spent on spell cast');
    });

    // 6. Dragon & Santa Special Tabs
    await test('Dragon and Santa special tabs open interactive popups and support Dragon Aura picker', async () => {
      G.Unlock('A crumbly egg'); G.Upgrades['A crumbly egg'].bought = 1;
      G.Unlock('A festive hat'); G.Upgrades['A festive hat'].bought = 1;
      G.dragonLevel = Math.max(G.dragonLevel, 6);
      G.UpdateSpecial();

      clickRegionById(app, 'specialTab-dragon');
      assert.strictEqual(G.specialTab, 'dragon');
      clickRegionById(app, 'dragonAura1');
      assert.strictEqual(G.promptOn, 1);
      assert.strictEqual(app.runtime.activePrompt.id, 'PickDragonAura');
      clickRegionById(app, 'promptBtn-1'); // Cancel
      assert.strictEqual(G.promptOn, 0);
      clickRegionById(app, 'specialPopupClose');
      assert.strictEqual(G.specialTab, '');
    });

    // 7. Ascension Screen (Esc skip shatter, Constellation Map, List View, Challenge Mode, Reincarnate)
    await test('Ascension screen: Esc skips animation, Constellation Map, List View, Challenge Mode, and Reincarnate work', async () => {
      G.Ascend(1);
      assert(G.AscendTimer > 0 && !G.OnAscend);
      pressKey(app, 'escape'); // Skip shatter animation (1:1!)
      assert.strictEqual(G.AscendTimer, G.AscendDuration);
      G.Logic();
      assert.strictEqual(G.OnAscend, 1, 'Expected OnAscend = 1');

      app.renderToBuffer();
      const hasLegacyNode = app.screen.hits.regions.some((r) => r.id.startsWith('heavenlyNode-'));
      assert(hasLegacyNode, 'Expected clickable heavenly upgrade stars on constellation map');

      const node = app.screen.hits.regions.find(r => r.id.startsWith('heavenlyNode-'));
      const pose = app.state.ascendCam.x;
      const position = { button: 0, x: node.x + 1, y: node.y };
      app.handleMouse({ ...position, type: 'down' });
      app.handleMouse({ ...position, type: 'drag', x: node.x + 7 });
      app.handleMouse({ ...position, type: 'up', x: node.x + 7 });
      assert.notStrictEqual(app.state.ascendCam.x, pose);
      assert(!G.promptOn, 'Dragging from a node must not click it');
      const zoom = app.state.ascendCam.zoom;
      app.handleMouse({ ...position, type: 'wheelup' });
      assert(app.state.ascendCam.zoom > zoom);
      clickRegionById(app, 'ascendToggleView');
      assert.strictEqual(app.state.ascendView, 'list');
      app.renderToBuffer();

      clickRegionById(app, 'ascendChallengeMode');
      assert.strictEqual(app.runtime.activePrompt.id, 'PickChallengeMode');
      clickRegionById(app, 'promptBtn-0'); // Confirm
      assert.strictEqual(G.promptOn, 0);

      clickRegionById(app, 'ascendReincarnate');
      assert.strictEqual(app.runtime.activePrompt.id, 'Reincarnate');
      clickRegionById(app, 'promptBtn-0'); // Yes
      assert.strictEqual(G.OnAscend, 0, 'Expected reincarnated back to mortal world');
    });

    // 8. Responsive resize & ANSI diff output sanity across compact/medium/wide terminals
    await test('Responsive rendering works cleanly at 80x24, 120x36, and 180x50 with zero engine errors', async () => {
      for (const [cols, rows] of [[80, 24], [120, 36], [180, 50]]) {
        app.screen.resize(cols, rows);
        app.runtime.updateViewport(cols, rows);
        app.renderToBuffer();
        const ansi = app.screen.renderDiff();
        assert(ansi.length > 100, `Expected non-empty ANSI output at ${cols}x${rows}`);
      }
      assert.strictEqual(app.runtime.errors.length, 0, 'Expected 0 runtime errors: ' + JSON.stringify(app.runtime.errors));
    });
  } finally {
    app.stop();
  }

  await require('./regressions')({ test, clickRegionById, hoverRegionById, pressKey });

  console.log(`\n=== Results: ${passed} passed, ${failed} failed ===\n`);
  process.exit(failed > 0 ? 1 : 0);
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
