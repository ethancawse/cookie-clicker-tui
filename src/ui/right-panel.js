'use strict';

/**
 * Right Panel Renderer (Authentic Cookie Clicker Store Aesthetic):
 * - Warm carved header ("Store")
 * - Real `icons.png` Square Crate Shelves for Switches, Research, Vault, and Upgrades!
 *   (Glowing gold/bronze bevel when affordable, darkened recessed crate when unaffordable)
 * - Tactile Buy/Sell + 1/10/100/All wooden selector bar
 * - Iconic `storeTile.jpg`-inspired Warm Stone/Parchment Building Cards with real decoded
 *   `buildings.png` 6x3 sprites (full color unlocked / column-1 dark silhouette when `???`),
 *   green/red cookie prices, and prominent owned counters!
 */

const {
  THEME,
  hex,
  lerpColor,
  ATTR_BOLD,
  ATTR_DIM,
  truncateText,
} = require('../tui/screen');
const { blitHalfBlock } = require('../tui/sprites');
const { fmt, fmtTime, safeTooltip, buildingName, buildingTooltip } = require('./helpers');
const { crate, button, divider, section, plaque, caption, MENU } = require('./menu-style');

function computeBulkPrice(G, obj) {
  if (G.buyMode === 1) {
    if (G.buyBulk === 100) return obj.bulkPrice || obj.getSumPrice(100);
    if (G.buyBulk === 10) return obj.bulkPrice || obj.getSumPrice(10);
    if (G.buyBulk === -1) return obj.bulkPrice || obj.getPrice();
    return obj.getPrice();
  }
  const n = G.buyBulk === -1 ? obj.amount : Math.min(obj.amount, G.buyBulk);
  if (n <= 0) return 0;
  return obj.getReverseSumPrice ? obj.getReverseSumPrice(n) : obj.getPrice() * 0.25 * n;
}

function getVisibleStoreBuildings(G) {
  const out = [];
  let lockedShown = 0;
  for (let i = 0; i < G.ObjectsById.length; i++) {
    const obj = G.ObjectsById[i];
    if (!obj) continue;
    if (!obj.locked || obj.amount > 0 || G.cookiesEarned >= obj.basePrice) {
      lockedShown = 0;
      out.push({ obj, mystery: false });
    } else if (lockedShown < 2) {
      out.push({ obj, mystery: true });
      lockedShown++;
    }
  }
  return out;
}

/**
 * Draw a genuine Cookie Clicker square upgrade crate shelf (6x3 cells per crate with real icons.png sprite!).
 */
