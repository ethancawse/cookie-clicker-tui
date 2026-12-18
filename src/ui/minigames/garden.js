'use strict';

/**
 * Interactive Farm Minigame: Garden (1:1 with minigameGarden.js)
 * - Full 6x6 plot grid (respecting unlocked tiles per Farm level)
 * - All 34 seeds with live cost, unlock status, selection & Shift+Click multi-plant
 * - All 5 soils (Dirt, Fertilizer, Clay, Pebbles, Wood chips) with switch cooldown
 * - All tools: Harvest all (Ctrl+Shift to keep young and immortal plants), Freeze, Sacrifice Garden, Sugar Lump Refill
 * - Live tick countdown, passive garden effects summary, exact Cookie Clicker hover tooltips!
 */

const { button } = require('../menu-style');
const {
  THEME,
  lerpColor,
  hex,
  ATTR_BOLD,
  ATTR_DIM,
  truncateText,
} = require('../../tui/screen');
const { blitHalfBlock } = require('../../tui/sprites');
const { fmt, fmtSeconds, safeTooltip } = require('../helpers');

const PLANT_SHORT = {
  bakerWheat: ['Wht', hex('#e6c86e')],
  thumbcorn: ['Crn', hex('#f2d45c')],
  cronerice: ['Rce', hex('#c9d48c')],
  gildmillet: ['Gld', hex('#ffd94a')],
  clover: ['Clv', hex('#66e066')],
  goldenClover: ['GCl', hex('#ffe65c')],
  shimmerlily: ['Shm', hex('#d9f5ff')],
  elderwort: ['Eld', hex('#b8b0ff')],
  bakeberry: ['Bkb', hex('#e05c72')],
  chocoroot: ['Chc', hex('#a66e46')],
  whiteChocoroot: ['WCh', hex('#f0e2c8')],
  whiteMildew: ['Mld', hex('#d4d8de')],
  brownMold: ['BrM', hex('#9e7452')],
  meddleweed: ['Mdl', hex('#6f9653')],
  whiskerbloom: ['Whk', hex('#ffe6f2')],
  chimerose: ['Chm', hex('#ff85b3')],
  nursetulip: ['Nrs', hex('#ff7096')],
  drowsyfern: ['Drw', hex('#5c9e78')],
  wardlichen: ['Wrd', hex('#7cc4a3')],
  keenmoss: ['Ken', hex('#6ee07b')],
  queenbeet: ['Qbt', hex('#f0a830')],
  queenbeetLump: ['JQB', hex('#ff4f7b')],
  duketater: ['Duk', hex('#d99b52')],
  crumbspore: ['Crm', hex('#c79f70')],
  doughshroom: ['Dgh', hex('#e8cfa8')],
  glovemorel: ['Glv', hex('#b88565')],
  cheapcap: ['Chp', hex('#c2a382')],
  foolBolete: ['Fol', hex('#f28549')],
  wrinklegill: ['Wrk', hex('#c95b78')],
  greenRot: ['GrR', hex('#59e680')],
  shriekbulb: ['Shr', hex('#ff4747')],
  tidygrass: ['Tdy', hex('#88f279')],
  everdaisy: ['Evd', hex('#fff7ad')],
  ichorpuff: ['Ich', hex('#d4a6ff')],
};

function withGardenKeys(G, ev, run) {
  const shift = G.keys[16], ctrl = G.keys[17];
  try {
    G.keys[16] = +!!ev.shift;
    G.keys[17] = +!!ev.ctrl;
    return run();
  } finally {
    G.keys[16] = shift;
    G.keys[17] = ctrl;
  }
}

