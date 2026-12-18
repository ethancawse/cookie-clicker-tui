'use strict';

/**
 * Full Ascension / Prestige Screen (1:1 with Cookie Clicker's #ascend):
 * - Starfield backdrop + Constellation Tree Map using exact (posX, posY) & parent links
 * - Mouse drag-to-pan, scroll wheel / button zoom, keyboard pan, Refocus
 * - Toggleable List View (Available / Owned / All) for rapid heavenly upgrade shopping
 * - Clickable Permanent Upgrade Slots I-V (opens real Game.AssignPermanentSlot prompt!)
 * - Clickable Challenge Mode picker (Standard vs Born Again)
 * - Clickable Reincarnate button
 */

const { button } = require('./menu-style');
const {
  THEME,
  hex,
  lerpColor,
  ATTR_BOLD,
  ATTR_DIM,
  truncateText,
} = require('../tui/screen');
const { blitHalfBlock } = require('../tui/sprites');
const { fmt, safeTooltip } = require('./helpers');

function drawLineBresenham(screen, x0, y0, x1, y1, color) {
  let dx = Math.abs(x1 - x0);
  let dy = Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let err = dx - dy;
  let cx = x0;
  let cy = y0;
  let steps = 0;
  while (steps++ < 300) {
    const ch = dx > dy * 2 ? '─' : dy > dx * 2 ? '│' : (sx === sy ? '\\' : '/');
    screen.setCell(cx, cy, ch, color, screen.getBg(cx, cy));
    if (cx === x1 && cy === y1) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; cx += sx; }
    if (e2 < dx) { err += dx; cy += sy; }
  }
}

function getHeavenlyUpgrades(G) {
  return (G.PrestigeUpgrades || Object.values(G.UpgradesById).filter((u) => u.pool === 'prestige'))
    .filter((u) => u && (!u.showIf || u.showIf()));
}

function clickHeavenlyUpgrade(G, u) {
  // Exact Cookie Clicker behavior:
  // If already bought and has a special clickFunction (e.g. Permanent Upgrade Slot I-V), invoke it!
  if (u.bought) {
    if (typeof u.clickFunction === 'function') {
      u.clickFunction();
    } else if (u.name && u.name.startsWith('Permanent upgrade slot')) {
      const idx = ['I', 'II', 'III', 'IV', 'V'].indexOf(u.name.split(' ').pop());
      if (idx >= 0 && typeof G.AssignPermanentSlot === 'function') {
        G.AssignPermanentSlot(idx);
      }
    }
    return;
  }
  if (u.canBePurchased && u.canBuy()) {
    u.buy();
  }
}

