'use strict';

const { CookieClickerTUI } = require('../src/app');
const { spawnSync } = require('node:child_process');
const path = require('node:path');

async function preview() {
  const app = new CookieClickerTUI({ ephemeral: true, headless: true, highRes: true, cols: 144, rows: 44 });
  try {
    await app.start();
    const { screen, state, runtime } = app;
    const G = runtime.Game;
    const hoverShot = (name,prefix) => {
      const hit = screen.hits.regions.find(h=>h.id.startsWith(prefix));
      if (!hit) throw Error('Missing preview target '+prefix);
      Object.assign(state.mouse,{x:hit.x+Math.floor(hit.w/2),y:hit.y});
      shot(name);
      if (!state.tooltipRect) throw Error('Missing tooltip for '+prefix);
      Object.assign(state.mouse,{x:-1,y:-1});
    };
    const shot = (name, overlays = false) => {
      if (!overlays) {
        G.CloseNotes();
        runtime.popups = [];
      }
      app.renderToBuffer();
      if (process.argv.length > 2 && !process.argv.slice(2).includes(name)) return;
      const { width, height, fg, bg, chars, attr, pixels } = screen;
      screen.forceFullRedraw = true;
      const stream = screen.renderDiff();
      const colors = pixels && require('./decode-sixel').decodeSixel(stream, width, height, pixels.cw, pixels.ch);
      if (pixels && colors.some((c,i) => !!pixels.mask[Math.floor(i/pixels.size)] !== (c !== 0xffffffff)))
        throw Error('Missing or misplaced Sixel pixels');
      const compare = process.argv.length === 2 || process.argv.slice(2).includes('steam');
      const raw = JSON.stringify({ name, compare, width, height, chars, fg: [...fg], bg: [...bg], attr: [...attr],
        cw: pixels?.cw, ch: pixels?.ch,
        mask: pixels && [...pixels.mask], colors: pixels && Buffer.from(colors.buffer).toString('base64') });
      const p = spawnSync('python', [path.join(__dirname, 'preview.py')], { input: raw, encoding: 'utf8', windowsHide: true });
      if (p.status !== 0) throw Error(p.stderr || p.error);
      console.log(name);
    };
    shot('early');
    // Short, densely populated viewport with several clicks in quick succession.
    screen.resize(91,35);
    screen.setPixelSize(9,19);
    runtime.updateViewport(91,35);
    G.Earn(30e6);
    [62,50,37,26,18,8,1].forEach((n, id) => G.ObjectsById[id].buyFree(n));
    G.CalculateGains();
    for (let i = 0; i < 12; i++) G.Logic();
    G.RefreshStore();
    G.RebuildUpgrades();
    shot('backdrop');
    const cookie = screen.hits.regions.find(r => r.id === 'bigCookie');
    const cx = cookie.x + cookie.w / 2, cy = cookie.y + cookie.h / 2;
    const now = Date.now();
    runtime.clickParticles = [525,405,252,40].map((age,i) => ({
      x: cx + [1,0,1,-1][i], y: cy - 1, text: '+2,997', createdAt: now - age,
    }));
    runtime.crumbParticles = [-4,-1,1,3].map((vx,i) => ({
      x: cx, y: cy, vx: vx * 0.3, vy: [-0.22,-0.48,-0.15,-0.64][i],
      ch: i%2 ? '*' : 'o', createdAt: now - 338,
    }));
    shot('clicks');
    runtime.clickParticles = [];
    runtime.crumbParticles = [];
    // Render the same fractional lifetime across both ends of a shimmer.
    const reward = runtime.runCode("new Game.shimmer('golden')");
    reward.x = G.windowW*0.15;
    reward.y = G.windowH*0.28;
    for (const [age, name] of [[0.02,'appearing'],[0.09,'rising'],[0.5,'golden'],[0.96,'fading']]) {
      reward.life = Math.round(reward.dur*G.fps*(1-age));
      G.Logic();
      shot(name);
    }
    G.killShimmers();
    const deer = runtime.runCode("new Game.shimmer('reindeer')");
    deer.l.style.opacity = '1';
    for (const [t,name] of [[0.22,'reindeer'],[0.52,'crossing']]) {
      deer.life = Math.round(deer.dur * G.fps * (1-t));
      deer.y = G.windowH * 0.35;
      shot(name);
    }
    G.killShimmers();
    runtime.popups.push({ text: 'Reindeer found!<br>+1,250 cookies', termX: 24, termY: 17, createdAt: Date.now(), ttl: 2600 });
    shot('reward',true);
    runtime.popups = [];
    G.Notify('Christmas time!', "It's Christmas season! Be on the lookout for reindeer.", G.Upgrades['Festive biscuit'].icon, 10);
    G.Notify('Achievement unlocked', 'Making some dough', G.Achievements['Making some dough'].icon, 10);
    shot('notifications',true);
    G.CloseNotes();
    screen.setPixelSize(10,20);
    screen.resize(144,44);
    runtime.updateViewport(144,44);
    shot('store');
    if (!runtime.importSteamSave()) throw Error('Steam import failed');
    await runtime.waitForMinigames(2000);
    G.ReincarnateTimer = 0;
    G.CalculateGains();
    for (let i = 0; i < 12; i++) G.Logic();
    G.RebuildUpgrades();
    G.RefreshStore();
    for (let i = 0; i < 6; i++) G.Draw();
    shot('steam');
    hoverShot('upgrade-tip','upgrade-store-');
    const savedLumpT = G.lumpT;
    G.lumpT = Date.now() - G.lumpRipeAge;
    shot('ripe');
    G.lumpT = savedLumpT;
    app.toggleResolution();
    shot('blocks');
    app.toggleResolution();
    screen.resize(91, 70);
    runtime.updateViewport(91, 70);
    shot('tall');
    screen.resize(144, 44);
    runtime.updateViewport(144, 44);
    for (const obj of G.ObjectsById.slice(1)) obj.mute(0);
    shot('buildings');
    const { season, elderWrath, milkType, bgType } = G;
    Object.assign(G, { season: 'fools', elderWrath: 0, bgType: 0,
      milkType: G.AllMilks.findIndex(m => m.pic === 'milkZebra.png') });
    shot('business');
    Object.assign(G, { season, elderWrath, milkType, bgType });
    const market = G.Objects.Bank.minigame;
    for (let i = 0; i < 65; i++) market.tick();
    market.officeLevel = 5;
    market.graphLines = 1;
    state.minigameExpanded = true;
    for (const [idx, name] of ['garden','market','pantheon','grimoire'].entries()) {
      app._toggleMinigameByIndex(idx);
      shot(name);
      if (idx === 0) {
        const garden = G.Objects.Farm.minigame;
        garden.freeze = 1;
        for (let i = 0; i < 36; i++) garden.plot[Math.floor(i/6)][i%6] = [i%34+1, i%3 ? 95 : 12];
        shot('frozen');
      }
    }
    state.openMinigame = null;
    G.ShowMenu('stats'); shot('stats');
    state.statsTab = 'achievs'; shot('awards');
    hoverShot('achievement-tip','crate-achievs-');
    state.statsTab = 'upgrades'; shot('collection');
    state.statsTab = 'overview';
    G.ShowMenu('log'); shot('info');
    screen.hits.regions.find(h=>h.id==='infoSection-updates').onClick();
    shot('history');
    G.ShowMenu('prefs'); shot('options');
    const visitor = runtime.runCode("new Game.shimmer('reindeer')");
    visitor.l.style.opacity = '1';
    visitor.life = Math.round(visitor.dur*G.fps*0.59);
    visitor.y = G.windowH * 0.63;
    shot('reindeer-text');
    G.killShimmers();
    G.bakeryNamePrompt(); shot('rename'); G.ClosePrompt();
    state.showHelp = true; shot('help'); state.showHelp = false;
    G.ShowMenu('');
    if (G.specialTabs.includes('santa')) {
      G.specialTab = 'santa';
      shot('santa');
      G.specialTab = '';
    }
    state.scroll.centerBuildings = 999;
    shot('clones');
    state.scroll.centerBuildings = 0;
    const target = screen.hits.regions.find(h => h.id === 'product-1');
    if (target) {
      Object.assign(state.mouse, { x: target.x + 8, y: target.y });
      shot('tooltip');
      Object.assign(state.mouse, { x: -1, y: -1 });
    }
    screen.resize(80, 24);
    runtime.updateViewport(80, 24);
    state.openMinigame = 'Bank';
    shot('narrow');
    state.openMinigame = null;
    G.ShowMenu('prefs'); shot('options-compact');
    hoverShot('building-tip-compact','product-1');
    screen.hits.regions.find(h=>h.id==='optionsSection-view').onClick();
    shot('display-compact');
    G.ShowMenu('stats'); shot('stats-compact');
    state.statsTab = 'achievs'; shot('awards-compact');
    state.statsTab = 'overview';
    G.ShowMenu('');
    state.showHelp = true; shot('help-compact'); state.showHelp = false;
    screen.resize(144, 44);
    runtime.updateViewport(144, 44);
    G.Ascend(1); G.AscendTimer = G.AscendDuration; G.Logic();
    shot('ascension');
    if (runtime.errors.length) throw runtime.errors[0].err;
  } finally {
    app.stop();
  }
}
preview().catch(err => { console.error(err); process.exitCode = 1; });
