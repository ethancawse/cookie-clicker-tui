'use strict';

/**
 * Middle Panel Renderer (1:1 Cookie Clicker Layout & Aesthetic):
 * - Iconic 2x2 Flanked Header: [Options]/[Stats] on left, full-height centered News Ticker in middle,
 *   [Info]/[Legacy] + glowing Ascension Meter on right
 * - Carved wooden horizontal divider bars between scenic building rows
 * - Real Scenic Building Diorama Strips: tiles each building's genuine `*Background.png` and populates
 *   it with real decoded sprites (including specialty grandmas!) packed by owned count
 * - Inline Minigames (1:1 with #rowSpecial): `View Garden / Stock Market / Pantheon / Grimoire` ONLY
 *   appears on that building's own row once Lv.1+ is unlocked, expanding directly beneath its diorama!
 * - Complete Options menu (SFX + Music Volume sliders, Save & Quit, Selectors, Gifts, all toggles)
 * - Complete 1:1 Stats menu (General + Special + Prestige + Visual Milk/Santa/Dragon strips + Crate Grids + Inspector)
 * - Complete Info / Version History + Forgotten Madeleine
 */

const {
  THEME,
  hex,
  lerpColor,
  ATTR_BOLD,
  ATTR_DIM,
  ATTR_ITALIC,
  truncateText,
  stringDisplayWidth,
} = require('../tui/screen');
const { MENU, over, button, banner, section, tabs, switchRow, volumeRow, caption, plaque, panel, divider, crate, socket } = require('./menu-style');
const { blitHalfBlock } = require('../tui/sprites');
const { fmt, fmtTime, safeTooltip, buildingTooltip, MILK_COLORS, getMilkVisual } = require('./helpers');
const { stripHtml, parseRichHtml, drawRichLines } = require('../tui/richtext');

function getPendingPrestige(G) {
  const ascendNowToOwn = Math.floor(G.HowMuchPrestige(G.cookiesReset + G.cookiesEarned));
  const ascendNowToGet = Math.max(0, ascendNowToOwn - Math.floor(G.HowMuchPrestige(G.cookiesReset)));
  const nextChipCookies = G.HowManyCookiesReset(ascendNowToOwn + 1) - (G.cookiesEarned + G.cookiesReset);
  const prevChipCookies = G.HowManyCookiesReset(ascendNowToOwn);
  const nextTotal = G.HowManyCookiesReset(ascendNowToOwn + 1);
  const span = Math.max(1, nextTotal - prevChipCookies);
  const progress = Math.max(0, Math.min(1, (G.cookiesEarned + G.cookiesReset - prevChipCookies) / span));
  return { ascendNowToOwn, ascendNowToGet, nextChipCookies, progress };
}

function wrapTextLines(str, maxW, maxLines) {
  const words = String(str || '').split(/\s+/).filter(Boolean);
  const lines = [];
  let cur = '';
  for (const word of words) {
    if (!cur) {
      cur = word;
    } else if (stringDisplayWidth(cur) + 1 + stringDisplayWidth(word) <= maxW) {
      cur += ' ' + word;
    } else {
      lines.push(cur);
      cur = word;
      if (lines.length >= maxLines) break;
    }
  }
  if (cur && lines.length < maxLines) lines.push(cur);
  if (lines.length === maxLines && words.length > 0) {
    lines[maxLines - 1] = truncateText(lines[maxLines - 1], maxW);
  }
  return lines;
}

function lumpFrames(G, now = Date.now()) {
  const progress = Math.min(6, 7 * (now - G.lumpT) / G.lumpOverripeAge);
  if (progress < 0) return { base: [17, 5], next: [17, 5], alpha: 0 };
  const phase = Math.floor(progress);
  const icon = i => {
    const type = G.lumpCurrentType;
    const revealed = i >= (type === 1 ? 6 : 4);
    return [23 + i, revealed ? [14, 15, 16, 17, 27][type] : 14];
  };
  return { base: icon(Math.min(phase, 5)), next: icon(Math.min(6, phase + 1)),
    alpha: phase === 6 ? 1 : progress - phase };
}

function drawWoodPlaqueButton(screen, x, y, w, h, label, opts = {}) {
  const { id, z = 18, hover = false, active = false, fg = null, onClick, tooltip } = opts;
  const bg = active ? hex('#4a3119') : hover ? hex('#3b2715') : hex('#1f1610');
  const borderFg = active ? THEME.gold : hover ? hex('#b8894a') : hex('#5c3e24');
  const textFg = fg || (active ? THEME.gold : hover ? THEME.textBright : hex('#d9ccb8'));

  screen.fillRect(x, y, w, h, ' ', textFg, bg);
  screen.fillRect(x, y, w, 1, ' ', textFg, lerpColor(bg, borderFg, 0.22));
  screen.drawHLine(x+1,y+1,w-2,borderFg,bg);
  screen.drawCentered(x, y, w, label, textFg, null, ATTR_BOLD);
  if (screen.pixels) {
    plaque(screen,x,y,w,h,active ? 0x804215 : hover ? 0x703d1b : 0x472615,
      active ? 0xf4c371 : hover ? 0xe2ac62 : 0x996033);
    caption(screen,x,y+0.5,w,label,active ? MENU.gold : hover ? 0xffffff : MENU.ink,w >= 9 ? 1.13 : 1);
  }
  screen.hits.add({ x, y, w, h, z, id, onClick, tooltip });
}

