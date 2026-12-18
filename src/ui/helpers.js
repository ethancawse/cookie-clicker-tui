'use strict';

const { hex, THEME } = require('../tui/screen');
const { stripHtml } = require('../tui/richtext');

function fmt(runtime, val, floats = 0) {
  try {
    if (runtime && runtime.browser && typeof runtime.browser.context.Beautify === 'function') {
      return String(runtime.browser.context.Beautify(val, floats));
    }
  } catch {
    // fallback
  }
  return String(Math.floor(val || 0));
}

function fmtTime(runtime, frames) {
  try {
    if (runtime && runtime.Game && typeof runtime.Game.sayTime === 'function') {
      return stripHtml(runtime.Game.sayTime(frames, -1)) || '0s';
    }
  } catch {
    // fallback
  }
  const s = Math.max(0, Math.round((frames || 0) / 30));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}m ${rem}s`;
}

function fmtSeconds(sec) {
  const s = Math.max(0, Math.ceil(sec || 0));
  if (s < 60) return `${s}s`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m ${rem < 10 ? '0' : ''}${rem}s`;
}

function getLoc(runtime, key, params) {
  try {
    if (runtime && runtime.browser && typeof runtime.browser.context.loc === 'function') {
      return stripHtml(runtime.browser.context.loc(key, params));
    }
  } catch {
    // fallback
  }
  return String(key || '');
}

function safeTooltip(fn) {
  try {
    const html = typeof fn === 'function' ? fn() : fn;
    return String(html || '');
  } catch {
    return '';
  }
}

// Visual milk RGB colors for ALL Cookie Clicker milk ranks & selectable milks (exact Game.Milks[].pic keys!)
const MILK_COLORS = {
  'milkPlain.png':       hex('#e8e4dc'),
  'milkChocolate.png':   hex('#825031'),
  'milkRaspberry.png':   hex('#d15278'),
  'milkOrange.png':      hex('#eb8c38'),
  'milkCaramel.png':     hex('#c78136'),
  'milkBanana.png':      hex('#edda68'),
  'milkLime.png':        hex('#85d450'),
  'milkBlueberry.png':   hex('#5278cf'),
  'milkStrawberry.png':  hex('#eb80a3'),
  'milkVanilla.png':     hex('#f2e6c9'),
  'milkHoney.png':       hex('#e3a829'),
  'milkCoffee.png':      hex('#63412b'),
  'milkTea.png':         hex('#99b86c'),
  'milkCoconut.png':     hex('#eef0f2'),
  'milkCherry.png':      hex('#bd2a45'),
  'milkSpiced.png':      hex('#bd663a'),
  'milkMaple.png':       hex('#a35624'),
  'milkMint.png':        hex('#70e3ba'),
  'milkLicorice.png':    hex('#3b3645'),
  'milkRose.png':        hex('#e38eab'),
  'milkDragonfruit.png': hex('#db3d8c'),
  'milkMelon.png':       hex('#91d973'),
  'milkBlackcurrant.png':hex('#643080'),
  'milkPeach.png':       hex('#f2ad80'),
  'milkHazelnut.png':    hex('#9e6e44'),
  'milkSoy.png':         hex('#e3d9bc'),
  'milkZebra.png':       hex('#c8ccd4'),
  'milkStars.png':       hex('#3c2d8a'),
  'milkFire.png':        hex('#e85620'),
  'milkBlood.png':       hex('#ab1d1d'),
  'milkGold.png':        hex('#f2ca46'),
  'milkBlack.png':       hex('#21242e'),
  'milkGreenFire.png':   hex('#3ee064'),
  'milkBlueFire.png':    hex('#4ab8ff'),
};

function getMilkVisual(Game) {
  if (!Game || !Game.Milks) return { name: 'Plain milk', color: hex('#e8e4dc') };
  let milkObj = Game.Milks[Math.min(Math.floor(Game.milkProgress), Game.Milks.length - 1)] || Game.Milks[0];
  if (Game.milkType && Game.milkType !== 0 && Game.ascensionMode !== 1 && Game.AllMilks && Game.AllMilks[Game.milkType]) {
    milkObj = Game.AllMilks[Game.milkType];
  }
  const pic = (milkObj && milkObj.pic) || 'milkPlain.png';
  return {
    name: (milkObj && milkObj.name) || 'Plain milk',
    pic,
    color: MILK_COLORS[pic] || hex('#e8e4dc'),
  };
}