function renderAscensionScreen(screen, state) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const w = screen.width;
  const h = screen.height;

  // Deep cosmic nebula sky gradient + twinkling multi-color starfield!
  const skyEdge = hex('#040610');
  const skyCore = hex('#0e1a36');
  const skyNebula = hex('#1f1238');
  for (let row = 0; row < h; row++) {
    const ny = (row / Math.max(1, h - 1)) * 2 - 1;
    for (let col = 0; col < w; col++) {
      const nx = (col / Math.max(1, w - 1)) * 2 - 1;
      const r2 = nx * nx + ny * ny;
      const coreMix = Math.max(0, 1 - Math.sqrt(r2));
      let bg = lerpColor(skyEdge, skyCore, coreMix * 0.85);
      const neb = Math.sin(nx * 2.3 + ny * 1.7) * 0.5 + 0.5;
      if (neb > 0.62) bg = lerpColor(bg, skyNebula, (neb - 0.62) * 0.75);
      screen.setCell(col, row, ' ', THEME.text, bg, 0);
    }
  }

  const starColors = [hex('#7ea8e0'), hex('#ffdca3'), hex('#c299ff'), hex('#8ce6ff')];
  for (let i = 0; i < Math.floor((w * h) / 38); i++) {
    const sx = (i * 73 + 17) % w;
    const sy = (i * 37 + 11) % h;
    const twinkle = ((Date.now() / 550 + i) % 5) < 1;
    screen.setCell(sx, sy, twinkle ? '*' : '·', twinkle ? starColors[i % starColors.length] : hex('#2c3e5e'), screen.getBg(sx, sy));
  }

  // Real `brokenCookie.png` shatter animation during AscendTimer!
  if (G.AscendTimer > 0 && !G.OnAscend) {
    const pct = Math.min(1, G.AscendTimer / Math.max(1, G.AscendDuration));
    const frame = Math.min(9, Math.floor(pct * 10));
    const spH = Math.min(14, Math.max(6, Math.floor(h * 0.45)));
    const spW = spH * 2;
    const sp = sprites && sprites.getBrokenCookieFrame(frame, spW, spH);
    if (sp) {
      blitHalfBlock(screen, sp, Math.floor((w - spW) / 2), Math.floor((h - spH) / 2) - 2, {
        brightness: 1.0 + pct * 0.45,
      });
    }
    screen.drawCentered(0, Math.min(h - 3, Math.floor((h + spH) / 2)), w, '* ASCENDING TO THE HEAVENS *', THEME.heavenly, null, ATTR_BOLD);
    screen.drawProgressBar(Math.floor(w * 0.25), Math.min(h - 2, Math.floor((h + spH) / 2) + 1), Math.floor(w * 0.5), pct, THEME.heavenly, hex('#0a1224'), `${Math.round(pct * 100)}%`);
    return;
  }

  const allHeavenly = getHeavenlyUpgrades(G);
  const ownedCount = allHeavenly.filter((u) => u.bought).length;

  // 1. Top HUD Bar
  screen.fillRect(0, 0, w, 2, ' ', THEME.text, hex('#0c1529'));
  const prestTxt = `♦ Prestige: ${fmt(runtime, G.prestige)} (+${fmt(runtime, G.prestige)}% CpS)   ♦ Heavenly Chips: ${fmt(runtime, G.heavenlyChips)}   * ${ownedCount}/${allHeavenly.length}`;
  screen.drawText(2, 0, prestTxt, THEME.heavenly, hex('#0c1529'), ATTR_BOLD, w - 4);

  // Row 2: Controls Bar
  let bx = 2;
  const mapMode = state.ascendView !== 'list';
  const modeLabel = w < 96 ? (mapMode ? 'Map' : 'List') : mapMode ? 'View: Constellation' : 'View: List';
  button(screen, state, bx, 1, modeLabel.length + 2, modeLabel, {
    id: 'ascendToggleView',
    z: 55,
    active: true,
    hover: mouse.y === 1 && mouse.x >= bx && mouse.x < bx + modeLabel.length + 2,
    fg: THEME.gold,
    onClick: () => { state.ascendView = mapMode ? 'list' : 'map'; },
  });
  bx += modeLabel.length + 3;

  if (mapMode) {
    button(screen, state, bx, 1, 9, 'Refocus', {
      id: 'ascendRefocus',
      z: 55,
      hover: mouse.y === 1 && mouse.x >= bx && mouse.x < bx + 9,
      fg: THEME.cyan,
      onClick: () => {
        state.ascendCam.x = 0;
        state.ascendCam.y = 0;
        state.ascendCam.zoom = 1;
      },
    });
    bx += 10;

    button(screen, state, bx, 1, 4, ' - ', {
      id: 'ascendZoomOut',
      z: 55,
      hover: mouse.y === 1 && mouse.x >= bx && mouse.x < bx + 4,
      onClick: () => { state.ascendCam.zoom = Math.max(0.35, state.ascendCam.zoom * 0.8); },
    });
    bx += 4;
    button(screen, state, bx, 1, 4, ' + ', {
      id: 'ascendZoomIn',
      z: 55,
      hover: mouse.y === 1 && mouse.x >= bx && mouse.x < bx + 4,
      onClick: () => { state.ascendCam.zoom = Math.min(2.5, state.ascendCam.zoom * 1.25); },
    });
    bx += 5;
  }

  // Right side: [Challenge Mode] + [REINCARNATE]
  const reinLabel = ' * REINCARNATE * ';
  const reinW = reinLabel.length + 2;
  const reinX = w - reinW - 1;
  button(screen, state, reinX, 1, reinW, reinLabel, {
    id: 'ascendReincarnate',
    z: 55,
    hover: mouse.y === 1 && mouse.x >= reinX && mouse.x < reinX + reinW,
    fg: THEME.bgAscend,
    bg: mouse.y === 1 && mouse.x >= reinX && mouse.x < reinX + reinW ? THEME.textBright : THEME.heavenly,
    onClick: () => G.Reincarnate(),
    tooltip: () => `<div class="name">Reincarnate</div><div class="line"></div>Return to the mortal world with all your new Heavenly Upgrades!`,
  });

  const curMode = G.ascensionModes[G.nextAscensionMode] || { name: 'Standard' };
  const chLabel = `Mode: ${curMode.name}`;
  const chW = chLabel.length + 2;
  const chX = reinX - chW - 2;
  if (chX > bx) {
    button(screen, state, chX, 1, chW, chLabel, {
      id: 'ascendChallengeMode',
      z: 55,
      hover: mouse.y === 1 && mouse.x >= chX && mouse.x < chX + chW,
      fg: G.nextAscensionMode === 1 ? THEME.amber : THEME.text,
      onClick: () => G.PickAscensionMode(),
      tooltip: () => `<div class="name">Challenge Mode: ${curMode.name}</div><div class="line"></div>${curMode.desc || ''}<br><small>Click to switch between Standard and Born Again.</small>`,
    });
  }

  screen.drawHLine(0, 2, w, THEME.borderBright, THEME.bgAscend);

  const area = { x: 0, y: 3, w, h: Math.max(4, h - 4) };
  if (mapMode) {
    renderConstellationMap(screen, state, allHeavenly, area);
  } else {
    renderHeavenlyList(screen, state, allHeavenly, area);
  }

  // Bottom Hint Bar
  screen.fillRect(0, h - 1, w, 1, ' ', THEME.textMuted, hex('#0a1120'));
  const footer = mapMode
    ? 'Drag mouse or use Arrow/WASD keys to pan · Wheel or +/- to zoom · Click stars to buy Heavenly Upgrades (click owned Perm Slots to assign!)'
    : 'Scroll wheel to browse · Click any affordable Heavenly Upgrade to purchase (click owned Permanent Upgrade Slots to assign!)';
  screen.drawCentered(1, h - 1, w - 2, footer, THEME.textMuted, hex('#0a1120'));
}

