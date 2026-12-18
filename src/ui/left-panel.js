'use strict';

/**
 * Left Panel Renderer (Authentic Cookie Clicker Aesthetic & Vibe):
 * - Vertical striped wallpaper + soft edge vignette matching Game.bgType / Season / Grandmapocalypse
 * - Dual counter-rotating golden sunburst rays behind the Big Cookie
 * - Falling Cookie Shower particles scaled by CpS (prefs.particles)
 * - Recessed dark-velvet Bakery Name ribbon & Cookie Counter banner
 * - Real decoded `perfectCookie.png` with spring-physics click squish/bounce, orbiting cursors,
 *   parabolic flying crumbs, and rising `+N` numbers
 * - Real decoded `wrinkler.png` / `shinyWrinkler.png` / `winterWrinkler.png` orbiting the cookie
 * - Dual-layer animated rising Milk waves in exact flavor colors
 * - Real decoded `santa.png` & `dragon.png` corner portraits + framed Special Popup
 */

const {
  THEME,
  rgb,
  hex,
  lerpColor,
  ATTR_BOLD,
  ATTR_DIM,
  ATTR_ITALIC,
  stringDisplayWidth,
  truncateText,
} = require('../tui/screen');
const { blitHalfBlock } = require('../tui/sprites');
const { caption, crate, button, panel } = require('./menu-style');
const {
  fmt,
  fmtSeconds,
  safeTooltip,
  getMilkVisual,
  getBackgroundTheme,
  getSugarLumpTypeName,
  getSugarLumpColor,
} = require('./helpers');
const { stripHtml } = require('../tui/richtext');

function paintStripedWallpaperWithRays(screen, x, y, w, h, bgTheme, cookieCx, cookieCy, opts) {
  const { fancy = true, hasFrenzy = false, hasClot = false, wrath = 0 } = opts;
  const now = Date.now();
  const rot1 = (now / 4200) % (Math.PI * 2);
  const rot2 = -(now / 6500) % (Math.PI * 2);
  const rayColor = hasFrenzy
    ? hex('#ffe680')
    : hasClot
    ? hex('#ff4d4d')
    : wrath >= 2
    ? hex('#ff5252')
    : bgTheme.ray;

  for (let row = y; row < y + h; row++) {
    for (let col = x; col < x + w; col++) {
      // 1. Alternating 2-cell vertical wallpaper stripes (bgBlue.jpg feel)
      const relX = col - x;
      const isStripe = Math.floor(relX / 2) % 2 === 0;
      let cellBg = isStripe ? bgTheme.stripe : bgTheme.base;

      // 2. Soft horizontal edge vignette (blackGradientLeft.png feel)
      const edgeNorm = Math.abs((relX / Math.max(1, w - 1)) * 2 - 1); // 0 at center, 1 at edge
      const vigStrength = Math.pow(edgeNorm, 2.2) * 0.62;
      if (vigStrength > 0.02) {
        cellBg = lerpColor(cellBg, bgTheme.vignette, vigStrength);
      }

      // 3. Rotating sunburst rays radiating from behind the Big Cookie
      if (fancy) {
        const dx = col - cookieCx;
        const dy = (row - cookieCy) * 2.0; // aspect compensation
        const dist = Math.sqrt(dx * dx + dy * dy);
        const maxDist = Math.max(10, w * 0.68);
        if (dist < maxDist) {
          const ang = Math.atan2(dy, dx);
          const falloff = Math.pow(1 - dist / maxDist, 1.5);
          const wave1 = Math.pow(Math.max(0, Math.sin(ang * 8 + rot1)), 3);
          const wave2 = Math.pow(Math.max(0, Math.sin(ang * 12 + rot2)), 4) * 0.65;
          const coreGlow = dist < maxDist * 0.45 ? (1 - dist / (maxDist * 0.45)) * 0.35 : 0;
          const intensity = Math.min(0.68, (wave1 * 0.28 + wave2 * 0.20 + coreGlow) * falloff * (hasFrenzy ? 1.45 : 1.0));
          if (intensity > 0.03) {
            cellBg = lerpColor(cellBg, rayColor, intensity);
          }
        }
      }

      screen.setCell(col, row, ' ', THEME.text, cellBg, 0);
    }
  }
}