function renderMiddlePanel(screen, state, rect, renderMinigame) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;

  const midBg = hex('#0e0b09');
  screen.fillRect(x, y, w, h, ' ', THEME.text, midBg);
  screen.pushClip(x, y, w, h);

  let curY = y;

  // ============================================================================
  // 1. ICONIC 2x2 FLANKED COOKIE CLICKER HEADER (Options/Stats | Full-Height Ticker | Info/Legacy)
  // ============================================================================
  const headerH = 4;
  const sideW = Math.max(w < 34 ? 7 : 9, Math.min(12, Math.floor(w * 0.21)));
  const tickX = x + sideW + 1;
  const tickW = w - sideW * 2 - 2;
  const rightX = tickX + tickW + 1;
  const prest = getPendingPrestige(G);

  const hdrBg = hex('#14100d');
  screen.fillRect(x, curY, w, headerH, ' ', THEME.text, hdrBg);

  // Left cluster: [Options] (top 2 rows), [Stats] (bottom 2 rows)
  drawWoodPlaqueButton(screen, x, curY, sideW, 2, 'Options', {
    id: 'navPrefs',
    active: G.onMenu === 'prefs',
    hover: mouse.x >= x && mouse.x < x + sideW && mouse.y >= curY && mouse.y < curY + 2,
    onClick: () => G.ShowMenu('prefs'),
  });
  drawWoodPlaqueButton(screen, x, curY + 2, sideW, 2, 'Stats', {
    id: 'navStats',
    active: G.onMenu === 'stats',
    hover: mouse.x >= x && mouse.x < x + sideW && mouse.y >= curY + 2 && mouse.y < curY + 4,
    onClick: () => G.ShowMenu('stats'),
  });

  // Right cluster: [Info] (top 2 rows), [Legacy +N] (bottom 2 rows + glowing meter!)
  drawWoodPlaqueButton(screen, rightX, curY, sideW, 2, 'Info', {
    id: 'navLog',
    active: G.onMenu === 'log',
    hover: mouse.x >= rightX && mouse.x < rightX + sideW && mouse.y >= curY && mouse.y < curY + 2,
    onClick: () => G.ShowMenu('log'),
  });

  // Legacy button (bottom-right) + thin glowing Ascension meter bar along its bottom edge (1:1 with #legacyButton & #ascendMeterContainer!)
  const legHover = mouse.x >= rightX && mouse.x < rightX + sideW && mouse.y >= curY + 2 && mouse.y < curY + 4;
  const legBg = legHover ? hex('#3b2715') : hex('#1f1610');
  const legBorder = legHover ? hex('#b8894a') : hex('#5c3e24');
  screen.fillRect(rightX, curY + 2, sideW, 2, ' ', THEME.textBright, legBg);
  screen.fillRect(rightX,curY+2,sideW,1,' ',THEME.gold,lerpColor(legBg,legBorder,0.22));
  screen.drawCentered(rightX, curY + 2, sideW, 'Legacy', prest.ascendNowToGet > 0 ? THEME.heavenly : (legHover ? THEME.textBright : hex('#d9ccb8')), null, ATTR_BOLD);

  // Sleek thin glowing blue progress bar along bottom of Legacy (NO "0%" text stamped over it — 1:1!)
  const meterFilled = Math.round(prest.progress * sideW);
  for (let i = 0; i < sideW; i++) {
    const isFull = i < meterFilled;
    screen.setCell(
      rightX + i,
      curY + 3,
      '▄',
      isFull ? hex('#5cd6ff') : hex('#132233'),
      legBg,
      0
    );
  }
  if (screen.pixels) {
    plaque(screen,rightX,curY+2,sideW,2,legHover?0x795027:0x472615,legHover?0xe3ad65:0x996033,prest.progress);
    caption(screen,rightX,curY+2.23,sideW,'Legacy',prest.ascendNowToGet>0 ? THEME.heavenly : MENU.ink,sideW>=9?1.13:1);
  }
  screen.hits.add({
    x: rightX,
    y: curY + 2,
    w: sideW,
    h: 2,
    z: 18,
    id: 'navLegacy',
    onClick: () => G.Ascend(),
    tooltip: () => {
      const html = safeTooltip(() => (G.ascendTooltip ? G.ascendTooltip() : ''));
      if (html) return html;
      return `<div class="name">Legacy / Ascend</div><div class="line"></div>Prestige level: <b>${fmt(runtime, G.prestige)}</b><br>Ascending now grants: <b>+${fmt(runtime, prest.ascendNowToGet)}</b> heavenly chips.<br>Next chip in: <b>${fmt(runtime, Math.max(0, prest.nextChipCookies))}</b> cookies.`;
    },
  });

  // Vertical trim lines flanking the News Ticker
  screen.drawVLine(x + sideW, curY, headerH, hex('#4f351e'), hdrBg, '│');
  screen.drawVLine(rightX - 1, curY, headerH, hex('#4f351e'), hdrBg, '│');

  // Center News Ticker (full 4-row height, 1:1 with real Cookie Clicker!)
  const isFortune = !!(G.TickerEffect && G.TickerEffect.type === 'fortune');
  const tickerText = stripHtml(G.Ticker || 'You feel like making cookies. But nobody wants to eat your cookies.').replace(/\s+/g, ' ').trim();
  const tickerHover = mouse.x >= tickX && mouse.x < tickX + tickW && mouse.y >= curY && mouse.y < curY + headerH;
  const tickBg = isFortune
    ? (tickerHover ? hex('#1c5927') : hex('#103818'))
    : (tickerHover ? hex('#211b15') : hex('#120e0b'));
  const tickFg = isFortune ? THEME.fortune : hex('#e6dcc8');

  screen.fillRect(tickX, curY, tickW, headerH, ' ', tickFg, tickBg);
  panel(screen,tickX-1,curY,tickW+2,headerH,isFortune ? tickBg : tickerHover ? 0x423023 : 0x291e16,
    isFortune ? 0x8cce56 : 0x80532d);
  const dispText = isFortune ? `* FORTUNE: ${tickerText} *` : tickerText;
  const hasTickerFooter = prest.ascendNowToGet > 0 || G.Has('Heralds');
  const maxTickLines = hasTickerFooter ? headerH - 1 : headerH;
  if (state.lastTicker !== dispText) {
    state.oldTicker = state.lastTicker;
    state.lastTicker = dispText;
    state.tickerStart = G.T;
  }
  const anim = G.prefs.fancy && state.oldTicker ? Math.min(1, Math.max(0, G.T - state.tickerStart) / 12) : 1;
  const shown = anim < 0.5 ? state.oldTicker : dispText;
  const p = screen.pixels;
  const scale = p && tickW < 28 ? 0.79 : 1;
  const room = p ? Math.floor(tickW*p.cw/Math.round(p.cw*scale)) : tickW;
  const allLines = wrapTextLines(shown,room,64);
  const page = Math.floor(Math.max(0,G.T-state.tickerStart)/(3*G.fps)) % Math.max(1,Math.ceil(allLines.length/maxTickLines));
  const wrapped = allLines.slice(page*maxTickLines,(page+1)*maxTickLines);
  const startRow = curY + (maxTickLines - wrapped.length) / 2;
  const fade = Math.abs(anim*2-1);
  for (let i = 0; i < wrapped.length; i++) {
    const shift = anim < 0.5 ? -anim : 1-anim;
    if (p) caption(screen,tickX,startRow+i+shift,tickW,wrapped[i],tickFg,scale,fade);
    else screen.drawCentered(tickX,Math.floor(startRow)+i,tickW,wrapped[i],
      lerpColor(tickBg,tickFg,fade),tickBg,isFortune ? ATTR_BOLD : 0);
  }

  // Exact 1:1 `#ascendNumber`: ONLY visible to the LEFT of Legacy when pending prestige levels (+N) > 0!
  if (prest.ascendNowToGet > 0) {
    const space = Math.max(1,tickW - (G.Has('Heralds') ? 7 : 0));
    const full = fmt(runtime,prest.ascendNowToGet);
    const short = prest.ascendNowToGet < 1e15
      ? new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:0}).format(prest.ascendNowToGet)
      : prest.ascendNowToGet.toExponential(0).replace('e+','e');
    const numTxt = ` +${full.length+3<=space ? full : short} `;
    const nw = Math.min(numTxt.length,space);
    const nx = Math.max(tickX, rightX - 1 - nw);
    const ny = curY + 3;
    if (p) {
      screen.drawPlate(nx,ny,nw,0x1e6592,0.7);
      caption(screen,nx,ny,nw,numTxt.trim(),0xb4edff,0.91);
    } else screen.drawText(nx, ny, numTxt, THEME.textBright, hex('#163854'), ATTR_BOLD, nw);
    screen.hits.add({
      x: nx,
      y: ny,
      w: nw,
      h: 1,
      z: 19,
      id: 'ascendNumberBadge',
      onClick: () => G.Ascend(),
      tooltip: () => safeTooltip(() => (G.ascendTooltip ? G.ascendTooltip() : '')),
    });
  }

  // Optional Heralds indicator tucked cleanly in bottom-left corner of ticker ONLY when unlocked (never overlaps news!)
  if (G.Has('Heralds')) {
    const hLbl = String(G.heralds || 0);
    const hw = 3 + hLbl.length;
    const hx = tickX + 1;
    const hy = curY + headerH - 1;
    blitHalfBlock(screen, state.sprites.getFullSprite('heraldFlag.png', 3, 1), hx, hy);
    screen.drawOverlayText(hx + 3, hy, hLbl, THEME.pink, hw - 3);
    screen.hits.add({
      x: hx,
      y: hy,
      w: hw,
      h: 1,
      z: 19,
      id: 'navHeralds',
      tooltip: () => `<div class="name">Heralds (${G.heralds || 0})</div><div class="line"></div>Boosting CpS by <b>+${G.heralds || 0}%</b>.`,
    });
  }

  screen.hits.add({
    x: tickX,
    y: curY,
    w: tickW,
    h: headerH,
    z: 18,
    id: 'newsTicker',
    onClick: () => runtime.clickTicker(),
    tooltip: () =>
      isFortune
        ? `<div class="name">Fortune News!</div><div class="line"></div><span class="green">Click right now to claim this fortune!</span><br>${tickerText}`
        : `<div class="name">News Ticker</div><div class="line"></div>${tickerText}<br><small>Click to cycle news (clicked ${G.TickerClicks || 0} times).</small>`,
  });

  curY += headerH;

  // Carved horizontal wooden beam separating Header from Center Area!
  divider(screen,x,curY,w);

  // Exact 1:1 `#lumps` placement (`main.js:4380`, `style.css:1589`):
  // Anchored on bottom-left edge of `#comments` directly under `[Stats]`, ONLY visible once `G.canLumps()`!
  if (G.canLumps()) {
    const age = Date.now() - G.lumpT;
    const isRipe = age >= G.lumpRipeAge;
    const isMature = age >= G.lumpMatureAge;
    const lumpBg = isRipe ? hex('#423210') : hex('#1c1510');
    const lumpFg = isRipe ? THEME.gold : isMature ? THEME.green : hex('#66ccff');
    const lumpStr = fmt(runtime,G.lumps) + (isRipe ? ' RIPE!' : '');
    const lw = Math.min(w-2, Math.max(sideW, stringDisplayWidth(lumpStr)+6));
    const lHover = (mouse.y === curY && mouse.x >= x && mouse.x < x+lw) ||
      (mouse.y === curY-1 && mouse.x >= x && mouse.x < x+4);
    const bgUse = lHover ? 0x53402a : lumpBg;
    if (p) {
      plaque(screen,x,curY,lw,1,bgUse,isRipe?0xfbd46d:0xa98153);
      socket(screen,x+0.5,curY,lumpFg);
      caption(screen,x+4,curY,lw-5,lumpStr,isRipe?THEME.gold:THEME.lump);
    } else {
      screen.fillRect(x,curY,lw,1,' ',lumpFg,bgUse);
      screen.drawText(x+4,curY,lumpStr,lumpFg,bgUse,ATTR_BOLD,lw-4);
    }
    const frames = lumpFrames(G);
    const brightness = isRipe || lHover ? 1.25 : 1.0;
    const iconY = p ? curY-0.25 : curY-1;
    const icon = id => p ? state.sprites.getIcon(id,3,1.5) : state.sprites.getIcon(id);
    const iconX = p ? x+0.5 : x;
    screen.pushClip(x,curY-1,4,2);
    blitHalfBlock(screen,icon(frames.base),iconX,iconY,{brightness});
    blitHalfBlock(screen,icon(frames.next),iconX,iconY,{brightness,alphaScale:frames.alpha});
    screen.popClip();
    screen.hits.add({ x, y: curY - 1, w: 4, h: 1, z: 20, id: 'lumpTop',
      onClick: () => runtime.clickLump(), tooltip: () => safeTooltip(() => G.lumpTooltip()) });
    screen.hits.add({
      x,
      y: curY,
      w: lw,
      h: 1,
      z: 20,
      id: 'sugarLump',
      onClick: () => runtime.clickLump(),
      tooltip: () => safeTooltip(() => G.lumpTooltip()),
    });
  }
  curY++;

  const bodyRect = { x, y: curY, w, h: Math.max(4, y + h - curY) };

  // 2. Route Center Area Content
  if (G.onMenu === 'prefs') {
    renderOptionsMenu(screen, state, bodyRect);
  } else if (G.onMenu === 'stats') {
    renderStatsMenu(screen, state, bodyRect);
  } else if (G.onMenu === 'log') {
    renderInfoMenu(screen, state, bodyRect);
  } else {
    renderBuildingsAndMinigames(screen, state, bodyRect, renderMinigame);
  }

  screen.popClip();
}