function renderUpgradeCrateShelf(screen, state, upgrades, x, y, w, maxRows, ctxTag, scrollKey) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const crateW = 6;
  const crateH = 4; // 4x2 inner cells = 4x4 SQUARE half-block icons.png sprite!
  const cols = Math.max(1, Math.floor((w - 1) / crateW));
  const totalRows = Math.ceil(upgrades.length / cols);
  const visRows = Math.max(1, Math.min(Math.ceil(maxRows), totalRows));
  const maxScroll = Math.max(0, totalRows - visRows);
  const curScroll = Math.max(0, Math.min(state.scroll[scrollKey] || 0, maxScroll));
  state.scroll[scrollKey] = curScroll;

  const shelfH = Math.min(visRows * crateH, Math.round(maxRows * crateH));
  screen.pushClip(x, y, w, shelfH);
  screen.fillRect(x, y, w, shelfH, ' ', THEME.text, hex('#120e0b'));

  if (maxScroll > 0) {
    screen.hits.add({
      x,
      y,
      w,
      h: shelfH,
      z: 13,
      id: `shelfScroll-${ctxTag}`,
      onWheel: (dir) => {
        state.scroll[scrollKey] = Math.max(0, Math.min(maxScroll, (state.scroll[scrollKey] || 0) + dir));
      },
    });
  }

  for (let r = 0; r < visRows; r++) {
    const rowIdx = curScroll + r;
    if (rowIdx >= totalRows) break;
    const ry = y + r * crateH;
    for (let c = 0; c < cols; c++) {
      const idx = rowIdx * cols + c;
      if (idx >= upgrades.length) break;
      const u = upgrades[idx];
      const cx = x + Math.floor((w-1-cols*crateW)/2) + c * crateW;
      const hover = mouse.x >= cx && mouse.x < cx + crateW && mouse.y >= ry && mouse.y < ry + crateH;
      const canBuy = u.canBuy();

      const borderCol = hover
        ? THEME.textBright
        : u.pool === 'toggle'
        ? (canBuy ? THEME.cyan : hex('#2c4b59'))
        : u.pool === 'tech'
        ? (canBuy ? THEME.purple : hex('#442c59'))
        : canBuy
        ? hex('#d4a64a')
        : hex('#594c3d');
      const crateBg = hover
        ? hex('#3d2e1b')
        : canBuy
        ? hex('#291f14')
        : hex('#1e1813');

      crate(screen,cx,ry,crateW,crateH,crateBg,borderCol);

      const iconSp = sprites && u.icon && (screen.pixels ? sprites.getIcon(u.icon,5,2.5) : sprites.getIcon(u.icon,4,2));
      if (iconSp) {
        blitHalfBlock(screen, iconSp, cx + (screen.pixels ? 0.5 : 1), ry + (screen.pixels ? 0.75 : 1), {
          brightness: canBuy ? (hover ? 1.22 : 1.08) : 0.72,
        });
      } else {
        caption(screen,cx,ry+(screen.pixels ? 1.5 : 1),crateW,'*',canBuy ? THEME.gold : THEME.textDim);
      }

      screen.hits.add({
        x: cx,
        y: ry,
        w: crateW,
        h: crateH,
        z: 17,
        id: `upgrade-${ctxTag}-${u.id}`,
        onClick: (ev) => {
          const prevShift = G.keys[16];
          if (ev.shift) G.keys[16] = 1;
          try {
            u.click({ shiftKey: !!ev.shift, preventDefault() {} });
          } finally {
            G.keys[16] = prevShift;
          }
        },
        tooltip: () => safeTooltip(() => G.crateTooltip(u, 'store')),
      });
    }
  }

  if (maxScroll > 0) {
    screen.drawScrollbar(x + w - 1, y, shelfH, curScroll, totalRows, visRows);
  }
  screen.popClip();
  return y + shelfH;
}

// A small, original price marker sized to a single line of text.
const priceMarker = {
  data:true,
  raster(cw,ch) {
    const width = 2*cw, height = ch, data = new Uint8Array(width*height*4);
    const radius = Math.min(width,height)*0.37;
    for (let y=0; y<height; y++) for (let x=0; x<width; x++) {
      const u = (x+0.5-width/2)/radius, v = (y+0.5-height/2)/radius;
      const distance = Math.hypot(u,v);
      if (distance > 1.06) continue;
      const chip = [[-0.31,-0.42],[0.39,-0.18],[-0.43,0.22],[0.15,0.48]]
        .some(([a,b])=>Math.hypot(u-a,v-b)<0.17);
      const color = distance>0.89 ? 0x311809 : chip ? 0x55270e :
        distance>0.73 ? (u+v>0?0x995322:0xffdf8e) : lerpColor(0xffda7e,0xb8692d,(u+v+1)/2);
      data.set([color>>16,color>>8&255,color&255,255],(y*width+x)*4);
    }
    return {width,height,data};
  },
};

function drawPrice(screen, x, y, amount, fg, w) {
  if (screen.pixels) blitHalfBlock(screen,priceMarker,x-0.35,y);
  else screen.drawOverlayText(x,y,'*',THEME.gold);
  screen.drawOverlayText(x+2,y,amount,fg,w-2);
}

function drawCount(screen,x,y,w,digits,bright) {
  const p = screen.pixels;
  const fg = bright ? 0xffedca : 0xd2c2a8;
  if (p && w > digits.length+2) {
    const scale = 1.72;
    const width = Math.round(p.cw*scale)*digits.length / p.cw;
    const top = y+(3-Math.round(p.ch*scale)/p.ch)/2;
    if (p.label(screen,digits,x+(w-width)/2,top,fg,1,scale)) return;
  }
  screen.drawOverlayText(x+w-digits.length-1,y,digits,fg);
}