function paintCookieShower(screen, state, x, y, w, milkTopY) {
  const G = state.runtime.Game;
  if (!G.prefs.notScary && G.elderWrath >= 2) return;
  const count = G.cookiesPs >= 1000 ? 16 : G.cookiesPs >= 500 ? 10 : G.cookiesPs >= 50 ? 6 : G.cookiesPs > 0 ? 3 : 0;
  for (let i = 0; i < count; i++) {
    const col = x + ((i * 19 + 5) % (w - 3));
    const t = G.T / (4 + i % 4) + i * 7;
    const row = y + 4 + (t % Math.max(1, milkTopY - y - 5));
    const crumb = state.sprites.getSprite('smallCookies.png', (i % 8) * 64, 0, 64, 64, 2, 1);
    blitHalfBlock(screen, crumb, col, row, { alphaScale: i % 3 === 0 ? 0.8 : 0.52 });
  }
}

function paintDualLayerMilk(screen, state, rect, milk, rows) {
  const { x, y, w, h } = rect;
  const G = state.runtime.Game;
  const tileSize = Math.max(24, rows + 2);
  const tile = state.sprites.getFullSprite(milk.pic, tileSize * 2, tileSize);
  if (!tile) {
    screen.fillRect(x, y + h - rows, w, rows, ' ', milk.color, milk.color);
    return;
  }
  for (const back of [true, false]) {
    const time = G.T * (back ? -0.075 : 0.125);
    const top = y + h - rows + (back ? -0.35 : 0.1) + 0.32 * Math.sin(time / 3);
    const start = x + (time % tile.width) - tile.width;
    for (let dx = start; dx < x + w; dx += tile.width) {
      blitHalfBlock(screen, tile, dx, top, { alphaScale: back ? 0.6 : 0.94, brightness: back ? 0.72 : 1 });
    }
  }
}

function cursorPose(i, tick, fancy) {
  const ring = Math.floor(i / 50);
  const phase = (i + ring * 12) % 25 * Math.PI * 2 / 25;
  const wave = fancy ? Math.sin(tick * 0.025 + phase) : 0;
  const poke = wave > 0.997 ? 6 : wave > 0.994 ? 2 : 0;
  const breath = fancy ? Math.sin((ring + tick * 0.01) * Math.PI / 2) * 4 : 0;
  // The engine rotates the canvas cumulatively, starting with a 1.5-slot offset.
  const angle = ((i % 50 + 1.5 + ring / 2) * 7.2 - (fancy ? tick * 0.1 : 0)) * Math.PI / 180;
  return { ring, angle, distance: 140 + ring * 16 + breath - poke, poke };
}

function drawHands(screen, state, cx, cy, diameter, areaTop, bottom, w) {
  const G = state.runtime.Game;
  const hd = !!screen.pixels;
  const scale = diameter / 256;
  const side = hd ? Math.max(1.5, Math.round(26 * scale * 2) / 2) : 4;
  const step = hd ? 1 : Math.max(2, Math.ceil(50 * 3.8 / (2 * Math.PI * 140 * scale)));
  const rings = hd ? Math.max(1, Math.floor((w / scale / 2 - 124) / 16)) : 2;
  const amount = Math.min(G.Objects.Cursor.amount, Math.min(w < 32 ? 2 : 5, rings) * 50);
  screen.pushClip(0, areaTop, w, bottom - areaTop);
  for (let i = 0; i < amount; i++) {
    if ((i % 50) % step || (!hd && i % 50 > 50 - step)) continue;
    const { ring, angle, distance, poke } = cursorPose(i, G.T, G.prefs.fancy);
    const radius = hd ? distance * scale : diameter / 2 + 2 + ring * 3.4 + (distance - 140 - ring * 16) * 0.19;
    const px = cx + Math.cos(angle) * 16 * scale - Math.sin(angle) * radius - side / 2;
    const ratio = hd ? screen.pixels.cw / screen.pixels.ch : 0.5;
    const py = cy + (Math.sin(angle) * 16 * scale + Math.cos(angle) * radius - side / 2) * ratio;
    const hand = state.sprites.getRotatedSprite('cursor.png', 0, 0, 32, 32, side, side * ratio, angle);
    blitHalfBlock(screen, hand, px, py, {
      brightness: hd ? 1 : 1.35, alphaScale: G.hasBuff('Dragonflight') ? 0.35 : 1,
      tint: poke ? [255, 198, 65, 0.42] : null,
    });
  }
  screen.popClip();
}