/**
 * Render one scenic Building Diorama Strip (1:1 with Cookie Clicker's #rowN canvases!):
 * - Tiled real `*Background.png` across the strip
 * - Packed real decoded building sprites (`grandma.png` + specialty grandmas, `farm.png`, ..., `you.png`)
 * - Semi-dark corner nameplate + authentic building buttons (`Lv.N`, `View Garden/Market/Pantheon/Grimoire`, `Customize`, `Mute`)
 */
function renderBuildingDiorama(screen, state, obj, x, y, w, dioramaH) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;

  screen.pushClip(x, y, w, dioramaH);

  // 1. Tile the building's genuine `*Background.png` across the diorama!
  const bgFile = obj.art && obj.art.bg;
  const tileW = 14;
  const bgSprite = sprites && bgFile ? sprites.getFullSprite(bgFile, tileW, dioramaH) : null;

  if (bgSprite) {
    for (let tx = x; tx < x + w; tx += tileW) {
      blitHalfBlock(screen, bgSprite, tx, y, { brightness: 0.85 });
    }
  } else {
    const fallbackBg = hex('#1d1712');
    screen.fillRect(x, y, w, dioramaH, ' ', THEME.text, fallbackBg);
  }

  // Let the installed engine choose the seeded variants, depth, offsets and
  // frame indices. Calling art.pic() in the render loop used to reroll grandmas.
  if (sprites && obj.art && obj.amount > 0 && obj.canvas) {
    const scale = dioramaH / 128;
    const width = Math.round(w / (2 * scale));
    obj.toResize = false;
    obj.canvas.width = width;
    const expected = Math.min(obj.amount, Math.floor(width * (obj.art.rows || 1) / (obj.art.w || 48) + 1));
    if (obj.pics.length !== expected) obj.draw();
    const clone = obj.id === 19 ? sprites.getClone(G, dioramaH, Math.ceil(dioramaH / 2)) : null;
    for (const pic of obj.pics) {
      const img = clone ? null : sprites.loadImage(pic.pic);
      if (!clone && !img) continue;
      const fw = img ? img.width / (obj.art.frames || 1) : 64;
      const sw = Math.max(2, Math.round(fw * scale * 2));
      const sh = Math.max(1, Math.round((img?.height || 64) * scale));
      const art = clone || sprites.getSprite(pic.pic, Math.max(0, pic.frame) * fw, 0, fw, img.height, sw, sh);
      const dx = x + pic.x * scale * 2, dy = y + pic.y * scale;
      const hover = mouse.x >= dx && mouse.x < dx + sw && mouse.y >= dy && mouse.y < dy + sh;
      const bob = hover && G.prefs.fancy && (obj.id === 1 || clone) ? Math.sin(G.T * 0.5) * 0.15 : 0;
      blitHalfBlock(screen, art, dx, dy + bob, { brightness: hover ? 1.22 : 1 });
      if (pic.pic === 'elfGrandma.png') {
        screen.hits.add({ x: Math.round(dx), y: Math.round(dy), w: sw, h: sh, z: 13,
          id: `elf-${pic.id}`, onClick: () => G.Win("Baby it's old outside") });
      }
    }
  }

  // The canvas stays clear. Production and ownership are in the tooltip.
  const controlsY = y + dioramaH - 1;
  const barBg = hex('#140f0c');

  let rbx = x + w - 1;
  // Sugar Lump Level button ONLY when Sugar Lumps are unlocked (`lumpsOnly` in main.js!)
  if (G.canLumps()) {
    const cost = obj.level + 1;
    const canLv = G.lumps >= cost;
    const lvLabel = `lvl ${obj.level}`;
    const lw = lvLabel.length + 2;
    rbx -= lw;
    screen.drawButton(rbx, controlsY, lw, lvLabel, {
      id: `lvlBld-${obj.id}`,
      overlay: true,
      z: 18,
      disabled: !canLv,
      hover: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + lw,
      fg: canLv ? THEME.lump : 0xc5bdb6,
      bg: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + lw ? hex('#3b2d18') : barBg,
      onClick: () => obj.levelUp(),
      tooltip: () => safeTooltip(() => obj.levelTooltip()),
    });
    rbx -= 1;
  }

  // Minigame View/Close button ONLY on this building's own row once Lv.1+ is unlocked (1:1!)
  if (obj.minigameUrl && G.isMinigameReady(obj) && G.ascensionMode !== 1) {
    const isOpen = state.openMinigame === obj.name;
    const shortMg = obj.name === 'Bank' ? 'Market' : obj.minigameName;
    const mLabel = w < 44 ? (isOpen ? 'Close' : shortMg) : isOpen ? `Close ${shortMg}` : `View ${shortMg}`;
    const mw = mLabel.length + 2;
    rbx -= mw;
    screen.drawButton(rbx, controlsY, mw, mLabel, {
      id: `openMg-${obj.id}`,
      overlay: true,
      z: 18,
      active: isOpen,
      hover: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + mw,
      fg: THEME.cyan,
      bg: isOpen ? hex('#1e3d52') : (mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + mw ? hex('#283c4d') : barBg),
      onClick: () => {
        if (state.openMinigame === obj.name) {
          state.openMinigame = null;
          obj.switchMinigame(0);
        } else {
          state.openMinigame = obj.name;
          obj.switchMinigame(1);
        }
      },
    });
    rbx -= 1;
  }

  if (G.prefs.extraButtons) {
    const mw = rbx - x < 6 ? 3 : 6;
    rbx -= mw;
    screen.drawButton(rbx, controlsY, mw, mw < 6 ? '-' : 'Mute', {
      id: `muteBld-${obj.id}`,
      overlay: true,
      z: 18,
      hover: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + mw,
      fg: 0xd8cdc0,
      bg: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + mw ? hex('#3b2818') : barBg,
      tooltip: () => 'Mute this building',
      onClick: () => obj.mute(1),
    });
    rbx -= 1;
  }

  if (obj.name === 'You' && G.YouCustomizer && obj.amount > 0) {
    const cw = 11;
    rbx = x + 1;
    screen.drawButton(rbx, controlsY, cw, 'Customize', {
      id: 'customizeYou',
      overlay: true,
      z: 18,
      hover: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + cw,
      fg: THEME.pink,
      bg: mouse.y === controlsY && mouse.x >= rbx && mouse.x < rbx + cw ? hex('#402033') : barBg,
      onClick: () => G.YouCustomizer.prompt(),
    });
    rbx -= 1;
  }

  screen.hits.add({
    x,
    y,
    w,
    h: dioramaH,
    z: 12,
    id: `centerBldRow-${obj.id}`,
    tooltip: () => buildingTooltip(obj),
  });

  screen.popClip();
}