function renderConstellationMap(screen, state, upgrades, area) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = area;
  const cam = state.ascendCam;

  // Register background pan/zoom hit region
  screen.hits.add({
    x,
    y,
    w,
    h,
    z: 45,
    id: 'ascendCanvasPan',
    onWheel: (dir, ev) => {
      const old = cam.zoom;
      cam.zoom = Math.max(0.35, Math.min(2.5, old * (dir < 0 ? 1.18 : 1 / 1.18)));
      if (ev) {
        cam.x += (ev.x - x - w / 2) * (1 / old - 1 / cam.zoom) / 0.085;
        cam.y += (ev.y - y - h / 2) * (1 / old - 1 / cam.zoom) / 0.044;
      }
    },
  });

  screen.pushClip(x, y, w, h);

  // World -> Screen mapping (Cookie Clicker coordinates span roughly -1200..1200)
  const scaleX = 0.085 * cam.zoom;
  const scaleY = 0.044 * cam.zoom;
  const toScreen = (wx, wy) => ({
    sx: Math.round(x + w / 2 + (wx - cam.x) * scaleX),
    sy: Math.round(y + h / 2 + (wy - cam.y) * scaleY),
  });

  // 1. Draw parent-child prerequisite lines first
  for (const u of upgrades) {
    if (!u.parents || !u.parents.length) continue;
    const p1 = toScreen(u.posX || 0, u.posY || 0);
    for (const parent of u.parents) {
      if (!parent || parent === -1) continue;
      const p2 = toScreen(parent.posX || 0, parent.posY || 0);
      if (
        (p1.sx < x - 20 && p2.sx < x - 20) ||
        (p1.sx > x + w + 20 && p2.sx > x + w + 20) ||
        (p1.sy < y - 10 && p2.sy < y - 10) ||
        (p1.sy > y + h + 10 && p2.sy > y + h + 10)
      ) {
        continue;
      }
      const lineCol = u.bought && parent.bought
        ? hex('#8c7028')
        : parent.bought
        ? u.canBePurchased ? lerpColor(0x397494, 0xffec99, 0.52 + Math.sin(G.T * 0.1) * 0.32) : 0x2f6482
        : hex('#1a2436');
      if (screen.pixels) {
        screen.pixels.line(screen, p1.sx, p1.sy, p2.sx, p2.sy, lineCol,
          parent.bought && u.canBePurchased && !u.bought);
      } else {
        drawLineBresenham(screen, p1.sx, p1.sy, p2.sx, p2.sy, lineCol);
      }
    }
  }

  // 2. Draw heavenly upgrade star nodes (with real icons.png mini-emblems on zoomed/owned/available!)
  const { sprites } = state;
  for (const u of upgrades) {
    const { sx, sy } = toScreen(u.posX || 0, u.posY || 0);
    if (sx < x + 1 || sx >= x + w - 2 || sy < y || sy >= y + h) continue;

    const avail = !!u.canBePurchased;
    const canAfford = avail && u.canBuy();
    const large = (u.bought || avail) && cam.zoom >= 0.85 && sy > y;
    const iw = large ? 4 : 2, ih = large ? 2 : 1;
    const nx = sx - iw / 2 - 1, ny = sy - ih + 1;
    const hover = !mouse.panning && mouse.y >= ny && mouse.y <= sy &&
      mouse.x >= nx && mouse.x < nx + iw + 2;

    let glyph = '·';
    let fg = hex('#3b4a61');
    let bg = screen.getBg(sx, sy);

    if (u.bought) {
      glyph = '*';
      fg = THEME.gold;
      bg = hover ? hex('#544012') : hex('#33260b');
    } else if (canAfford) {
      glyph = '♦';
      fg = THEME.heavenly;
      bg = hover ? hex('#1e5273') : hex('#12364f');
    } else if (avail) {
      glyph = '○';
      fg = hex('#6e9bc2');
      bg = hover ? hex('#213652') : hex('#101d30');
    } else if (hover) {
      bg = hex('#1d2738');
      fg = THEME.textMuted;
    }

    const icon = typeof u.iconFunction === 'function' ? u.iconFunction() : u.icon;
    if ((u.bought || avail) && icon) {
      const edge = hover ? THEME.textBright : fg;
      screen.fillRect(nx, ny, iw + 2, ih, ' ', fg, bg);
      screen.drawVLine(nx, ny, ih, edge, bg, '│');
      screen.drawVLine(nx + iw + 1, ny, ih, edge, bg, '│');
      blitHalfBlock(screen, sprites.getIcon(icon, iw, ih), nx + 1, ny,
        { fallbackBg: bg, brightness: hover ? 1.35 : u.bought || canAfford ? 1.05 : 0.55 });
    } else {
      if (hover) screen.drawPlate(sx-1,sy,3,bg);
      screen.drawOverlayText(sx,sy,glyph,fg);
    }

    // Show short name label next to zoomed-in / hovered / root nodes
    if (hover || cam.zoom >= 2 || u.name === 'Legacy') {
      const label = truncateText(u.dname || u.name, 18);
      if (sx + 3 + label.length < x + w) {
        screen.drawOverlayText(sx + 3, sy, label, hover ? THEME.textBright : fg, 18);
      }
    }

    screen.hits.add({
      x: nx,
      y: ny,
      w: iw + 2,
      h: ih,
      z: 52,
      id: `heavenlyNode-${u.id}`,
      onClick: () => clickHeavenlyUpgrade(G, u),
      tooltip: () => safeTooltip(() => G.crateTooltip(u, 'ascend')),
    });
  }

  screen.popClip();
}