function renderGarden(screen, state, farmObj, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const M = farmObj.minigame;
  const { x, y, w, h } = rect;

  screen.fillRect(x, y, w, h, ' ', THEME.text, hex('#1a140d'));
  screen.pushClip(x, y, w, h);

  let curY = y;

  // 1. Header bar: Garden + Next Tick + Seeds Unlocked + [Expand] [x]
  const nextTickSec = Math.max(0, Math.ceil((M.nextStep - Date.now()) / 1000));
  const tickStr = M.freeze ? '* FROZEN' : `Tick: ${fmtSeconds(nextTickSec)}`;
  const hdrTitle = w < 66 ? `Garden Lv.${farmObj.level}  ${tickStr}  ${M.plantsUnlockedN}/${M.plantsN}` : `♣ Garden (Lv.${farmObj.level}) · ${tickStr} · Seeds ${M.plantsUnlockedN}/${M.plantsN}`;
  screen.fillRect(x, curY, w, 1, ' ', THEME.green, hex('#1a301e'));
  screen.drawText(x + 1, curY, hdrTitle, M.freeze ? THEME.cyan : THEME.green, hex('#1a301e'), ATTR_BOLD, Math.max(8, w - 14));

  const expLabel = state.minigameExpanded ? 'Split' : 'Expand';
  const expW = expLabel.length + 2;
  button(screen, state, x + w - 4 - expW - 1, curY, expW, expLabel, {
    id: 'mgExpand',
    z: 20,
    hover: mouse.y === curY && mouse.x >= x + w - 4 - expW - 1 && mouse.x < x + w - 5,
    fg: THEME.textMuted,
    onClick: () => { state.minigameExpanded = !state.minigameExpanded; },
  });
  button(screen, state, x + w - 4, curY, 3, 'x', {
    id: 'mgClose',
    z: 20,
    hover: mouse.y === curY && mouse.x >= x + w - 4 && mouse.x < x + w - 1,
    fg: THEME.red,
    onClick: () => { state.openMinigame = null; farmObj.switchMinigame(0); },
  });
  curY++;

  // 2. Tools Row: [Info] [Freeze] [Harvest All] [Lump Refill] [Sacrifice] + Selected Seed indicator
  let tx = x + 1;
  const toolButtons = [
    {
      label: 'Info',
      fg: THEME.cyan,
      onClick: () => {},
      tooltip: () => safeTooltip(() => M.toolTooltip(0)()),
    },
    {
      label: M.freeze ? '* Unfreeze' : '* Freeze',
      fg: M.freeze ? THEME.cyan : THEME.text,
      active: !!M.freeze,
      onClick: () => runtime.fireElementClick('gardenTool-2'),
      tooltip: () => safeTooltip(() => M.toolTooltip(2)()),
    },
    {
      label: 'Harvest All',
      fg: THEME.gold,
      onClick: ev => withGardenKeys(G, ev, () => runtime.fireElementClick('gardenTool-1')),
      tooltip: () => safeTooltip(() => M.toolTooltip(1)()),
    },
    {
      label: '♦ Refill',
      fg: G.canRefillLump() ? THEME.lump : THEME.textDim,
      onClick: () => runtime.fireElementClick('gardenLumpRefill'),
      tooltip: () => safeTooltip(() => M.refillTooltip()),
    },
  ];
  if (M.plantsUnlockedN >= M.plantsN) {
    toolButtons.push({
      label: `Sacrifice (+10♦)`,
      fg: THEME.pink,
      onClick: () => runtime.fireElementClick('gardenTool-3'),
      tooltip: () => safeTooltip(() => M.toolTooltip(3)()),
    });
  }
  for (let i = 0; i < toolButtons.length; i++) {
    const tb = toolButtons[i];
    if (w < 68) tb.label = ['Info', M.freeze ? 'Thaw' : 'Ice', 'All', '+1', 'Sac.'][i];
    const bw = tb.label.length + (w < 36 ? 1 : 2);
    if (tx + bw > x + w - 1) break;
    button(screen, state, tx, curY, bw, tb.label, {
      id: `gardenToolBtn-${i}`,
      z: 20,
      active: !!tb.active,
      hover: mouse.y === curY && mouse.x >= tx && mouse.x < tx + bw,
      fg: tb.fg,
      onClick: tb.onClick,
      tooltip: tb.tooltip,
    });
    tx += bw + (w < 36 ? 0 : 1);
  }
  if (M.seedSelected >= 0 && M.plantsById[M.seedSelected] && tx < x + w - 10) {
    const sel = M.plantsById[M.seedSelected];
    screen.drawText(tx, curY, `Planting: ${sel.name} (Click tile · Esc clear)`, THEME.gold, hex('#121e14'), ATTR_BOLD, x + w - tx - 1);
  }
  curY++;

  // 3. Soils Row
  let sx = x + 1;
  screen.drawText(sx, curY, 'Soil:', THEME.textMuted, hex('#121e14'), 0, 5);
  sx += 6;
  const soilLockSec = Math.max(0, Math.ceil((M.nextSoil - Date.now()) / 1000));
  for (let i = 0; i < M.soilsById.length; i++) {
    const soil = M.soilsById[i];
    const unlocked = farmObj.amount >= soil.req;
    const isCur = M.soil === soil.id;
    const label = w < 62 ? soil.name.slice(0, w < 38 ? 3 : 4) : soil.name;
    const bw = label.length + (w < 38 ? 0 : 2);
    if (sx + bw > x + w - 1) break;
    button(screen, state, sx, curY, bw, label, {
      id: `gardenSoilBtn-${soil.id}`,
      z: 20,
      active: isCur,
      disabled: !unlocked,
      hover: mouse.y === curY && mouse.x >= sx && mouse.x < sx + bw,
      fg: isCur ? THEME.gold : unlocked ? THEME.text : THEME.textDim,
      onClick: () => {
        if (!unlocked) return;
        runtime.fireElementClick(`gardenSoil-${soil.id}`);
      },
      tooltip: () => safeTooltip(() => M.soilTooltip(soil.id)()),
    });
    sx += bw + 1;
  }
  if (soilLockSec > 0 && sx < x + w - 8) {
    screen.drawText(sx, curY, `(${fmtSeconds(soilLockSec)})`, THEME.amber, hex('#121e14'), 0, x + w - sx - 1);
  }
  curY++;

  // 4. Split area: Left = 6x6 Plot Grid, Right = Seed Palette!
  const bodyH = Math.max(4, y + h - curY);
  const tileW = Math.min(w >= 55 && bodyH >= 19 ? 7 : w >= 66 ? 6 : 5,
    Math.max(2, Math.floor((w - 16) / 6)));
  const gridW = 6 * tileW + 2;
  const seedX = x + gridW + 1;
  const seedW = Math.max(10, w - gridW - 1);

  // Draw 6x6 Plot Grid
  const plotRowsPerTile = Math.min(Math.ceil((tileW - 1) / 2), bodyH >= 19 ? 3 : bodyH >= 13 ? 2 : 1);
  const gridTop = curY;

  for (let py = 0; py < 6; py++) {
    const ry = gridTop + py * plotRowsPerTile;
    if (ry >= y + h) break;
    for (let px = 0; px < 6; px++) {
      const rx = x + 1 + px * tileW;
      const unlocked = M.isTileUnlocked(px, py);
      const tile = M.getTile(px, py); // [plantId+1, age]
      const plant = tile[0] > 0 ? M.plantsById[tile[0] - 1] : null;
      const age = tile[1] || 0;
      const hover = mouse.x >= rx && mouse.x < rx + tileW && mouse.y >= ry && mouse.y < ry + plotRowsPerTile;

      let tileBg = unlocked ? ((px + py) % 2 === 0 ? hex('#422e1d') : hex('#4f3823')) : hex('#1c1610');
      if (hover && unlocked) tileBg = hex('#63472c');
      if (M.freeze) tileBg = lerpColor(tileBg, hex('#76cdff'), unlocked ? 0.46 : 0.19);

      screen.fillRect(rx, ry, tileW - 1, plotRowsPerTile, ' ', THEME.text, tileBg);

      if (!unlocked) {
        screen.drawCentered(rx, ry, tileW - 1, '░', hex('#2b2219'), tileBg);
      } else if (!plant) {
        screen.drawCentered(rx, ry, tileW - 1, M.seedSelected >= 0 ? '+' : '·', M.seedSelected >= 0 ? THEME.green : hex('#6b4f35'), tileBg);
      } else {
        const mature = age >= plant.mature;
        // Genuine Cookie Clicker growth stages in gardenPlants.png: 1=bud, 2=sprout, 3=bloom, 4=mature!
        const stageCol = mature
          ? 4
          : age >= plant.mature * 0.66
          ? 3
          : age >= plant.mature * 0.33
          ? 2
          : 1;
        const plantSp = sprites && sprites.getGardenPlant(plant.icon, stageCol, Math.min(plotRowsPerTile * 2, tileW - 1), plotRowsPerTile);
        if (plantSp) {
          blitHalfBlock(screen, plantSp, rx + Math.max(0, Math.floor((tileW - 1 - plantSp.width) / 2)), ry, {
            fallbackBg: tileBg,
            brightness: hover ? 1.18 : mature ? 1 : 0.73,
            tint: M.freeze ? [145, 215, 255, 0.38] : null,
          });
          const mark = plant.weed ? '!' : plant.immortal ? 'I' : mature ? '*' : '.';
          if (tileW >= 4) screen.drawOverlayText(rx + tileW - 2, ry, mark, plant.weed ? THEME.red :
            plant.immortal ? THEME.cyan : mature ? THEME.gold : THEME.textMuted);
        } else {
          const info = PLANT_SHORT[plant.key] || [plant.name.slice(0, 3), THEME.green];
          screen.drawText(rx, ry, info[0], mature ? info[1] : THEME.text, tileBg, mature ? ATTR_BOLD : 0, tileW - 1);
        }
      }

      if (unlocked) {
        screen.hits.add({
          x: rx,
          y: ry,
          w: tileW - 1,
          h: plotRowsPerTile,
          z: 22,
          id: `gardenTile-${px}-${py}`,
          onClick: ev => withGardenKeys(G, ev, () => {
            if (ev.ctrl && plant) M.harvestAll(plant, 1);
            else M.clickTile(px, py);
          }),
          tooltip: () => safeTooltip(() => M.tileTooltip(px, py)()),
        });
      }
    }
  }

  // Draw vertical divider + Seed Shelf on right
  if (seedW >= 10) {
    screen.drawVLine(seedX - 1, curY, bodyH, THEME.border, hex('#121e14'));
    screen.drawText(seedX, curY, M.seedSelected >= 0 ? 'Planting' : 'Seeds', THEME.gold, hex('#121e14'), ATTR_BOLD, seedW - 1);

    const listY = curY + 1;
    const listH = Math.max(1, bodyH - 1);
    const unlockedSeeds = M.plantsById.filter((p) => p.unlocked);
    const lockedCount = M.plantsById.filter((p) => !p.unlocked).length;
    const maxScroll = Math.max(0, unlockedSeeds.length - listH);
    state.scroll.gardenSeeds = Math.max(0, Math.min(state.scroll.gardenSeeds || 0, maxScroll));

    screen.hits.add({
      x: seedX,
      y: listY,
      w: seedW,
      h: listH,
      z: 19,
      id: 'gardenSeedScroll',
      onWheel: (dir) => {
        state.scroll.gardenSeeds = Math.max(0, Math.min(maxScroll, (state.scroll.gardenSeeds || 0) + dir * 2));
      },
    });

    const sw = unlockedSeeds.length > listH ? seedW - 1 : seedW;
    for (let i = 0; i < listH; i++) {
      const idx = (state.scroll.gardenSeeds || 0) + i;
      if (idx >= unlockedSeeds.length) {
        if (idx === unlockedSeeds.length && lockedCount > 0) {
          screen.drawText(seedX, listY + i, sw < 24 ? `${lockedCount} locked` : `(${lockedCount} undiscovered seeds)`, THEME.textDim, hex('#121e14'), 0, sw);
        }
        break;
      }
      const p = unlockedSeeds[idx];
      const ry = listY + i;
      const isSel = M.seedSelected === p.id;
      const canPlant = M.canPlant(p);
      const hover = mouse.y === ry && mouse.x >= seedX && mouse.x < seedX + sw;
      const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : (i % 2 === 0 ? hex('#17261a') : hex('#132116'));
      const info = PLANT_SHORT[p.key] || ['Plt', THEME.green];
      const costStr = fmt(runtime, M.getCost(p));
      screen.fillRect(seedX, ry, sw, 1, ' ', THEME.text, bg);
      const seedSp = sprites && sprites.getGardenPlant(p.icon, 0, 2, 1);
      if (seedSp) {
        screen.setCell(seedX, ry, isSel ? '>' : ' ', isSel ? THEME.gold : info[1], bg, isSel ? ATTR_BOLD : 0);
        blitHalfBlock(screen, seedSp, seedX + 1, ry, { fallbackBg: bg, brightness: canPlant ? (hover ? 1.2 : 1.0) : 0.45 });
        const nameX = seedX + 4;
        if (sw >= 26) {
          const cw = Math.min(11, costStr.length + 1);
          screen.drawText(nameX, ry, p.name, canPlant ? info[1] : THEME.textDim, bg, isSel ? ATTR_BOLD : 0, Math.max(4, sw - cw - 5));
          screen.drawRight(seedX + sw - cw, ry, cw, costStr, canPlant ? THEME.green : THEME.red, bg);
        } else {
          screen.drawText(nameX, ry, p.name, canPlant ? info[1] : THEME.textDim, bg, isSel ? ATTR_BOLD : 0, Math.max(4, sw - 4));
        }
      } else if (sw >= 24) {
        const cw = Math.min(11, costStr.length + 1);
        screen.drawText(seedX, ry, `${isSel ? '>' : ' '}o ${p.name}`, canPlant ? info[1] : THEME.textDim, bg, isSel ? ATTR_BOLD : 0, Math.max(6, sw - cw - 1));
        screen.drawRight(seedX + sw - cw, ry, cw, costStr, canPlant ? THEME.green : THEME.red, bg);
      } else {
        screen.drawText(seedX, ry, `${isSel ? '>' : ' '}o ${p.name}`, canPlant ? info[1] : THEME.textDim, bg, isSel ? ATTR_BOLD : 0, sw);
      }

      screen.hits.add({
        x: seedX,
        y: ry,
        w: sw,
        h: 1,
        z: 22,
        id: `gardenSeedBtn-${p.id}`,
        onClick: ev => withGardenKeys(G, ev, () => runtime.fireElementClick(`gardenSeed-${p.id}`)),
        tooltip: () => safeTooltip(() => M.seedTooltip(p.id)()),
      });
    }
    if (bodyH > 6 * plotRowsPerTile) {
      screen.drawText(x + 1, gridTop + 6 * plotRowsPerTile,
        gridW >= 38 ? '. Young * Mature ! Weed I Immortal' : gridW >= 32 ? '. Bud * Ripe ! Weed I Immortal' : '. Bud * Ripe', THEME.textMuted, null, 0, gridW - 2);
    }
    if (unlockedSeeds.length > listH) {
      screen.drawScrollbar(seedX + seedW - 1, listY, listH, state.scroll.gardenSeeds || 0, unlockedSeeds.length, listH);
    }
  }

  screen.popClip();
}

module.exports = { renderGarden };