// Crisp short ASCII/Unicode glyphs for the 20 Cookie Clicker buildings
const BUILDING_BADGES = [
  { glyph: '>', color: hex('#d9e6f2') }, // Cursor
  { glyph: '♀', color: hex('#f0c8b0') }, // Grandma
  { glyph: '♣', color: hex('#6ee06e') }, // Farm
  { glyph: '^', color: hex('#a3b0bf') }, // Mine
  { glyph: 'F', color: hex('#d4a64a') }, // Factory
  { glyph: '$', color: hex('#62e685') }, // Bank
  { glyph: '♦', color: hex('#f2d06b') }, // Temple
  { glyph: '*', color: hex('#b37cff') }, // Wizard tower
  { glyph: '▲', color: hex('#ff8c5a') }, // Shipment
  { glyph: 'L', color: hex('#ffd55a') }, // Alchemy lab
  { glyph: 'o', color: hex('#d95cff') }, // Portal
  { glyph: 'T', color: hex('#66e0ff') }, // Time machine
  { glyph: 'A', color: hex('#ff6688') }, // Antimatter condenser
  { glyph: '+', color: hex('#9ef5ff') }, // Prism
  { glyph: '$', color: hex('#ffe066') }, // Chancemaker
  { glyph: '^', color: hex('#8ca8ff') }, // Fractal engine
  { glyph: 'J', color: hex('#f7df1e') }, // Javascript console
  { glyph: '∞', color: hex('#c280ff') }, // Idleverse
  { glyph: 'O', color: hex('#ff99b8') }, // Cortex baker
  { glyph: '☻', color: hex('#80ffd4') }, // You
];

function getBuildingBadge(id) {
  return BUILDING_BADGES[id] || { glyph: '■', color: THEME.text };
}

function getSugarLumpTypeName(type) {
  const names = ['Normal', 'Bifurcated', 'Golden', 'Meaty', 'Caramelized'];
  return names[type] || 'Normal';
}

function getSugarLumpColor(type) {
  const colors = [THEME.lump, hex('#ffe5a3'), THEME.gold, hex('#d96859'), hex('#e69b45')];
  return colors[type] || THEME.lump;
}