function renderBuildingsAndMinigames(screen, state, rect, renderMinigame) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;
  let curY = y;

  // Owned Diorama Buildings (Grandma..You; Cursors orbit the Big Cookie on the left!)
  const ownedDioramas = G.ObjectsById.filter((obj) => obj && obj.id > 0 && obj.amount > 0);
  const unmuted = ownedDioramas.filter((o) => !o.muted);
  const muted = ownedDioramas.filter((o) => o.muted);

  // Check if a minigame is currently open
  const openObj = state.openMinigame ? G.Objects[state.openMinigame] : null;
  const canShowMg = !!(openObj && G.isMinigameReady(openObj) && G.ascensionMode !== 1);

  // If user expanded a minigame to full center height, render it full-height cleanly!
  if (canShowMg && state.minigameExpanded && renderMinigame) {
    renderMinigame(screen, state, openObj, { x, y: curY, w, h: Math.max(8, y + h - curY) });
    return;
  }

  // Muted buildings compact strip (ONLY shown when at least 1 building is actually muted!)
  if (muted.length > 0 && h >= 6) {
    const mBg = hex('#1a1410');
    screen.fillRect(x, curY, w, 1, ' ', THEME.textMuted, mBg);
    const cols = Math.max(1, Math.floor((w - 8) / 3));
    screen.drawText(x + 1, curY, 'Muted', THEME.textMuted, mBg);
    muted.forEach((obj, i) => {
      const mx = x + 7 + (i % cols) * 3, my = curY + Math.floor(i / cols);
      const hover = mouse.y === my && mouse.x >= mx && mouse.x < mx + 3;
      const icon = state.sprites.getBuildingIcon(obj.icon, false, 2, 1, G.season === 'fools');
      blitHalfBlock(screen, icon, mx, my, { brightness: hover ? 1.6 : 1 });
      screen.hits.add({ x: mx, y: my, w: 3, h: 1, z: 18, id: `muteBld-${obj.id}`,
        onClick: () => obj.mute(0), tooltip: () => safeTooltip(() => G.mutedBuildingTooltip(obj.id)) });
    });
    curY += Math.ceil(muted.length / cols) - 1;
    curY++;
  }

  // If the opened minigame's building is currently muted or unowned, still display the minigame cleanly!
  const openIsInUnmuted = canShowMg && unmuted.some((o) => o.name === openObj.name);
  if (canShowMg && !openIsInUnmuted && renderMinigame) {
    const mgH = Math.max(11, Math.min(y + h - curY - 4, Math.floor((y + h - curY) * 0.65)));
    renderMinigame(screen, state, openObj, { x, y: curY, w, h: mgH });
    curY += mgH;
    if (curY < y + h - 1) {
      divider(screen,x,curY,w);
      curY++;
    }
  }

  const availH = Math.max(1, y + h - curY);
  if (unmuted.length === 0) {
    const cursorAmt = G.Objects['Cursor'] ? G.Objects['Cursor'].amount : 0;
    const midY = curY + Math.floor(availH / 2);
    if (ownedDioramas.length > 0) {
      screen.drawCentered(x + 2, midY, w - 4, 'All building dioramas are muted. Click a muted building above to restore it.', THEME.textMuted, hex('#0e0b09'), ATTR_ITALIC);
    } else if (cursorAmt > 0) {
      screen.drawCentered(x + 2, midY - 1, w - 4, `Your ${cursorAmt} Cursor${cursorAmt === 1 ? ' is' : 's are'} orbiting the Big Cookie on the left!`, THEME.gold, hex('#0e0b09'), ATTR_BOLD);
      screen.drawCentered(x + 2, midY + 1, w - 4, 'Building backdrops appear here starting with Grandmas, Farms, Mines & beyond.', THEME.textMuted, hex('#0e0b09'), ATTR_ITALIC);
    } else {
      const hint = wrapTextLines('Buy a Grandma in the store to start your first building row.', w - 6, 4);
      hint.forEach((line, i) => screen.drawCentered(x + 2, midY + i, w - 4, line, THEME.textMuted, 0x0e0b09, ATTR_ITALIC));
    }
    return;
  }

  const dioramaH = availH >= 15 ? 4 : 3;
  const slotH = dioramaH + 1;
  const mgInlineH = canShowMg && openIsInUnmuted
    ? Math.max(11, Math.min(availH - dioramaH - 1, Math.floor(availH * 0.64)))
    : 0;

  // Ensure scroll stays bounded (and if a minigame was just opened, keep its building scrolled in view!)
  const visibleEst = Math.max(1, Math.floor(availH / slotH));
  const maxScroll = Math.max(0, unmuted.length - 1);
  if (canShowMg && openIsInUnmuted) {
    const openIdx = unmuted.findIndex((o) => o.name === openObj.name);
    if (openIdx >= 0 && state._lastOpenedMg !== openObj.name) {
      state._lastOpenedMg = openObj.name;
      state.scroll.centerBuildings = openIdx;
    }
  } else {
    state._lastOpenedMg = null;
  }
  const effectiveMaxScroll = canShowMg ? maxScroll : Math.max(0, unmuted.length - visibleEst);
  state.scroll.centerBuildings = Math.max(0, Math.min(state.scroll.centerBuildings, effectiveMaxScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: availH,
    z: 11,
    id: 'centerBuildingsScroll',
    onWheel: (dir) => {
      state.scroll.centerBuildings = Math.max(0, Math.min(effectiveMaxScroll, state.scroll.centerBuildings + dir));
    },
  });

  const needsBar = effectiveMaxScroll > 0;
  const listW = needsBar ? w - 1 : w;

  // Render buildings top-to-bottom; when a building has its minigame open, render it INLINE right under that building's diorama!
  let ry = curY;
  for (let idx = state.scroll.centerBuildings; idx < unmuted.length; idx++) {
    if (ry >= y + h) break;
    const obj = unmuted[idx];
    const remaining = y + h - ry;
    if (remaining < 2) break;

    const thisDioramaH = Math.min(dioramaH, remaining);
    renderBuildingDiorama(screen, state, obj, x, ry, listW, thisDioramaH);
    ry += thisDioramaH;

    // 1:1 Inline Minigame right underneath this building's own diorama strip!
    if (canShowMg && openObj.name === obj.name && renderMinigame && ry < y + h - 3) {
      const actualMgH = Math.min(mgInlineH, y + h - ry);
      renderMinigame(screen, state, obj, { x, y: ry, w: listW, h: actualMgH });
      ry += actualMgH;
    }

    if (ry < y + h) {
      divider(screen,x,ry,listW);
      ry += 1;
    }
  }

  if (needsBar) {
    screen.drawScrollbar(x + w - 1, curY, availH, state.scroll.centerBuildings, unmuted.length, Math.max(1, visibleEst));
  }
}

/* ============================================================================
   OPTIONS MENU (1:1 with Cookie Clicker prefs: Save & Quit, SFX + Music Vol, Selectors, Gifts, all toggles)
   ============================================================================ */