function renderLeftPanel(screen, state, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;

  screen.pushClip(x, y, w, h);

  const bgTheme = getBackgroundTheme(G);
  const milkVis = getMilkVisual(G);
  const hasClot = !!(G.hasBuff('Clot') || G.hasBuff('Elder frenzy'));
  const hasFrenzy = !hasClot && ['Frenzy', 'Click frenzy', 'Dragonflight', 'Dragon Harvest'].some(key => G.hasBuff(key));
  const intro = G.ReincarnateTimer ? G.ReincarnateTimer / G.ReincarnateDuration : 1;

  // Estimate cookie center first so sunburst rays center directly behind the cookie!
  const hasSpecialTabs = G.specialTabs && G.specialTabs.length > 0;
  const activeBuffs = Object.values(G.buffs || {});
  const topUsed = 4;
  const bottomReserved = hasSpecialTabs ? 5 : 2;
  const cookieAreaTop = y + topUsed;
  const cookieAreaH = Math.max(8, y + h - bottomReserved - cookieAreaTop);
  const cookieCx = x + Math.floor(w / 2);
  const cookieCy = cookieAreaTop + Math.floor(cookieAreaH / 2);

  // 1. Textured vertical-striped wallpaper + edge vignette + rotating golden sunburst rays!
  paintStripedWallpaperWithRays(screen, x, y, w, h, bgTheme, cookieCx, cookieCy, {
    fancy: !!G.prefs.fancy,
    hasFrenzy,
    hasClot,
    wrath: G.prefs.notScary ? 0 : G.elderWrath,
  });

  if (screen.pixels || bgTheme.pic.startsWith('grandmas') || bgTheme.pic === 'bgMoney' || G.bgType) {
    const bg = sprites.getFullSprite(bgTheme.pic + '.jpg', 52, 26);
    for (let tx = x; tx < x + w; tx += 52)
      for (let ty = y; ty < y + h; ty += 26)
        blitHalfBlock(screen, bg, tx, ty, { alphaScale: 0.58, brightness: 0.78 });
  }
  if (hasFrenzy || hasClot) {
    const glow = sprites.getFullSprite(hasClot ? 'shineRed.png' : 'shineGold.png', w, Math.ceil(w / 2));
    blitHalfBlock(screen, glow, x, cookieCy - Math.floor(w / 4), {
      silhouette: hasClot ? 0xff4533 : 0xffca42, alphaScale: 0.65 + Math.sin(G.T * 0.16) * 0.17,
    });
  }

  // 2. Dual-layer undulating rising Milk Wave
  const milkRows = G.prefs.milk && G.milkProgress > 0
    ? Math.max(2, Math.min(Math.floor(h * 0.44), Math.round(G.milkH * h * (1 - (1 - intro) ** 2)) + 1))
    : 0;
  const milkTopY = y + h - milkRows;

  // 3. Falling Cookie Shower particles (behind the cookie, above wallpaper)
  if (G.prefs.particles) {
    paintCookieShower(screen, state, x, y, w, milkTopY);
  }

  let curY = y;

  // 4. Bakery Name Ribbon (dark translucent velvet banner centered over wallpaper)
  const bakeryLabel = `${G.bakeryName}'s bakery`;
  const nameHover = mouse.y === curY && mouse.x >= x + 2 && mouse.x < x + w - 2;
  const nameBg = nameHover ? hex('#2c1d11') : lerpColor(bgTheme.vignette, hex('#000000'), 0.45);
  const ribX = x + 2;
  const ribW = Math.max(10, w - 4);
  screen.drawPlate(ribX,curY,ribW,nameBg,nameHover ? 0.84 : 0.60);
  caption(screen,ribX+1,curY,ribW-2,bakeryLabel,nameHover ? THEME.textBright : 0xf5e6cc);
  screen.hits.add({
    x: ribX,
    y: curY,
    w: ribW,
    h: 1,
    z: 18,
    id: 'bakeryName',
    onClick: () => G.bakeryNamePrompt(),
    tooltip: () => `<div class="name">${bakeryLabel}</div><div class="line"></div>Click to rename your bakery.`,
  });
  curY++;

  // 5. Iconic Full-Bleed Dark Cookie Counter Banner
  const counterBg = lerpColor(bgTheme.vignette, hex('#000000'), 0.55);
  const cookieCountStr = `${fmt(runtime, G.cookies)}${w < 28 ? "" : " cookies"}`;
  const cpsVal = G.cookiesPs * (1 - G.cpsSucked);
  const cpsStr = w < 32 ? `${fmt(runtime, cpsVal, 1)}/s` : `per second : ${fmt(runtime, cpsVal, 1)}`;
  let cpsColor = hex('#d0dce8');
  if (G.cpsSucked > 0) cpsColor = THEME.red;
  if (hasFrenzy) cpsColor = THEME.gold;
  else if (hasClot) cpsColor = THEME.red;
  if (G.hasBuff('Click frenzy')) cpsColor = THEME.cyan;

  screen.drawPlate(x,curY,w,counterBg,0.57);
  screen.drawPlate(x,curY+1,w,counterBg,0.57);
  caption(screen,x+1,curY,w-2,cookieCountStr,THEME.textBright,G.prefs.monospace ? 1 : 1.12);
  caption(screen,x+1,curY+1,w-2,cpsStr,cpsColor);
  curY += 2;

  // 6. Active Buffs Row (real miniature `icons.png` crates + timers floating right under counter, 1:1 with #buffs!)
  if (activeBuffs.length > 0) {
    let bx = x + w - 1;
    const by = curY + 1;
    for (const buff of activeBuffs) {
      const secs = Math.ceil((buff.time || 0) / G.fps);
      const isBad = buff.name === 'Clot' || buff.name === 'Cursed finger' || buff.name === 'Ruin' || (buff.multCpS && buff.multCpS < 1);
      const timeTxt = fmtSeconds(secs);
      const pillW = Math.min(w - 2, Math.max(9, timeTxt.length + 5));
      bx -= pillW;
      if (bx < x + 1) break;
      const bHover = mouse.y >= by && mouse.y < by + 2 && mouse.x >= bx && mouse.x < bx + pillW;
      const pillBg = bHover ? THEME.bgHover : isBad ? hex('#4d1414') : hex('#2e2612');
      const borderCol = isBad ? THEME.red : THEME.gold;

      screen.drawPlate(bx,by,pillW,pillBg);
      screen.drawPlate(bx,by+1,pillW,pillBg);
      const iconSp = sprites && buff.icon && sprites.getIcon(buff.icon, 4, 2);
      if (iconSp) {
        blitHalfBlock(screen, iconSp, bx, by);
      }
      const nameShort = truncateText(buff.dname || buff.name, Math.max(4, pillW - 5));
      screen.drawOverlayText(bx+4,by,nameShort,borderCol,pillW-4);
      screen.drawOverlayText(bx+4,by+1,timeTxt,THEME.textBright,pillW-4);

      screen.hits.add({
        x: bx,
        y: by,
        w: pillW,
        h: 2,
        z: 19,
        id: `buff-${buff.name}`,
        tooltip: () => `<div class="name">${buff.dname || buff.name}</div><div class="line"></div>${buff.desc || ''}<br><small>${fmtSeconds(secs)} remaining</small>`,
      });
      bx -= 1;
    }
  }

  // 8. REAL DECODED `perfectCookie.png` BIG COOKIE (with hover swell, spring bounce & 1:1 orbiting cursors!)
  const baseDiamH = Math.max(6, Math.min(18, Math.floor(cookieAreaH * 0.70), Math.floor((w - 10) / 2)));
  const baseW = baseDiamH * 2;
  const baseLeft = Math.round(cookieCx - baseW / 2);
  const baseTop = Math.round(cookieCy - baseDiamH / 2);
  const cookieHover =
    mouse.x >= baseLeft && mouse.x < baseLeft + baseW &&
    mouse.y >= baseTop && mouse.y < baseTop + baseDiamH;

  const scale = G.prefs.wobbly ? runtime.stepCookieSpring(cookieHover, mouse.down) : 1;
  const { cw, ch } = screen.pixels || { cw: 1, ch: 2 };
  const resting = Math.min(baseW * cw, baseDiamH * ch);
  const desired = resting * scale * (1 - (1 - intro) ** 3);
  const diameter = screen.pixels ? Math.max(2, Math.round(desired / 2) * 2) : Math.max(1, Math.round(desired * 4) / 4);
  const frame = screen.pixels ? diameter : Math.ceil((baseW + 2) / 4) * 4;
  const cookieLeft = cookieCx - frame / (2 * cw);
  const cookieTop = cookieCy - frame / (2 * ch);

  // Subtle drop shadow behind the Big Cookie when Fancy graphics are ON (1:1 with main.js:15499)
  if (G.prefs.fancy && sprites) {
    const shadowSp = sprites.getScaledDisc('cookieShadow.png', diameter, frame, screen.pixels);
    blitHalfBlock(screen, shadowSp, cookieLeft, cookieTop + (screen.pixels ? 0.4 : 1), { alphaScale: 0.55 });
  }

  // Blit the ACTUAL Cookie Clicker `perfectCookie.png` sprite!
  const cookieSprite = sprites && sprites.getScaledDisc('perfectCookie.png', diameter, frame, screen.pixels);
  if (cookieSprite) {
    blitHalfBlock(screen, cookieSprite, cookieLeft, cookieTop, {
      brightness: (cookieHover ? 1.08 : 1) * (hasFrenzy ? 1.23 : 1),
      alphaScale: Math.min(1, intro * 3),
      tint: hasClot ? [240, 20, 18, 0.35] : hasFrenzy ? [255, 200, 40, 0.20] :
        G.prefs.notScary ? null : G.elderWrath >= 3 ? [190, 40, 40, 0.22] : G.elderWrath >= 1 ? [160, 50, 50, 0.08] : null,
    });
  }

  if (G.prefs.cursors && G.Objects.Cursor.amount && w >= 20 && intro > 0.35) {
    drawHands(screen, state, cookieCx, cookieCy, resting / cw, cookieAreaTop, y + h, w);
  }

  screen.hits.add({
    x: baseLeft,
    y: baseTop,
    w: baseW,
    h: baseDiamH,
    z: 14,
    id: 'bigCookie',
    onClick: (ev) => runtime.clickCookie(ev.x, ev.y),
    onWheel: (dir, ev) => {
      // 1:1 Trigger finger challenge mode (ascensionMode == 2): scrolling on Big Cookie clicks it!
      if (G.ascensionMode === 2) {
        runtime.clickCookie(ev.x, ev.y);
      }
    },
    // No hover tooltip on Big Cookie (1:1 with real Cookie Clicker!)
  });

  // 9. REAL DECODED WRINKLERS (`wrinkler.png` / `shinyWrinkler.png` / `winterWrinkler.png`)!
  const activeWrinklers = (G.wrinklers || []).filter((wr) => wr.phase > 0);
  if (activeWrinklers.length > 0) {
    const maxW = G.getWrinklersMax ? G.getWrinklersMax() : 10;
    const isWinter = G.season === 'christmas';
    const now = Date.now();
    for (const wr of activeWrinklers) {
      const wiggle = G.prefs.fancy ? Math.sin(now / 260 + wr.id * 1.4) * 0.07 : 0;
      const ang = ((wr.id / Math.max(1, maxW)) * Math.PI * 2) - Math.PI / 2 + wiggle;
      const distX = resting / (2 * cw) + 1.8 + (1 - wr.close) * 3.5;
      const distY = resting / (2 * ch) + 1.0 + (1 - wr.close) * 1.8;
      const wrW = 4;
      const wrH = 3;
      const wx = Math.max(x, Math.min(x + w - wrW, Math.round(cookieCx + Math.cos(ang) * distX - wrW / 2)));
      const wy = Math.max(cookieAreaTop, Math.min(y + h - 4, Math.round(cookieCy + Math.sin(ang) * distY - wrH / 2)));

      const isShiny = wr.type === 1;
      const wFile = isShiny ? 'shinyWrinkler.png' : isWinter ? 'winterWrinkler.png' : 'wrinkler.png';
      const wrSprite = sprites && sprites.getFullSprite(wFile, wrW, wrH);
      const wHover = mouse.x >= wx && mouse.x < wx + wrW && mouse.y >= wy && mouse.y < wy + wrH;

      if (wrSprite) {
        blitHalfBlock(screen, wrSprite, wx, wy, {
          brightness: wHover ? 1.25 : 1.0,
          tint: wr.hurt > 0.15 ? [255, 60, 60, 0.55] : isShiny ? [255, 225, 110, 0.20] : null,
        });
      } else {
        screen.drawText(wx, wy, isShiny ? '*W*' : '~W~', isShiny ? THEME.gold : THEME.red, hex('#3b1822'), ATTR_BOLD, 3);
      }

      // Tiny damage indicator when partially poked
      if (wr.hp < (isShiny ? G.wrinklerHP * 3 : G.wrinklerHP) - 0.1) {
        const pips = '+'.repeat(Math.max(1, Math.ceil(wr.hp)));
        screen.drawOverlayText(wx, wy + wrH - 1, pips, isShiny ? THEME.gold : THEME.red, wrW);
      }

      screen.hits.add({
        x: wx,
        y: wy,
        w: wrW,
        h: wrH,
        z: 24,
        id: `wrinkler-${wr.id}`,
        onClick: (ev) => runtime.clickWrinkler(wr, ev.ctrl, ev.x, ev.y),
        tooltip: () => {
          const title = isShiny ? 'Shiny Wrinkler' : 'Wrinkler';
          const sucked = G.Has('Wrinkler X-ray') || G.sesame
            ? `<br>Sucked: <b>${fmt(runtime, wr.sucked)}</b> cookies`
            : `<br>Withers 5% CpS — bursts for <b>&gt;110%</b> cookies when popped!`;
          return `<div class="name">${title} #${wr.id + 1}</div><div class="line"></div>HP: <b>${wr.hp.toFixed(1)}</b>${sucked}<br><small>Click repeatedly to pop!</small>`;
        },
      });
    }
  }

  // 10. Paint Rising Dual-Layer Milk Wave over bottom of cookie area (so cookie dunks into milk!)
  if (milkRows > 0) {
    paintDualLayerMilk(screen, state, rect, milkVis, milkRows);
  }

  // 11. Flying Golden Crumb Particles & Floating `+N` Click Numbers!
  const now = Date.now();
  screen.pushClip(x, cookieAreaTop, w, y + h - 1 - cookieAreaTop);
  for (const c of runtime.getActiveCrumbParticles()) {
    const dt = Math.max(0, now - c.createdAt) / 100;
    const cx = c.x + c.vx * dt, cy = c.y + c.vy * dt + 0.18 * dt * dt;
    screen.drawOverlayText(cx, cy, c.ch, dt > 4 ? 0xb8833e : 0xffd87a, 1, Math.min(1, (7.5 - dt) / 3));
  }
  // Keep the newest amount at the click and stack overlapping older ones.
  const labels = [];
  const particles = runtime.getActiveClickParticles();
  for (let i = particles.length - 1; i >= 0; i--) {
    const p = particles[i];
    const age = Math.max(0, now - p.createdAt) / 1050;
    const width = Math.min(w - 2, stringDisplayWidth(p.text));
    const px = Math.max(x + 1, Math.min(x + w - width - 1,
      (p.x ?? cookieCx) + (p.vx || 0) * age * 5 - width / 2));
    let py = (p.y ?? cookieCy) - age * 5.2;
    for (const other of labels) {
      if (px < other.right && px + width > other.left && Math.abs(py - other.top) < 1) {
        py = other.top - 1;
      }
    }
    if (py < cookieAreaTop) continue;
    labels.push({ left: px, right: px + width, top: py });
    const fg = lerpColor(THEME.textBright, 0xffcf77, age);
    screen.drawOverlayText(px, py, p.text, fg, width, Math.min(1, (1 - age) / 0.32));
  }
  screen.popClip();

  // 12. Real Decoded Santa & Krumblor Dragon Corner Portraits (bottom-left above footer!)
  if (hasSpecialTabs) {
    let sx = x + 1;
    const tabW = 8;
    const tabH = 4;
    const sy = Math.max(cookieAreaTop + 2, y + h - tabH - 1);

    for (const tab of G.specialTabs) {
      const isSelected = G.specialTab === tab;
      const hover = mouse.x >= sx && mouse.x < sx + tabW && mouse.y >= sy && mouse.y < sy + tabH;
      const frameBg = isSelected ? hex('#362916') : hover ? hex('#2b2012') : hex('#1a140d');
      const frameFg = isSelected ? THEME.gold : hover ? THEME.borderBright : THEME.borderWood;

      crate(screen,sx,sy,tabW,tabH,frameBg,frameFg);
      const sp = tab === 'dragon'
        ? sprites && sprites.getDragonFrame(G.dragonLevels[G.dragonLevel].pic, tabW - 2, tabH - 2)
        : sprites && sprites.getSantaFrame(G.santaLevel, tabW - 2, tabH - 2);
      if (sp) {
        blitHalfBlock(screen, sp, sx + 1, sy + (screen.pixels ? 0.55 : 1), { brightness: hover || isSelected ? 1.15 : 1.0 });
      }
      const badgeTxt = tab === 'dragon' ? `Lv${G.dragonLevel}` : `Lv${G.santaLevel}`;
      caption(screen,sx+1,sy+tabH-(screen.pixels ? 1.35 : 1),tabW-2,badgeTxt,THEME.gold);

      screen.hits.add({
        x: sx,
        y: sy,
        w: tabW,
        h: tabH,
        z: 28,
        id: `specialTab-${tab}`,
        onClick: () => {
          if (G.specialTab === tab) {
            G.ToggleSpecialMenu(0);
          } else {
            G.specialTab = tab;
            G.ToggleSpecialMenu(1);
          }
        },
        tooltip: () =>
          tab === 'dragon'
            ? `<div class="name">${G.dragonLevels[G.dragonLevel].name}</div><div class="line"></div>Click to manage Krumblor, pet, train, and set Dragon Auras.`
            : `<div class="name">${G.santaLevels[G.santaLevel]}</div><div class="line"></div>Click to evolve Santa and unlock festive upgrades.`,
      });
      sx += tabW + 1;
    }
  }

  // 13. Subtle Bottom-Left Version Number (1:1 with Cookie Clicker's `#versionNumber`!)
  const footerY = y + h - 1;
  const footerFg = milkRows > 0 ? THEME.textBright : THEME.textMuted;
  screen.drawOverlayText(x + 1, footerY, `v. ${G.version}`, footerFg, Math.min(12, w - 2));

  // Cursors live around the cookie. Keep their level action off the
  // purchase card, including in compact mode, and put the cost in the tip.
  const cursors = G.Objects.Cursor;
  if (G.canLumps() && cursors.amount > 0) {
    const title = (w >= 28 ? 'Cursor ' : '') + 'lvl ' + cursors.level;
    const width = Math.min(w-11, title.length+2);
    const left = x+w-width-1;
    screen.drawButton(left,footerY,width,title,{
      id:'lvlBld-0', z:19, overlay:true, disabled:G.lumps < cursors.level+1,
      hover:mouse.y === footerY && mouse.x >= left && mouse.x < left+width,
      fg:G.lumps >= cursors.level+1 ? THEME.lump : 0xc5bdb6, bg:0x140f0c,
      onClick:()=>cursors.levelUp(), tooltip:()=>safeTooltip(()=>cursors.levelTooltip()),
    });
  }

  // 14. Interactive Special Popup Overlay (Santa / Dragon)
  if (G.specialTab && G.specialTabs && G.specialTabs.includes(G.specialTab)) {
    renderSpecialPopup(screen, state, rect);
  }

  screen.popClip();
}