// Authentic Cookie Clicker vertical-striped wallpaper palettes matching Game.AllBGs & Grandmapocalypse!
const BG_PALETTES = {
  bgBlue:       { base: hex('#163759'), stripe: hex('#1d4873'), vignette: hex('#081321'), ray: hex('#68b8ff') },
  bgRed:        { base: hex('#591717'), stripe: hex('#732020'), vignette: hex('#210707'), ray: hex('#ff8a6b') },
  bgWhite:      { base: hex('#8a8e94'), stripe: hex('#9fa4ab'), vignette: hex('#3b4047'), ray: hex('#ffffff') },
  bgBlack:      { base: hex('#121418'), stripe: hex('#1c2026'), vignette: hex('#050608'), ray: hex('#7b8a9e') },
  bgGold:       { base: hex('#6e5318'), stripe: hex('#8c6b23'), vignette: hex('#2b1e07'), ray: hex('#ffe47a') },
  bgSilver:     { base: hex('#4f5761'), stripe: hex('#636d78'), vignette: hex('#1e2329'), ray: hex('#d9e4f0') },
  bgCandy:      { base: hex('#6b294c'), stripe: hex('#8c3863'), vignette: hex('#2b0d1d'), ray: hex('#ff99cc') },
  bgChoco:      { base: hex('#4a2d1b'), stripe: hex('#5e3b24'), vignette: hex('#1c0f08'), ray: hex('#e6a873') },
  bgChocoDark:  { base: hex('#29180f'), stripe: hex('#382216'), vignette: hex('#0f0804'), ray: hex('#b87c52') },
  bgMint:       { base: hex('#1c5948'), stripe: hex('#26735d'), vignette: hex('#0a241c'), ray: hex('#80ffda') },
  bgPink:       { base: hex('#6e2c4e'), stripe: hex('#8c3a65'), vignette: hex('#2b0f1e'), ray: hex('#ffa6d2') },
  bgPurple:     { base: hex('#3c1f63'), stripe: hex('#4f2b80'), vignette: hex('#160a26'), ray: hex('#c799ff') },
  bgSky:        { base: hex('#245c8a'), stripe: hex('#3073ab'), vignette: hex('#0c2438'), ray: hex('#a6e4ff') },
  bgSnowy:      { base: hex('#2c4d69'), stripe: hex('#3a6487'), vignette: hex('#10202e'), ray: hex('#d6f2ff') },
  bgStars:      { base: hex('#0f1633'), stripe: hex('#18224d'), vignette: hex('#050714'), ray: hex('#85b6ff') },
  bgSpectrum:   { base: hex('#332b5c'), stripe: hex('#4a3c7d'), vignette: hex('#141029'), ray: hex('#ffe07a') },
  bgMoney:      { base: hex('#1e4d29'), stripe: hex('#286636'), vignette: hex('#0a1f0f'), ray: hex('#8cff9c') },
  bgCoarse:     { base: hex('#473b30'), stripe: hex('#594b3d'), vignette: hex('#1c1611'), ray: hex('#d9c2a3') },
  bgFoil:       { base: hex('#4a4f59'), stripe: hex('#616875'), vignette: hex('#1a1d24'), ray: hex('#e0ecff') },
  bgPaint:      { base: hex('#334766'), stripe: hex('#466087'), vignette: hex('#121b29'), ray: hex('#ffcf80') },
  bgYellowBlue: { base: hex('#21456b'), stripe: hex('#6b5e21'), vignette: hex('#0c1b2b'), ray: hex('#ffe873') },
  bgBW:         { base: hex('#2e2e2e'), stripe: hex('#454545'), vignette: hex('#0e0e0e'), ray: hex('#cccccc') },
  grandmas1:    { base: hex('#3d1c24'), stripe: hex('#4f2530'), vignette: hex('#17090d'), ray: hex('#d96b7a') },
  grandmas2:    { base: hex('#4d161b'), stripe: hex('#631c23'), vignette: hex('#1f0709'), ray: hex('#e85454') },
  grandmas3:    { base: hex('#5e0f12'), stripe: hex('#781418'), vignette: hex('#260405'), ray: hex('#ff3d3d') },
};

function getBackgroundTheme(Game) {
  if (!Game) return BG_PALETTES.bgBlue;
  let pic = 'bgBlue';
  if (Game.bgType && Game.bgType !== 0 && Game.ascensionMode !== 1 && Game.BGsByChoice && Game.BGsByChoice[Game.bgType]) {
    pic = Game.BGsByChoice[Game.bgType].pic || 'bgBlue';
  } else if (!Game.prefs.notScary && Game.elderWrath >= 3) {
    pic = 'grandmas3';
  } else if (!Game.prefs.notScary && Game.elderWrath === 2) {
    pic = 'grandmas2';
  } else if (!Game.prefs.notScary && Game.elderWrath === 1) {
    pic = 'grandmas1';
  } else if (Game.season === 'fools') {
    pic = 'bgMoney';
  }
  return { ...(BG_PALETTES[pic] || BG_PALETTES.bgBlue), pic };
}

function buildingName(G, obj) {
  return G.season === 'fools' ? (G.foolObjects[obj.name] || G.foolObjects.Unknown).name : obj.dname || obj.name;
}

function buildingTooltip(obj) {
  // In headless mode the DOM's locked flag can lag a store refresh.
  // The caller already established visibility. Only override the receiver
  // for this query, without touching any live building or save state.
  return safeTooltip(() => obj.locked
    ? obj.tooltip.call(Object.create(obj, { locked: { value: 0 } }))
    : obj.tooltip());
}

module.exports = {
  fmt,
  fmtTime,
  fmtSeconds,
  getLoc,
  safeTooltip,
  MILK_COLORS,
  getMilkVisual,
  getBuildingBadge,
  getSugarLumpTypeName,
  getSugarLumpColor,
  getBackgroundTheme,
  buildingName,
  buildingTooltip,
};