function renderRightPanel(screen, state, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const { x, y, w, h } = rect;

  const storeBg = hex('#120e0b');
  screen.fillRect(x, y, w, h, ' ', THEME.text, storeBg);
  screen.pushClip(x, y, w, h);

  let curY = y;

  // 1. Carved Store Title Header (1:1 with Cookie Clicker's `#storeTitle`!)
  section(screen,x,curY++,w,'Store');

  // Partition Store Upgrades
  const storeUpgrades = G.UpgradesInStore || [];
  const toggleUpgrades = storeUpgrades.filter((u) => u.pool === 'toggle');
  const techUpgrades = storeUpgrades.filter((u) => u.pool === 'tech');
  const vaultUpgrades = storeUpgrades.filter((u) => u.pool !== 'toggle' && u.pool !== 'tech' && G.Has('Inspired checklist') && u.isVaulted());
  const mainUpgrades = storeUpgrades.filter((u) => u.pool !== 'toggle' && u.pool !== 'tech' && !(G.Has('Inspired checklist') && u.isVaulted()));

  // 2. Switches Collapsible Crate Shelf (Golden Switch, Shimmering Veil, Seasons, Selectors)
  if (toggleUpgrades.length > 0 && curY < y + h - 9) {
    const swOpen = !!state.switchesExpanded;
    const swLabel = `${swOpen ? 'v' : '>'} Switches (${toggleUpgrades.length})`;
    button(screen, state, x, curY, w, swLabel, {
      id: 'switchesToggle',
      z: 16,
      align: 'left',
      hover: mouse.y === curY && mouse.x >= x && mouse.x < x + w,
      fg: THEME.cyan,
      bg: mouse.y === curY && mouse.x >= x && mouse.x < x + w ? hex('#242b33') : hex('#1a1612'),
      onClick: () => { state.switchesExpanded = !state.switchesExpanded; },
      tooltip: () => `<div class="name">Switches (${toggleUpgrades.length})</div><div class="line"></div>Click to ${swOpen ? 'collapse' : 'expand'} switches, season toggles, and Milk/Background/Chime selectors.`,
    });
    curY++;
    if (swOpen) {
      curY = renderUpgradeCrateShelf(screen, state, toggleUpgrades, x, curY, w, h < 32 ? 1 : 2, 'toggle', 'switches');
    }
  }

  // 3. Research Crate Shelf (or countdown)
  if ((techUpgrades.length > 0 || G.researchT > 0) && curY < y + h - 9) {
    const resLabel = G.researchT > 0
      ? `Research (${fmtTime(runtime, G.researchT)})`
      : `Research (${techUpgrades.length})`;
    screen.fillRect(x, curY, w, 1, ' ', THEME.purple, hex('#1a1321'));
    screen.drawText(x + 1, curY, resLabel, THEME.purple, hex('#1a1321'), ATTR_BOLD, w - 2);
    curY++;
    if (techUpgrades.length > 0) {
      curY = renderUpgradeCrateShelf(screen, state, techUpgrades, x, curY, w, 1, 'tech', 'tech');
    }
  }

  // 4. Vault Collapsible Crate Shelf
  if (vaultUpgrades.length > 0 && curY < y + h - 9) {
    const vOpen = !!state.vaultExpanded;
    button(screen, state, x, curY, w, `${vOpen ? 'v' : '>'} Vault (${vaultUpgrades.length})`, {
      id: 'vaultToggle',
      z: 16,
      align: 'left',
      hover: mouse.y === curY && mouse.x >= x && mouse.x < x + w,
      fg: THEME.textMuted,
      bg: hex('#1a1612'),
      onClick: () => { state.vaultExpanded = !state.vaultExpanded; },
    });
    curY++;
    if (vOpen) {
      curY = renderUpgradeCrateShelf(screen, state, vaultUpgrades, x, curY, w, h < 32 ? 1 : 2, 'vault', 'vault');
    }
  }

  // 5. Upgrades Crate Shelf Header + [Buy all] + [More/Less]
  const upgHdrBg = hex('#211912');
  screen.fillRect(x, curY, w, 1, ' ', THEME.gold, upgHdrBg);


  if (screen.pixels) plaque(screen,x,curY,w,1,upgHdrBg,0x79512a);
  let hdrRightX = x + w - 1;
  const colsPerRow = Math.max(1, Math.floor((w - 1) / 6));
  if (mainUpgrades.length > colsPerRow) {
    const expLabel = state.upgradesExpanded ? 'Less' : 'More';
    const ew = expLabel.length + 2;
    hdrRightX -= ew;
    button(screen, state, hdrRightX, curY, ew, expLabel, {
      id: 'upgradesExpand',
      z: 17,
      hover: mouse.y === curY && mouse.x >= hdrRightX && mouse.x < hdrRightX + ew,
      fg: THEME.textMuted,
      bg: upgHdrBg,
      onClick: () => { state.upgradesExpanded = !state.upgradesExpanded; },
    });
    hdrRightX -= 1;
  }
  if (G.Has('Inspired checklist')) {
    const bw = 9;
    hdrRightX -= bw;
    button(screen, state, hdrRightX, curY, bw, 'Buy all', {
      id: 'storeBuyAll',
      z: 17,
      hover: mouse.y === curY && mouse.x >= hdrRightX && mouse.x < hdrRightX + bw,
      fg: THEME.green,
      bg: hex('#1b2e1c'),
      onClick: () => G.storeBuyAll(),
      tooltip: () => `<div class="name">Buy all upgrades</div><div class="line"></div>Purchase all affordable non-vaulted upgrades at once.`,
    });
  }
  const headerRoom = hdrRightX-x-1;
  const label = headerRoom >= 14 ? `Upgrades (${mainUpgrades.length})` : `Upg ${mainUpgrades.length}`;
  screen.drawOverlayText(x+1,curY,label,MENU.gold,headerRoom);
  curY++;

  // Upgrades Icon Crate Shelf! (1 row compact by default, or up to 3 rows when expanded!)
  if (mainUpgrades.length === 0) {
    caption(screen,x,curY,w,'No upgrades yet',MENU.muted);
    curY++;
  } else {
    const available = Math.max(1, Math.min(Math.ceil(mainUpgrades.length / colsPerRow),
      Math.floor((y + h - curY - 6) / 4)));
    const now = Date.now();
    const shelf = state.shelf || (state.shelf = { height: 4, time: now });
    const inside = mouse.x >= x && mouse.x < x + w && mouse.y >= curY - 1 &&
      mouse.y < curY + shelf.height && !G.promptOn && !state.customModal && !state.showHelp;
    const target = inside || state.upgradesExpanded ? available * 4 : 4;
    const delta = Math.max(0, now - shelf.time) * 0.075;
    shelf.height = G.prefs.fancy ? Math.min(available * 4, Math.max(shelf.height - delta,
      Math.min(shelf.height + delta, target))) : target;
    shelf.time = now;
    curY = renderUpgradeCrateShelf(screen, state, mainUpgrades, x, curY, w,
      Math.round(shelf.height) / 4, 'store', 'upgrades');
  }

  // 6. Carved Wood Divider + Buy/Sell & Bulk Controls Bar
  divider(screen,x,curY,w);
  curY++;

  if (curY < y + h - 2) {
    const btnRowY = curY;
    const ctrlBg = hex('#1f1711');
    screen.fillRect(x, btnRowY, w, 1, ' ', THEME.text, ctrlBg);
    const narrow = w < 33;
    let bx = x + (narrow ? 0 : 1);
    const buyW = narrow ? 4 : 5;
    button(screen, state, bx, btnRowY, buyW, 'Buy', {
      id: 'storeBuyMode',
      z: 17,
      active: G.buyMode === 1,
      hover: mouse.y === btnRowY && mouse.x >= bx && mouse.x < bx + buyW,
      fg: G.buyMode === 1 ? THEME.green : THEME.textMuted,
      bg: G.buyMode === 1 ? hex('#243822') : ctrlBg,
      onClick: () => G.storeBulkButton(0),
    });
    bx += buyW + 1;

    const sellW = narrow ? 5 : 6;
    button(screen, state, bx, btnRowY, sellW, 'Sell', {
      id: 'storeSellMode',
      z: 17,
      active: G.buyMode === -1,
      hover: mouse.y === btnRowY && mouse.x >= bx && mouse.x < bx + sellW,
      fg: G.buyMode === -1 ? THEME.red : THEME.textMuted,
      bg: G.buyMode === -1 ? hex('#3b1b1b') : ctrlBg,
      onClick: () => G.storeBulkButton(1),
    });
    bx += sellW + 1;

    const bulks = [
      { label: '1', val: 1, id: 2 },
      { label: '10', val: 10, id: 3 },
      { label: '100', val: 100, id: 4 },
    ];
    if (G.buyMode === -1) bulks.push({ label: 'All', val: -1, id: 5 });

    for (const b of bulks) {
      const bw = b.label.length + (narrow ? 1 : 2);
      if (bx + bw > x + w) break;
      button(screen, state, bx, btnRowY, bw, b.label, {
        id: `storeBulk-${b.label}`,
        z: 17,
        active: G.buyBulk === b.val,
        hover: mouse.y === btnRowY && mouse.x >= bx && mouse.x < bx + bw,
        fg: G.buyBulk === b.val ? THEME.gold : THEME.textMuted,
        bg: G.buyBulk === b.val ? hex('#3d2c19') : ctrlBg,
        onClick: () => G.storeBulkButton(b.id),
      });
      bx += bw;
    }
    curY++;
  }

  // 7. ICONIC STONE/PARCHMENT BUILDING CARDS (`storeTile.jpg` + `buildings.png` sprites!)
  const visibleBuildings = getVisibleStoreBuildings(G);
  const bldAreaH = Math.max(3, y + h - curY);
  const cardH = state.compactStore ? 1 : (bldAreaH >= 9 ? 3 : 2);
  const visibleRows = Math.max(1, Math.floor(bldAreaH / cardH));
  const maxBldScroll = Math.max(0, visibleBuildings.length - visibleRows);
  state.scroll.buildings = Math.max(0, Math.min(state.scroll.buildings, maxBldScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: bldAreaH,
    z: 11,
    id: 'storeBuildingsScroll',
    onWheel: (dir) => {
      state.scroll.buildings = Math.max(0, Math.min(maxBldScroll, state.scroll.buildings + dir));
    },
  });

  const needsBar = visibleBuildings.length > visibleRows;
  const listW = needsBar ? w - 1 : w;

  for (let i = 0; i < visibleRows; i++) {
    const idx = state.scroll.buildings + i;
    if (idx >= visibleBuildings.length) break;
    const item = visibleBuildings[idx];
    const obj = item.obj;
    const ry = curY + i * cardH;
    const hover = mouse.y >= ry && mouse.y < ry + cardH && mouse.x >= x && mouse.x < x + listW;

    const price = computeBulkPrice(G, obj);
    const canAfford = G.buyMode === 1 ? G.cookies >= price : obj.amount > 0;
    const displayName = item.mystery ? '???' : buildingName(G, obj);
    const business = G.season === 'fools';
    const priceStr = G.buyMode === 1 ? fmt(runtime, price) : `+${fmt(runtime, price)}`;
    const priceColor = G.buyMode === 1
      ? (canAfford ? hex('#66ff66') : hex('#ff5959'))
      : (obj.amount > 0 ? THEME.gold : THEME.textDim);
    const amtStr = obj.amount > 0 ? String(obj.amount) : '';

    if (cardH === 3) {
      // Genuine Cookie Clicker 3-row Warm Stone/Parchment Card!
      const topBg = hover
        ? (canAfford ? hex('#96856e') : hex('#4f4439'))
        : canAfford
        ? (idx % 2 === 0 ? hex('#7a6c59') : hex('#706351'))
        : (idx % 2 === 0 ? hex('#332c25') : hex('#2b251f'));
      const midBg = lerpColor(topBg, hex('#000000'), 0.14);
      screen.fillRect(x, ry, listW, 3, ' ', THEME.textBright, midBg);

      const tile = sprites.getSprite('storeTile.jpg', 0, (3 - idx % 4) * 64, 300, 64, listW, 3);
      const brightness = (hover ? 1.08 : 0.9) * (canAfford ? 1 : 0.52);
      blitHalfBlock(screen, tile, x, ry, { brightness: screen.pixels ? brightness : brightness * 0.72 });

      // Left: REAL DECODED 6x3 `buildings.png` PIXEL ART SPRITE!
      const iconW = 6;
      const bldSp = sprites && sprites.getBuildingIcon(obj.icon, item.mystery, iconW, 3, business);
      if (bldSp) {
        blitHalfBlock(screen, bldSp, x + 1, ry, {
          brightness: item.mystery ? 0.85 : canAfford ? (hover ? 1.15 : 1.0) : 0.62,
        });
      }

      const infoX = x + iconW + 2;
      const large = !!screen.pixels && amtStr && amtStr.length<=4 && listW-amtStr.length*2>=25;
      const countW = amtStr ? (large ? amtStr.length*2+2 : amtStr.length+2) : 0;
      const nameW = Math.max(4,listW-(infoX-x)-countW-1);

      // Center both lines over the existing tile, leaving its bevel intact.
      const titleY = ry + (screen.pixels ? 0.42 : 0);
      screen.drawOverlayText(infoX, titleY, displayName, item.mystery ? 0xcebfab : THEME.textBright, nameW);
      if (amtStr) drawCount(screen,x+listW-countW,large ? ry : titleY,countW,amtStr,canAfford);

      const bulkTag = G.buyBulk === -1 ? ' (All)' : G.buyBulk > 1 ? ` ×${G.buyBulk}` : '';
      drawPrice(screen,infoX,titleY+1,priceStr+bulkTag,priceColor,listW-(infoX-x)-1-(large?countW:0));

    } else if (cardH === 2) {
      const cardBg = hover
        ? (canAfford ? hex('#8c7c66') : hex('#473e34'))
        : canAfford
        ? (idx % 2 === 0 ? hex('#6e6150') : hex('#635747'))
        : (idx % 2 === 0 ? hex('#2e2822') : hex('#26211c'));
      screen.fillRect(x, ry, listW, 2, ' ', THEME.textBright, cardBg);
      const bldSp = sprites && sprites.getBuildingIcon(obj.icon, item.mystery, 4, 2, business);
      if (bldSp) {
        blitHalfBlock(screen, bldSp, x + 1, ry, { fallbackBg: cardBg, brightness: canAfford ? 1.0 : 0.6 });
      }
      const infoX = x + 6;
      const countW = amtStr ? amtStr.length + 1 : 0;
      screen.drawText(infoX, ry, displayName, THEME.textBright, cardBg, ATTR_BOLD, Math.max(4, listW - 7 - countW));
      if (amtStr) screen.drawRight(infoX, ry, Math.max(3, listW - 7), amtStr, hex('#f0dfb8'), cardBg, ATTR_BOLD);
      drawPrice(screen,infoX,ry+1,priceStr,priceColor,Math.max(4,listW-7));
    } else {
      const rowBg = hover ? hex('#4a3e30') : canAfford ? hex('#362e25') : hex('#1c1814');
      screen.fillRect(x, ry, listW, 1, ' ', THEME.text, rowBg);
      const rightPart = `${priceStr}${amtStr ? ' [' + amtStr + ']' : ''}`;
      const rw = Math.min(Math.floor(listW * 0.62), rightPart.length);
      const nameW = Math.max(4, listW - rw - 3);
      screen.drawText(x + 1, ry, displayName, canAfford ? THEME.textBright : THEME.textMuted, rowBg, canAfford ? ATTR_BOLD : 0, nameW);
      screen.drawRight(x + 1 + nameW + 1, ry, Math.max(4, listW - 3 - nameW), rightPart, priceColor, rowBg, 0);
    }

    screen.hits.add({
      x,
      y: ry,
      w: listW,
      h: cardH,
      z: 15,
      id: `product-${obj.id}`,
      onClick: (ev) => {
        // 1:1 Cookie Clicker Shift+Click (x100) and Ctrl+Click (x10) temporary bulk buy/sell!
        const savedBulk = G.buyBulk;
        if (ev && ev.shift) G.buyBulk = 100;
        else if (ev && ev.ctrl) G.buyBulk = 10;
        try {
          if (G.buyMode === 1) obj.buy(G.buyBulk);
          else obj.sell(G.buyBulk);
        } finally {
          G.buyBulk = savedBulk;
        }
      },
      onRightClick: () => {
        if (obj.amount > 0) obj.sell(1);
      },
      tooltip: () => {
        if (item.mystery) {
          return `<div class="name">???</div><div class="line"></div>Price: <b>${fmt(runtime, price)}</b> cookies<br><small>Earn more cookies to reveal this building.</small>`;
        }
        return buildingTooltip(obj);
      },
    });
  }

  if (needsBar) {
    screen.drawScrollbar(x + w - 1, curY, bldAreaH, state.scroll.buildings, visibleBuildings.length, visibleRows);
  }

  screen.popClip();
}

module.exports = { renderRightPanel, drawPrice };