function renderSpecialPopup(screen, state, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const popW = rect.w - 2;
  const isDragon = G.specialTab === 'dragon';
  const hasAura1 = isDragon && G.dragonLevel >= 5;
  const hasAura2 = isDragon && G.dragonLevel >= 27;
  const canPet = isDragon && G.dragonLevel >= 4 && G.Has('Pet the dragon');

  const popH = isDragon ? (hasAura1 ? 11 : 9) : 8;
  const px = rect.x + 1;
  const py = Math.max(rect.y + 3, rect.y + rect.h - popH - 5);

  const title = isDragon ? G.dragonLevels[G.dragonLevel].name : G.santaLevels[G.santaLevel];
  const modalBg = hex('#14100d');
  screen.drawBox(px, py, popW, popH, {
    fg: THEME.borderGold,
    bg: modalBg,
    title: truncateText(title, popW - 8),
    titleFg: THEME.gold,
    double: true,
  });

  if (screen.pixels) {
    panel(screen,px,py,popW,popH,0x251b14,0xb98845);
    caption(screen,px+1,py+0.22,popW-5,title,THEME.gold);
  }
  screen.hits.add({ x: px, y: py, w: popW, h: popH, z: 58, id: 'specialPopupBg', onClick: () => {} });

  button(screen, state, px + popW - 4, py, 3, 'x', {
    id: 'specialPopupClose',
    z: 62,
    hover: mouse.y === py && mouse.x >= px + popW - 4 && mouse.x < px + popW - 1,
    fg: THEME.red,
    bg: modalBg,
    onClick: () => G.ToggleSpecialMenu(0),
  });

  // Portrait sprite in top-left of popup (clickable to pet dragon!)
  const portW = 8;
  const portH = 4;
  const portSprite = isDragon
    ? sprites && sprites.getDragonFrame(G.dragonLevels[G.dragonLevel].pic, portW, portH)
    : sprites && sprites.getSantaFrame(G.santaLevel, portW, portH);
  if (portSprite) {
    blitHalfBlock(screen, portSprite, px + 2, py + 1);
  }
  if (canPet) {
    screen.hits.add({
      x: px + 2,
      y: py + 1,
      w: portW,
      h: portH,
      z: 62,
      id: 'petDragonPortrait',
      onClick: () => G.ClickSpecialPic(),
      tooltip: () => `<div class="name">Pet Krumblor!</div><div class="line"></div>Click Krumblor to pet him for a chance at rare Dragon drops!`,
    });
  }

  const infoX = px + portW + 3;
  const infoW = Math.max(10, popW - portW - 5);

  if (isDragon) {
    const level = G.dragonLevels[G.dragonLevel];
    screen.drawText(infoX, py + 1, `Stage ${G.dragonLevel}/${G.dragonLevels.length - 1}`, THEME.amber, null, ATTR_BOLD, infoW);
    screen.drawText(infoX, py + 2, level.name, THEME.textBright, null, 0, infoW);

    if (canPet) {
      button(screen, state, infoX, py + 3, infoW, '+ Pet Dragon', {
        id: 'petDragon',
        z: 62,
        hover: mouse.y === py + 3 && mouse.x >= infoX && mouse.x < infoX + infoW,
        fg: THEME.pink,
        onClick: () => G.ClickSpecialPic(),
      });
    }

    let rowY = py + 5;
    if (hasAura1) {
      const a1 = G.dragonAuras[G.dragonAura] || G.dragonAuras[0];
      const a1w = hasAura2 ? Math.floor((popW - 5) / 2) : popW - 4;
      button(screen, state, px + 2, rowY, a1w, `* ${a1.dname || a1.name}`, {
        id: 'dragonAura1',
        z: 62,
        hover: mouse.y === rowY && mouse.x >= px + 2 && mouse.x < px + 2 + a1w,
        fg: THEME.cyan,
        onClick: () => G.SelectDragonAura(0),
        tooltip: () => `<div class="name">${a1.dname || a1.name}</div><div class="line"></div>${a1.desc || ''}<br><small>Click to change primary Dragon Aura.</small>`,
      });
      if (hasAura2) {
        const a2 = G.dragonAuras[G.dragonAura2] || G.dragonAuras[0];
        const a2x = px + 3 + a1w;
        const a2w = popW - 4 - a1w - 1;
        button(screen, state, a2x, rowY, a2w, `* ${a2.dname || a2.name}`, {
          id: 'dragonAura2',
          z: 62,
          hover: mouse.y === rowY && mouse.x >= a2x && mouse.x < a2x + a2w,
          fg: THEME.purple,
          onClick: () => G.SelectDragonAura(1),
          tooltip: () => `<div class="name">${a2.dname || a2.name}</div><div class="line"></div>${a2.desc || ''}<br><small>Click to change secondary Dragon Aura.</small>`,
        });
      }
      rowY += 2;
    }

    if (G.dragonLevel < G.dragonLevels.length - 1) {
      const canAfford = !!level.cost();
      const costText = stripHtml(level.costStr());
      screen.drawText(px + 2, rowY, `Sacrifice: ${costText}`, canAfford ? THEME.green : THEME.textMuted, null, 0, popW - 4);
      rowY++;
      button(screen, state, px + 2, rowY, popW - 4, stripHtml(level.action), {
        id: 'upgradeDragon',
        z: 62,
        hover: mouse.y === rowY && mouse.x >= px + 2 && mouse.x < px + popW - 2,
        disabled: !canAfford,
        fg: canAfford ? THEME.gold : THEME.textDim,
        onClick: () => G.UpgradeDragon(),
      });
    } else {
      screen.drawCentered(px + 2, rowY, popW - 4, stripHtml(level.action), THEME.gold, null, ATTR_ITALIC);
    }
  } else {
    screen.drawText(infoX, py + 1, `Santa Lv.${G.santaLevel} / 14`, THEME.red, null, ATTR_BOLD, infoW);
    screen.drawText(infoX, py + 2, G.santaLevels[G.santaLevel], THEME.textBright, null, 0, infoW);
    if (G.santaLevel < 14) {
      const cost = Math.pow(G.santaLevel + 1, G.santaLevel + 1);
      const canAfford = G.cookies >= cost;
      screen.drawText(px + 2, py + 5, `Sacrifice: ${fmt(runtime, cost)} cookies`, canAfford ? THEME.green : THEME.red, null, 0, popW - 4);
      button(screen, state, px + 2, py + 6, popW - 4, 'Evolve Santa!', {
        id: 'upgradeSanta',
        z: 62,
        hover: mouse.y === py + 6 && mouse.x >= px + 2 && mouse.x < px + popW - 2,
        disabled: !canAfford,
        fg: canAfford ? THEME.gold : THEME.textDim,
        onClick: () => G.UpgradeSanta(),
      });
    } else {
      screen.drawCentered(px + 2, py + 5, popW - 4, 'Santa is at final form!', THEME.gold, null, ATTR_BOLD);
    }
  }
}

module.exports = { renderLeftPanel, cursorPose };