function renderOptionsMenu(screen, state, rect) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;
  screen.fillRect(x,y,w,h,' ',MENU.ink,MENU.base);
  banner(screen,state,rect,'Options','closePrefsMenu',()=>G.ShowMenu(''));

  const rows = [];
  const addHeader = (text, anchor) => rows.push({ kind: 'header', text, anchor });
  const addButtons = buttons => {
    let line = [], used = 0;
    for (const b of buttons) {
      const width = stringDisplayWidth(b.label) + 3;
      if (line.length && used + width > w - 4) {
        rows.push({ kind: 'buttons', buttons: line });
        line = [];
        used = 0;
      }
      line.push(b);
      used += width;
    }
    if (line.length) rows.push({ kind: 'buttons', buttons: line });
  };
  const addToggle = (prefKey, label, desc, extraFn, invert = false) =>
    rows.push({ kind: 'toggle', prefKey, label, desc, extraFn, invert });
  const addInfo = (text, fg = THEME.textMuted) => rows.push({ kind: 'info', text, fg });

  addHeader('Save management', 'save');
  addButtons([
    {
      label: 'Save',
      fg: THEME.green,
      onClick: () => {
        if (runtime.saveNow()) G.Notify('Game saved', `Saved to ${runtime.savePath}`, [16, 5], 3);
      },
    },
    {
      label: 'Save & Quit',
      fg: THEME.amber,
      onClick: () => state.app.saveAndQuit(),
    },
    { label: 'Export save', fg: THEME.cyan, onClick: () => G.ExportSave() },
    { label: 'Import save', fg: THEME.gold, onClick: () => G.ImportSave() },
  ]);

  const fileButtons = [
    {
      label: 'Save to file',
      fg: THEME.green,
      onClick: () => {
        state.customModal = {
          type: 'saveFile',
          title: 'Save to File (.txt / .cki)',
          input: runtime.savePath,
          cursor: runtime.savePath.length,
        };
      },
    },
    {
      label: 'Load from file',
      fg: THEME.cyan,
      onClick: () => {
        const defPath = runtime.paths.steamSavePath || runtime.savePath;
        state.customModal = {
          type: 'loadFile',
          title: 'Load Real Cookie Clicker Save File (.txt / .cki)',
          input: defPath,
          cursor: defPath.length,
        };
      },
    },
  ];
  if (runtime.paths.steamSavePath) {
    fileButtons.push({
      label: 'Import Steam save',
      fg: THEME.amber,
      onClick: () => {
        const ok = runtime.importSteamSave();
        runtime.waitForMinigames(1000).then(() => {
          if (ok) G.Notify('Steam Save Imported!', `Loaded ${G.bakeryName}'s bakery (read-only copy).`, [16, 5], 5);
        });
      },
      tooltip: () => `<div class="name">Import Steam save.cki</div><div class="line"></div>Reads your Steam save file (read-only) into this TUI.<br><small>${runtime.paths.steamSavePath}</small>`,
    });
  }
  addButtons(fileButtons);

  addButtons([
    { label: 'Change language', fg: THEME.text, onClick: () => G.showLangSelection(false) },
    { label: 'Check mod data', fg: THEME.textMuted, onClick: () => G.CheckModData() },
    { label: 'Hotkeys (?)', fg: THEME.cyan, onClick: () => { state.showHelp = true; } },
  ]);
  addInfo(runtime.savePath, MENU.muted);

  addHeader('Audio', 'audio');
  rows.push({ kind: 'volume' });
  rows.push({ kind: 'volumeMusic' });
  addToggle('bgMusic', 'Background Music', 'C418 Cookie Clicker soundtrack');

  addToggle('cookiesound', 'Alt cookie sound', 'Alternate click sound style');
  addHeader('Display', 'view');
  rows.push({kind:'resolution'});
  addToggle('fancy', 'Fancy graphics', 'Sunburst rays, cookie shadow & animations');
  addToggle('particles', 'Particles', 'Cookie rain & click crumbs');
  addToggle('numbers', 'Numbers', 'Floating +N numbers on cookie clicks');
  addToggle('milk', 'Milk', 'Rising milk waves at bottom of cookie pane');
  addToggle('cursors', 'Cursors', 'Orbiting ring of cursors around cookie');
  addToggle('wobbly', 'Wobbly cookie', 'Spring-physics cookie squish & bounce');
  addToggle('crates', 'Icon crates', 'Framed icon boxes in Stats');
  addToggle('monospace', 'Native counter', 'Use the terminal font for the High mode counter');
  addToggle('format', 'Short numbers', 'Shorten big numbers (million, billion...)', () => {
    runtime.runCode('BeautifyAll();Game.RefreshStore();Game.upgradesToRebuild=1;');
  }, true);
  addHeader('Gameplay', 'play');
  addToggle('notifs', 'Fast notes', 'Notifications disappear faster');
  addToggle('warn', 'Confirm quit', 'Ask before saving and quitting with Q');
  addToggle('extraButtons', 'Extra buttons', 'Show Mute buttons on building dioramas', () => G.ToggleExtraButtons());
  addToggle('askLumps', 'Lump confirmation', 'Confirm before spending sugar lumps');
  addToggle('customGrandmas', 'Custom grandmas', 'Patreon supporter grandma names');
  addToggle('notScary', 'Scary stuff', 'Toggle scary grandmapocalypse visuals', null, true);
  addToggle('timeout', 'Sleep mode timeout', 'Sleep mode offline production when inactive');
  addToggle('autosave', 'Autosave', 'Save automatically every 60 seconds');
  addToggle('showBackupWarning', 'Backup reminders', 'Show the backup reminder when due');

  // Owned Heavenly Selectors (Milk, Background, Chime, Jukebox) quick bar!
  const selNames = ['Milk selector', 'Background selector', 'Golden cookie sound selector', 'Jukebox'];
  const ownedSels = selNames.map((n) => G.Upgrades && G.Upgrades[n]).filter((u) => u && u.unlocked);
  if (ownedSels.length > 0) {
    addHeader('Selectors & Jukebox');
    addButtons(
      ownedSels.map((u) => ({
        label: u.name === 'Golden cookie sound selector' ? 'GC Chime' : u.dname || u.name,
        fg: THEME.gold,
        onClick: () => u.buy(),
      }))
    );
  }

  if (G.Has('Wrapping paper') && G.ascensionMode === 0) {
    addHeader('Gifts');
    const canGift = G.cookies >= 1e9 && !G.hasBuff('Gifted out');
    addButtons([
      { label: 'Send a gift', fg: canGift ? THEME.pink : THEME.textDim, disabled: !canGift, onClick: () => G.promptGiftSend() },
      { label: 'Redeem a gift', fg: canGift ? THEME.green : THEME.textDim, disabled: !canGift, onClick: () => G.promptGiftRedeem() },
    ]);
  }

  if (G.sesame) {
    addHeader('Debug (Open Sesame)');
    addButtons([
      { label: 'Toggle Debug Panel', fg: THEME.pink, onClick: () => { state.showSesame = !state.showSesame; } },
      { label: 'x1000 Cookies', fg: THEME.gold, onClick: () => G.Earn(Math.max(1000, G.cookies * 1000)) },
      { label: 'Spawn Golden Cookie', fg: THEME.gold, onClick: () => runtime.runCode("new Game.shimmer('golden');") },
      { label: 'Ruin The Fun', fg: THEME.red, onClick: () => G.RuinTheFun(1) },
    ]);
  }

  addHeader('Reset');
  addButtons([{label:'Wipe save',fg:THEME.red,onClick:()=>G.HardReset()}]);

  const listY = y+3;
  const listH = h-5;
  const maxScroll = Math.max(0,rows.length-listH);
  const scroll = value => { state.scroll.options = Math.min(maxScroll,Math.max(0,value)); };
  scroll(state.scroll.options);
  const start = state.scroll.options;
  const links = [
    {id:'save',label:'Save'}, {id:'audio',label:'Audio'},
    {id:'view',label:'Display',short:'View'}, {id:'play',label:'Gameplay',short:'Play'},
  ];
  const anchors = rows.map((r,i) => r.anchor ? {id:r.anchor,index:i} : null).filter(Boolean);
  const activeJump = anchors.find(a=>a.id===state.optionsJump && Math.min(maxScroll,a.index)===start);
  const current = (activeJump || anchors.filter(a=>a.index<=start).at(-1)).id;
  state.optionsJump = current;
  const jump = id => {
    state.optionsJump = id;
    scroll(anchors.find(a=>a.id===id).index);
  };
  tabs(screen,state,x,y+2,w,links,current,'optionsSection-',jump);
  screen.hits.add({x,y:listY,w,h:listH,z:11,id:'optionsScrollArea',onWheel:d=>scroll(start+d*2)});
  const availW = maxScroll ? w-1 : w;
  let hint = '';
  screen.pushClip(x,listY,availW,listH);
  for (let i=0; i<listH && i+start<rows.length; i++) {
    const idx = i+start, row = rows[idx], ry = listY+i;
    if (row.kind === 'header') {
      section(screen,x,ry,availW,row.text);
    } else if (row.kind === 'resolution') {
      const mode = !state.highRes ? 'Low' : screen.pixels ? 'High' : 'Auto';
      const label = availW >= 34 ? 'F6   Resolution   '+mode+(screen.pixels?' (Sixel)':' (blocks)') : 'F6  Resolution  '+mode;
      button(screen,state,x+1,ry,availW-2,label,{ id:'resolutionToggle',fg:MENU.gold,
        onClick:()=>state.app.toggleResolution() });
      if (over(state,x,ry,availW)) hint = screen.pixels ? 'High uses pixel graphics and transparent labels.' :
        state.highRes ? 'Using blocks until Sixel support is detected.' : 'Low uses half-blocks. Press F6 for High.';
    } else if (row.kind === 'info') {
      const path = row.text.length > availW-4 ? '...'+row.text.slice(7-availW) : row.text;
      screen.drawText(x+2,ry,path,row.fg,MENU.base,0,availW-4);
      screen.hits.add({x:x+1,y:ry,w:availW-2,h:1,z:16,id:'profilePath',tooltip:()=>'<b>TUI save</b><br>'+row.text});
    } else if (row.kind === 'volume' || row.kind === 'volumeMusic') {
      volumeRow(screen,state,x,ry,availW,row.kind==='volumeMusic');
      if (over(state,x,ry,availW)) hint = 'Click, drag or scroll on the volume bar.';
    } else if (row.kind === 'buttons') {
      let bx = x+1;
      const sizes = row.buttons.map(b=>Math.min(availW-2,stringDisplayWidth(b.label)+2));
      let spare = availW-2-sizes.reduce((sum,n)=>sum+n,0);
      row.buttons.forEach((b,j)=>{
        const pad = Math.floor(spare/(sizes.length-j));
        const bw = sizes[j]+pad;
        button(screen,state,bx,ry,bw,b.label,{id:`optBtn-${idx}-${j}`,disabled:b.disabled,
          fg:b.fg===THEME.red?MENU.red:b.fg===THEME.green?MENU.green:b.fg===THEME.amber?MENU.gold:MENU.ink,
          primary:b.label==='Save',danger:b.fg===THEME.red,onClick:b.onClick,tooltip:b.tooltip});
        bx += bw;
        spare -= pad;
      });
    } else if (row.kind === 'toggle') {
      const on = !!G.prefs[row.prefKey] !== row.invert;
      const hot = switchRow(screen,state,x,ry,availW,row.label,on,'optToggle-'+row.prefKey,()=>{
        G.prefs[row.prefKey] = G.prefs[row.prefKey] ? 0 : 1;
        row.extraFn?.();
        if (row.prefKey==='bgMusic') state.app._syncMusic(true);
      });
      if (hot) hint = row.desc;
    }
  }
  screen.popClip();
  if (maxScroll) screen.drawScrollbar(x+w-1,listY,listH,start,rows.length,listH);
  if (!hint) hint = 'Hover for details. Tab jumps between sections.';
  screen.fillRect(x,y+h-2,w,2,' ',MENU.muted,MENU.well);
  wrapTextLines(hint,w-2,2).forEach((t,i)=>screen.drawCentered(x+1,y+h-2+i,w-2,t,MENU.muted,MENU.well,ATTR_ITALIC));
}

/* ============================================================================
   STATS MENU (1:1 with Cookie Clicker stats + Visual Milk/Santa/Dragon strips + Crate Grids + Live Inspector)
   ============================================================================ */
function getStatsTotals(G) {
  let normalAchievs = 0;
  let shadowOwned = 0;
  for (const k in G.AchievementsById) {
    const a = G.AchievementsById[k];
    if (!a) continue;
    if (a.pool === 'shadow') {
      if (a.won) shadowOwned++;
    } else if (a.pool !== 'dungeon') {
      normalAchievs++;
    }
  }
  let normalUpgrades = 0;
  let prestigeTotal = 0;
  let prestigeOwned = 0;
  for (const k in G.UpgradesById) {
    const u = G.UpgradesById[k];
    if (!u) continue;
    if (u.pool === 'prestige') {
      prestigeTotal++;
      if (u.bought) prestigeOwned++;
    } else if (u.pool !== 'debug' && u.pool !== 'toggle') {
      normalUpgrades++;
    }
  }
  return { normalAchievs, shadowOwned, normalUpgrades, prestigeTotal, prestigeOwned };
}

function renderStatsMenu(screen, state, rect) {
  const G = state.runtime.Game;
  const { x, y, w, h } = rect;
  screen.fillRect(x,y,w,h,' ',MENU.ink,MENU.base);
  banner(screen,state,rect,'Statistics','closeStatsMenu',()=>G.ShowMenu(''));
  const subTab = state.statsTab || 'overview';
  tabs(screen,state,x,y+2,w,[
    {id:'overview',label:'General',short:'Stats'},
    {id:'upgrades',label:'Upgrades',short:'Upgrades'},
    {id:'achievs',label:'Achievements',short:'Awards'},
  ],subTab,'statsTab-',id=>{
    state.statsTab = id;
    state.scroll.stats = 0;
    state.statsSelectedId = null;
  });
  const body = { x, y:y+3, w, h:h-3 };
  if (subTab === 'upgrades') {
    renderStatsCrateGrid(screen, state, body, 'upgrades');
  } else if (subTab === 'achievs') {
    renderStatsCrateGrid(screen, state, body, 'achievs');
  } else {
    renderStatsOverview(screen, state, body);
  }
}