function renderHeavenlyList(screen, state, upgrades, area) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = area;

  // Filter row
  const curFilter = state.ascendListFilter || 'available';
  let fx = x + 2;
  const filters = [
    { id: 'available', label: 'Available' },
    { id: 'owned', label: 'Owned' },
    { id: 'all', label: 'All Heavenly Upgrades' },
  ];
  screen.fillRect(x, y, w, 1, ' ', THEME.text, hex('#0d1629'));
  for (const f of filters) {
    const bw = f.label.length + 2;
    button(screen, state, fx, y, bw, f.label, {
      id: `ascListFilter-${f.id}`,
      z: 54,
      active: curFilter === f.id,
      hover: mouse.y === y && mouse.x >= fx && mouse.x < fx + bw,
      onClick: () => { state.ascendListFilter = f.id; state.scroll.ascendList = 0; },
    });
    fx += bw + 1;
  }

  let list = upgrades.slice();
  if (curFilter === 'available') list = list.filter((u) => !u.bought && u.canBePurchased);
  else if (curFilter === 'owned') list = list.filter((u) => u.bought);
  list.sort((a, b) => (a.getPrice() || 0) - (b.getPrice() || 0));

  const listY = y + 1;
  const listH = Math.max(1, h - 1);
  const maxScroll = Math.max(0, list.length - listH);
  state.scroll.ascendList = Math.max(0, Math.min(state.scroll.ascendList || 0, maxScroll));

  screen.hits.add({
    x,
    y: listY,
    w,
    h: listH,
    z: 46,
    id: 'ascendListScroll',
    onWheel: (dir) => {
      state.scroll.ascendList = Math.max(0, Math.min(maxScroll, (state.scroll.ascendList || 0) + dir * 2));
    },
  });

  if (list.length === 0) {
    screen.drawCentered(x, listY + Math.floor(listH / 2), w, 'No heavenly upgrades in this category.', THEME.textMuted, THEME.bgAscend);
    return;
  }

  const listW = list.length > listH ? w - 3 : w - 2;
  for (let i = 0; i < listH; i++) {
    const idx = (state.scroll.ascendList || 0) + i;
    if (idx >= list.length) break;
    const u = list[idx];
    const ry = listY + i;
    const hover = mouse.y === ry && mouse.x >= x + 1 && mouse.x < x + 1 + listW;
    const canBuy = !u.bought && u.canBePurchased && u.canBuy();
    const bg = hover ? THEME.bgHover : u.bought ? hex('#24200e') : canBuy ? hex('#102838') : hex('#0b1222');

    screen.fillRect(x + 1, ry, listW, 1, ' ', THEME.text, bg);
    const badge = u.bought ? '*' : canBuy ? '♦' : u.canBePurchased ? '○' : 'x';
    const fg = u.bought ? THEME.gold : canBuy ? THEME.heavenly : u.canBePurchased ? THEME.text : THEME.textDim;
    const priceStr = u.bought ? (u.name.startsWith('Permanent upgrade slot') ? 'OWNED (Click to set)' : 'OWNED') : `${fmt(runtime, u.getPrice())} HC`;

    screen.drawText(x + 2, ry, `${badge} ${u.dname || u.name}`, fg, bg, u.bought || canBuy ? ATTR_BOLD : 0, Math.max(10, listW - priceStr.length - 4));
    screen.drawRight(x + 1, ry, listW - 1, priceStr, u.bought ? THEME.gold : canBuy ? THEME.green : THEME.red, bg);

    screen.hits.add({
      x: x + 1,
      y: ry,
      w: listW,
      h: 1,
      z: 52,
      id: `ascListItem-${u.id}`,
      onClick: () => clickHeavenlyUpgrade(G, u),
      tooltip: () => safeTooltip(() => G.crateTooltip(u, 'ascend')),
    });
  }

  if (list.length > listH) {
    screen.drawScrollbar(x + w - 1, listY, listH, state.scroll.ascendList || 0, list.length, listH);
  }
}

module.exports = { renderAscensionScreen };