function renderStatsOverview(screen, state, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;
  const bg = MENU.base;
  const totals = getStatsTotals(G);
  const lines = [];
  const addSec = title => lines.push({kind:'sec', title});
  const addStat = (key, value, extra = null, vFg = MENU.ink) => {
    const k = key.replace(/:$/, '');
    const v = String(value);
    const limit = w-5-(extra ? 3 : 0);
    if (stringDisplayWidth(k)+stringDisplayWidth(v)+1 <= limit) {
      lines.push({kind:'stat',k,v,extra,vFg});
      return;
    }
    // Give the value its own line when columns would collide, including
    // space for a clickable cookie or the link to a collection.
    lines.push({kind:'stat', k, v:''});
    const pieces = wrapTextLines(v,limit,12);
    for (const [i,part] of pieces.entries()) {
      lines.push({kind:'stat',k:'',v:part,vFg,extra:i===pieces.length-1?extra:null});
    }
  };

  const timeInSeconds = (Date.now() - G.startDate) / 1000;
  const dropMult = typeof G.dropRateMult === 'function' ? G.dropRateMult() : 1;
  const heavenlyMult = typeof G.GetHeavenlyMultiplier === 'function' ? G.GetHeavenlyMultiplier() : 1;
  const kittenMult = (G.cookiesMultByType && G.cookiesMultByType['kittens']) || 1;

  addSec('Bakery');
  addStat('In bank', fmt(runtime, G.cookies), !G.HasAchiev('Tiny cookie') ? 'tinyCookie' : null);
  addStat('Baked this run', fmt(runtime, G.cookiesEarned));
  addStat('Baked all time', fmt(runtime, G.cookiesEarned + G.cookiesReset));
  if (G.cookiesReset > 0) addStat('Forfeited', fmt(runtime, G.cookiesReset));
  addStat('Run started:', `${fmtTime(runtime, timeInSeconds * G.fps)} ago`);
  addStat('Legacy started:', `${fmtTime(runtime, ((Date.now() - G.fullDate) / 1000) * G.fps)} ago (${G.resets} ascensions)`);
  addStat('Buildings owned:', fmt(runtime, G.BuildingsOwned));
  const cpsExtra = G.cpsSucked > 0 ? ` (withered: ${Math.round(G.cpsSucked * 100)}%)` : '';
  addStat('Per second', `${fmt(runtime, G.cookiesPs, 1)} (mult: ${fmt(runtime, Math.round(G.globalCpsMult * 100))}%)${cpsExtra}`, null, G.cpsSucked > 0 ? THEME.red : THEME.textBright);
  addStat('Raw CpS:', `${fmt(runtime, G.cookiesPsRaw, 1)} (highest: ${fmt(runtime, G.cookiesPsRawHighest, 1)})`);
  addStat('Per click', fmt(runtime, G.computedMouseCps, 1));
  addStat('Cookie clicks:', fmt(runtime, G.cookieClicks));
  addStat('Handmade', fmt(runtime, G.handmadeCookies));
  addStat('Golden clicks', `${fmt(runtime, G.goldenClicksLocal)} (all time: ${fmt(runtime, G.goldenClicks)})`);
  if (G.missedGoldenClicks > 0) addStat('Missed golden cookies:', fmt(runtime, G.missedGoldenClicks));
  if (dropMult !== 1) addStat('Random drops', `x${fmt(runtime, dropMult, 2)}`);
  if (G.cookiesSent > 0 || G.cookiesReceived > 0) {
    addStat('Gifts:', `Sent ${fmt(runtime, G.cookiesSent)} / Received ${fmt(runtime, G.cookiesReceived)}`);
  }

  addSec('Prestige');
  addStat(
    'Prestige level:',
    `${fmt(runtime, G.prestige)} (${fmt(runtime, heavenlyMult * 100, 1)}% potential, +${fmt(runtime, G.prestige * G.heavenlyPower * heavenlyMult, 1)}% CpS)`,
    null,
    THEME.heavenly
  );
  addStat('Heavenly chips:', `${fmt(runtime, G.heavenlyChips)} (spent: ${fmt(runtime, G.heavenlyChipsSpent)})`);
  if (totals.prestigeOwned > 0 || G.prestige > 0) {
    addStat(
      'Prestige upgrades',
      `${totals.prestigeOwned} / ${totals.prestigeTotal} (${Math.floor((totals.prestigeOwned / Math.max(1, totals.prestigeTotal)) * 100)}%)`
    );
  }
  const mode = G.ascensionModes && G.ascensionModes[G.ascensionMode];
  if (mode) addStat('Challenge mode:', mode.name);

  addSec('Milk & collections');
  const milkVis = getMilkVisual(G);
  addStat('Achievements', `${G.AchievementsOwned} / ${totals.normalAchievs} (${Math.floor((G.AchievementsOwned / Math.max(1, totals.normalAchievs)) * 100)}%)`, 'jumpAchievs');
  if (totals.shadowOwned > 0) addStat('Shadow achievements:', `${totals.shadowOwned}`, null, THEME.purple);
  addStat('Upgrades', `${G.UpgradesOwned} / ${totals.normalUpgrades} (${Math.floor((G.UpgradesOwned / Math.max(1, totals.normalUpgrades)) * 100)}%)`, 'jumpUpgrades');
  if (kittenMult > 1) addStat('Kitten multiplier:', `${fmt(runtime, Math.round(kittenMult * 100))}%`, null, THEME.gold);
  addStat('Milk:', `${Math.round(G.milkProgress * 100)}% (${milkVis.name})`);
  // Visual Milk flavors unlocked strip!
  const unlockedMilks = (G.Milks || []).filter((m) => m && m.rank <= Math.floor(G.milkProgress));
  if (unlockedMilks.length > 0) {
    lines.push({ kind: 'milkStrip', items: unlockedMilks });
  }

  addSec('Special & minigames');
  if (G.season) {
    const sName = (G.seasons && G.seasons[G.season] && G.seasons[G.season].name) || G.season;
    const sRem = G.seasonT > 0 ? ` (${fmtTime(runtime, G.seasonT)} remaining)` : '';
    addStat('Seasonal event:', `${sName}${sRem}`);
    if (G.season === 'fools') {
      addStat('Money made from cookies:', `${fmt(runtime, G.cookiesEarned * 0.08, 2)} cookie dollars`);
      if (G.Objects['Portal'] && G.Objects['Portal'].highest > 0) {
        addStat('TV show seasons produced:', fmt(runtime, Math.floor((timeInSeconds / 3600) * (G.Objects['Portal'].highest * 0.13) + 1)));
      }
    }
  } else {
    addStat('Seasonal event:', 'None');
  }
  if (G.researchT > 0) addStat('Research:', `${fmtTime(runtime, G.researchT)} remaining`, null, THEME.cyan);
  const wrathLabel = G.elderWrath === 1 ? 'Awoken' : G.elderWrath === 2 ? 'Displeased' : G.elderWrath === 3 ? 'Angered' : (G.pledges > 0 ? 'Appeased' : '');
  if (wrathLabel) addStat('Grandmatriarchs', wrathLabel, null, G.elderWrath >= 2 ? THEME.red : THEME.amber);
  if (G.pledgeT > 0) addStat('Pledge:', `${fmtTime(runtime, G.pledgeT)} remaining`, null, THEME.cyan);
  if (G.wrinklersPopped > 0) addStat('Wrinklers popped:', fmt(runtime, G.wrinklersPopped));
  if (G.reindeerClicked > 0) addStat('Reindeer found:', fmt(runtime, G.reindeerClicked));
  if (G.canLumps()) addStat('Sugar lumps:', `${fmt(runtime, G.lumps)} (total harvested: ${fmt(runtime, G.lumpsTotal)})`, null, THEME.lump);

  if (G.Has('A festive hat')) {
    addStat('Santa stages unlocked:', `Lv.${G.santaLevel} / 14 (${G.santaLevels[G.santaLevel]})`);
    lines.push({ kind: 'santaStrip', level: G.santaLevel });
  }
  if (G.Has('A crumbly egg')) {
    const a1 = G.dragonAuras[G.dragonAura] ? G.dragonAuras[G.dragonAura].name : 'None';
    const a2 = G.dragonLevel >= 27 && G.dragonAuras[G.dragonAura2] ? `, ${G.dragonAuras[G.dragonAura2].name}` : '';
    addStat('Krumblor (Dragon):', `Lv.${G.dragonLevel} (${a1}${a2})`);
    lines.push({ kind: 'dragonStrip', level: G.dragonLevel });
  }

  const farmMg = G.Objects['Farm'] && G.Objects['Farm'].minigame;
  if (farmMg) addStat('Garden seeds:', `${farmMg.plantsUnlockedN} / ${farmMg.plantsN}`);
  const bankMg = G.Objects['Bank'] && G.Objects['Bank'].minigame;
  if (bankMg) addStat('Stock Market profits:', `$${fmt(runtime, bankMg.profit, 2)} (brokers: ${bankMg.brokers})`);
  const wizMg = G.Objects['Wizard tower'] && G.Objects['Wizard tower'].minigame;
  if (wizMg) addStat('Spells cast', `${fmt(runtime, wizMg.spellsCast)} (all time: ${fmt(runtime, wizMg.spellsCastTotal)})`);
  const tmpMg = G.Objects['Temple'] && G.Objects['Temple'].minigame;
  if (tmpMg) {
    const slotted = tmpMg.slot.map((id, i) => (id >= 0 && tmpMg.godsById[id] ? `${tmpMg.slotNames[i]}:${tmpMg.godsById[id].name.split(',')[0]}` : null)).filter(Boolean);
    addStat('Pantheon:', slotted.length ? slotted.join(', ') : 'Empty');
  }

  addStat('Running version:', `v. ${G.version}`);

  // A narrow window can require several rows of swatches or portraits.
  const perStrip = Math.max(1, Math.floor((w-12)/3));
  for (let i=lines.length-1; i>=0; i--) {
    const ln = lines[i];
    if (!ln.kind.endsWith('Strip')) continue;
    const count = ln.items?.length ?? (ln.kind==='santaStrip' ? Math.min(14,ln.level)+1 :
      new Set(G.dragonLevels.slice(0,ln.level+1).map(d=>d.pic)).size);
    ln.offset = 0;
    for (let offset=perStrip; offset<count; offset+=perStrip) {
      lines.splice(i+offset/perStrip,0,{...ln,offset});
    }
  }
  const maxScroll = Math.max(0, lines.length - h);
  state.scroll.stats = Math.max(0, Math.min(state.scroll.stats, maxScroll));

  screen.hits.add({
    x,
    y,
    w,
    h,
    z: 11,
    id: 'statsOverviewScroll',
    onWheel: (dir) => {
      state.scroll.stats = Math.max(0, Math.min(maxScroll, state.scroll.stats + dir * 2));
    },
  });

  const needsBar = lines.length > h;
  const availW = needsBar ? w - 1 : w;

  for (let i = 0; i < h; i++) {
    const idx = state.scroll.stats + i;
    if (idx >= lines.length) break;
    const ln = lines[idx];
    const ry = y + i;
    if (ln.kind === 'sec') {
      section(screen,x,ry,availW,ln.title);
    } else if (ln.kind === 'milkStrip') {
      screen.drawText(x + 2, ry, 'Flavors:', THEME.textDim, bg, 0, 9);
      let mx = x + 11;
      for (const m of ln.items.slice(ln.offset,ln.offset+perStrip)) {
        if (mx + 3 > x + availW) break;
        const swatchCol = MILK_COLORS[m.pic] || hex('#e8e4dc');
        screen.fillRect(mx, ry, 2, 1, '█', swatchCol, bg);
        screen.hits.add({
          x: mx,
          y: ry,
          w: 2,
          h: 1,
          z: 18,
          id: `milkSwatch-${m.rank}`,
          tooltip: () => `<div class="name">${m.bname || m.name}</div><div class="line"></div>Milk rank ${m.rank + 1} (unlocked at ${m.rank * 25} achievements).`,
        });
        mx += 3;
      }
    } else if (ln.kind === 'santaStrip') {
      screen.drawText(x + 2, ry, 'Stages: ', THEME.textDim, bg, 0, 9);
      let sx = x + 11;
      for (let lv = ln.offset; lv <= Math.min(14, ln.level) && lv < ln.offset+perStrip; lv++) {
        if (sx + 3 > x + availW) break;
        const sp = sprites && sprites.getSantaFrame(lv, 2, 1);
        if (sp) blitHalfBlock(screen, sp, sx, ry, { fallbackBg: bg });
        else screen.drawText(sx, ry, `${lv}`, THEME.red, bg, 0, 2);
        screen.hits.add({
          x: sx,
          y: ry,
          w: 2,
          h: 1,
          z: 18,
          id: `santaStage-${lv}`,
          tooltip: () => `<div class="name">${G.santaLevels[lv] || `Santa Lv.${lv}`}</div><div class="line"></div>Santa stage ${lv}/14.`,
        });
        sx += 3;
      }
    } else if (ln.kind === 'dragonStrip') {
      screen.drawText(x + 2, ry, 'Stages: ', THEME.textDim, bg, 0, 9);
      let dx = x + 11;
      const seenPics = new Set();
      for (let lv = 0; lv <= Math.min(G.dragonLevels.length - 1, ln.level); lv++) {
        const dl = G.dragonLevels[lv];
        if (!dl || seenPics.has(dl.pic)) continue;
        seenPics.add(dl.pic);
        if (seenPics.size <= ln.offset) continue;
        if (seenPics.size > ln.offset+perStrip) break;
        if (dx + 3 > x + availW) break;
        const sp = sprites && sprites.getDragonFrame(dl.pic, 2, 1);
        if (sp) blitHalfBlock(screen, sp, dx, ry, { fallbackBg: bg });
        else screen.drawText(dx, ry, `${lv}`, THEME.amber, bg, 0, 2);
        screen.hits.add({
          x: dx,
          y: ry,
          w: 2,
          h: 1,
          z: 18,
          id: `dragonStage-${lv}`,
          tooltip: () => `<div class="name">${dl.name}</div><div class="line"></div>Dragon training stage ${lv}.`,
        });
        dx += 3;
      }
    } else {
      const rowBg = i%2 ? MENU.row : bg;
      const last = x+availW-2;
      const valueW = availW - 4 - (ln.extra ? 3 : 0);
      screen.fillRect(x,ry,availW,1,' ',MENU.ink,rowBg);
      if (ln.k) screen.drawText(x+2,ry,ln.k,MENU.muted,rowBg,0,availW-4);
      if (ln.v) screen.drawRight(x+2,ry,valueW,ln.v,ln.vFg,rowBg,ATTR_BOLD);
      if (ln.extra === 'tinyCookie') {
        const tcx = last-2;
        const tcHover = mouse.y === ry && mouse.x >= tcx && mouse.x < tcx + 2;
        const tcSp = sprites && sprites.getFullSprite('perfectCookie.png', 2, 1);
        if (tcSp) {
          blitHalfBlock(screen, tcSp, tcx, ry, { fallbackBg: tcHover ? THEME.bgHover : rowBg, brightness: tcHover ? 1.3 : 1.0 });
        } else {
          screen.drawText(tcx, ry, 'o', THEME.gold, tcHover ? THEME.bgHover : bg, ATTR_BOLD, 2);
        }
        screen.hits.add({
          x: tcx,
          y: ry,
          w: 2,
          h: 1,
          z: 18,
          id: 'tinyCookieEasterEgg',
          onClick: () => G.ClickTinyCookie(),
          tooltip: () => `<div class="name">Tiny Cookie</div><div class="line"></div>Wait... is that a tiny clickable cookie?`,
        });
      } else if (ln.extra === 'jumpAchievs' || ln.extra === 'jumpUpgrades') {
        const targetTab = ln.extra === 'jumpAchievs' ? 'achievs' : 'upgrades';
        screen.drawText(last-2,ry,' >',MENU.gold,rowBg,ATTR_BOLD);
        screen.hits.add({x:x+1,y:ry,w:availW-2,h:1,id:'statsJump-'+targetTab,z:18,
          onClick:()=>{state.statsTab=targetTab;state.scroll.stats=0;}});
      }
    }
  }
  if (needsBar) {
    screen.drawScrollbar(x + w - 1, y, h, state.scroll.stats, lines.length, h);
  }
}

function renderStatsCrateGrid(screen, state, rect, mode) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;
  const isUpg = mode === 'upgrades';
  const bg = hex('#120e0b');

  let curY = y;
  screen.fillRect(x, curY, w, 1, ' ', THEME.textMuted, hex('#1f1812'));
  const filterKey = isUpg ? 'statsUpgFilter' : 'statsAchFilter';
  let curFilter = state[filterKey] || (isUpg ? 'owned' : 'all');
  const filters = isUpg
    ? [
        { id: 'owned', label: 'Owned' },
        { id: 'cookie', label: 'Cookies' },
        { id: 'prestige', label: 'Heavenly' },
        ...(G.Has('Neuromancy') || G.sesame ? [{ id: 'all', label: 'All' }] : []),
      ]
    : [
        { id: 'all', label: 'Normal' },
        { id: 'won', label: 'Unlocked' },
        { id: 'locked', label: 'Locked' },
        { id: 'shadow', label: 'Shadow' },
      ];

  if (!filters.some(f=>f.id===curFilter)) curFilter = filters[0].id;
  const short = { owned:'Owned',cookie:'Food',prestige:'Stars',won:'Won',locked:'Locked',shadow:'Shadow' };
  tabs(screen,state,x,curY++,w,filters.map(f=>({...f,short:short[f.id] || 'All'})),
    curFilter,'statsFilter-'+mode+'-',id=>{
      state[filterKey] = id;
      state.scroll.stats = 0;
      state.statsSelectedId = null;
    });

  let items = [];
  if (isUpg) {
    const all = Object.values(G.UpgradesById).sort((a, b) => (a.order || 0) - (b.order || 0));
    if (curFilter === 'owned') items = all.filter((u) => u.bought && u.pool !== 'prestige' && u.pool !== 'debug');
    else if (curFilter === 'cookie') items = all.filter((u) => u.bought && u.pool === 'cookie');
    else if (curFilter === 'prestige') items = all.filter((u) => u.bought && u.pool === 'prestige');
    else items = all;
  } else {
    const all = Object.values(G.AchievementsById).sort((a, b) => (a.order || 0) - (b.order || 0));
    if (curFilter === 'shadow') items = all.filter((a) => a.pool === 'shadow' && (a.won || G.sesame));
    else if (curFilter === 'won') items = all.filter((a) => a.won && a.pool !== 'shadow' && a.pool !== 'dungeon');
    else if (curFilter === 'locked') items = all.filter((a) => !a.won && a.pool !== 'shadow' && a.pool !== 'dungeon');
    else items = all.filter((a) => a.pool !== 'shadow' && a.pool !== 'dungeon');
  }

  const totals = getStatsTotals(G);
  const count = isUpg ? G.UpgradesOwned : G.AchievementsOwned;
  const total = isUpg ? totals.normalUpgrades : totals.normalAchievs;
  section(screen,x,curY++,w,(isUpg?'Upgrades ':'Awards ')+count+' / '+total);
  const inspectH = h >= 12 ? 4 : 0;
  const crateW = 6;
  const crateH = 4; // 4x2 inner cells = 4x4 SQUARE half-block icon!
  const listH = Math.max(4, y + h - curY - inspectH);
  const cols = Math.max(1, Math.floor((w - 2) / crateW));
  const visRows = Math.max(1, Math.floor(listH / crateH));
  const totalRows = Math.ceil(items.length / cols);
  const maxScroll = Math.max(0, totalRows - visRows);
  state.scroll.stats = Math.max(0, Math.min(state.scroll.stats, maxScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: listH,
    z: 11,
    id: `statsGridScroll-${mode}`,
    onWheel: (dir) => {
      state.scroll.stats = Math.max(0, Math.min(maxScroll, state.scroll.stats + dir));
    },
  });

  if (items.length === 0) {
    screen.drawCentered(x, curY + Math.floor(listH / 2), w, 'Nothing here yet.', THEME.textDim, bg);
    return;
  }

  let hoveredItem = null;
  for (let r = 0; r < visRows; r++) {
    const rowIdx = state.scroll.stats + r;
    if (rowIdx >= totalRows) break;
    const ry = curY + r * crateH;
    for (let c = 0; c < cols; c++) {
      const idx = rowIdx * cols + c;
      if (idx >= items.length) break;
      const it = items[idx];
      const cx = x + Math.floor((w-cols*crateW)/2) + c * crateW;
      const hover = mouse.y >= ry && mouse.y < ry + crateH && mouse.x >= cx && mouse.x < cx + crateW;
      if (hover) hoveredItem = it;
      const owned = isUpg ? !!it.bought : !!it.won;
      const isShadow = !isUpg && it.pool === 'shadow';
      const isSelected = state.statsSelectedId === `${mode}:${it.id}`;

      const tileBg = hover || isSelected
        ? hex('#382b18')
        : owned
        ? (isShadow ? hex('#2b1336') : hex('#241c13'))
        : hex('#181411');
      const borderCol = hover || isSelected
        ? THEME.gold
        : owned
        ? (isShadow ? THEME.purple : hex('#9c7b41'))
        : hex('#2e2721');

      if (G.prefs.crates) {
        crate(screen,cx,ry,crateW,crateH,tileBg,borderCol);
      } else {
        screen.fillRect(cx, ry, crateW, crateH, ' ', borderCol, tileBg);
      }

      if (owned || isUpg || it.name === 'Here you go') {
        const iconSp = sprites && it.icon && sprites.getIcon(it.icon, 4, 2);
        if (iconSp) {
          blitHalfBlock(screen, iconSp, cx + 1, ry + 1, {
            fallbackBg: tileBg,
            brightness: owned ? (hover ? 1.18 : 1.05) : 0.55,
          });
        } else {
          screen.drawCentered(cx + 1, ry + 1, 4, owned ? '*' : '?', owned ? THEME.gold : THEME.textDim, tileBg);
        }
      } else {
        caption(screen,cx,ry+(screen.pixels ? 1.5 : 1),crateW,'?',0x897566,1.4);
      }

      screen.hits.add({
        x: cx,
        y: ry,
        w: crateW,
        h: crateH,
        z: 16,
        id: `crate-${mode}-${it.id}`,
        onClick: () => {
          state.statsSelectedId = `${mode}:${it.id}`;
          state.statsSelectedItem = it;
          if (isUpg) {
            if (G.Has('Neuromancy') || (G.sesame && it.pool === 'debug')) {
              it.toggle();
            }
          } else {
            if (typeof it.clickFunction === 'function') it.clickFunction();
            else if (typeof it.click === 'function') it.click();
          }
        },
        tooltip: () => safeTooltip(() => G.crateTooltip(it, 'stats')),
      });
    }
  }

  if (totalRows > visRows) {
    screen.drawScrollbar(x + w - 1, curY, listH, state.scroll.stats, totalRows, visRows);
  }

  if (inspectH > 0) {
    const iy = y + h - inspectH;
    const inspBg = hex('#1a140f');
    screen.drawBox(x, iy, w, inspectH, { fg: hex('#8a6b38'), bg: inspBg });
    panel(screen,x,iy,w,inspectH,0x281f16,0x996738);
    const target = hoveredItem || (state.statsSelectedId?.startsWith(mode+':') && items.includes(state.statsSelectedItem) ? state.statsSelectedItem : null);
    if (!target) {
      caption(screen,x+2,iy+(screen.pixels?1.5:1),w-4,'Hover for details',MENU.muted);
    } else {
      const owned = isUpg ? !!target.bought : !!target.won;
      const hidden = !isUpg && !owned && target.name !== 'Here you go';
      if (!hidden && sprites && target.icon) {
        const sp = sprites.getIcon(target.icon, 4, 2);
        if (sp) blitHalfBlock(screen, sp, x + 2, iy + 1);
      }
      const tx = (!hidden && sprites && target.icon) ? x + 7 : x + 2;
      const tw = Math.max(8, w - (tx - x) - 2);
      const title = hidden ? '??? [Locked Achievement]' : `${target.dname || target.name}  [${owned ? 'Unlocked' : 'Locked'}]`;
      const desc = hidden ? 'Unlock this achievement to reveal its description.' : stripHtml(target.ddesc || target.baseDesc || '').replace(/\s+/g, ' ').trim();
      screen.drawText(tx, iy + 1, title, hidden ? MENU.muted : MENU.gold, null, ATTR_BOLD, tw);
      screen.drawText(tx, iy + 2, desc, hidden ? MENU.muted : MENU.ink, null, 0, tw);
    }
  }
}

function renderInfoMenu(screen, state, rect) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;
  const bg = MENU.base;
  screen.fillRect(x,y,w,h,' ',MENU.ink,bg);
  banner(screen,state,rect,'Info   v'+G.version,'closeInfoMenu',()=>G.ShowMenu(''));
  const listY = y+3, listH = h-3, availW = w-5;
  const source = G.updateLog || '';
  if (state._infoCache?.w !== availW || state._infoCache.source !== source) {
    const lines = [];
    const headings = [];
    const blocks = source.replace(/<div class="section">.*?<\/div>/gi,'')
      .split(/<div class="title">([\s\S]*?)<\/div>/gi);
    blocks.forEach((part,i)=>{
      if (i%2) {
        headings.push(lines.length);
        const title = stripHtml(part);
        const formatted = wrapTextLines(title,availW,5);
        for (const text of formatted) lines.push({heading:text});
      } else {
        const parsed = parseRichHtml(part,availW);
        lines.push(...parsed);
      }
    });
    state._infoCache = {w:availW,source,lines,headings};
  }
  const { lines, headings } = state._infoCache;
  const totalLines = lines.length + (G.HasAchiev('Olden days') ? 0 : 2);
  const maxScroll = Math.max(0, totalLines - listH);
  state.scroll.info = Math.max(0, Math.min(state.scroll.info, maxScroll));

  screen.hits.add({
    x,
    y: listY,
    w,
    h: listH,
    z: 11,
    id: 'infoScrollArea',
    onWheel: (dir) => {
      state.scroll.info = Math.max(0, Math.min(maxScroll, state.scroll.info + dir * 3));
    },
  });

  const start = state.scroll.info;
  const history = headings[1] || 0;
  const links = [{id:'about',label:'About'}, {id:'updates',label:'Updates'}, {id:'end',label:'Oldest'}];
  const active = start===maxScroll && maxScroll>0 ? 'end' : start>=history && history>0 ? 'updates' : 'about';
  tabs(screen,state,x,y+2,w,links,active,'infoSection-',id=>{
    state.scroll.info = id==='end' ? maxScroll : id==='updates' ? history : 0;
  });
  for (let i=0; i<listH && start+i<lines.length; i++) {
    const line = lines[start+i];
    if (line.heading) section(screen,x,listY+i,w-1,line.heading);
    else drawRichLines(screen,[line],x+2,listY+i,availW,1,bg);
  }

  if (!G.HasAchiev('Olden days')) {
    const madLineIdx = lines.length + 1;
    const visRow = madLineIdx - state.scroll.info;
    if (visRow >= 0 && visRow < listH) {
      const my = listY + visRow;
      const mx = x + availW - 18;
      button(screen,state,mx, my, 18, '* Madeleine...', {
        id: 'oldenDaysEgg',
        z: 18,
        hover: mouse.y === my && mouse.x >= mx && mouse.x < mx + 18,
        fg: THEME.amber,
        onClick: () => G.Win('Olden days'),
        tooltip: () => `<div class="name">Forgotten Madeleine</div><div class="line"></div>DashNet Farms remembers. Click it!`,
      });
    }
  }

  if (totalLines > listH) {
    screen.drawScrollbar(x + w - 1, listY, listH, state.scroll.info, totalLines, listH);
  }
}

module.exports = { lumpFrames, renderMiddlePanel, getPendingPrestige };
