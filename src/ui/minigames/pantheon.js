'use strict';

/**
 * Interactive Temple Minigame: Pantheon (1:1 with minigamePantheon.js)
 * - 3 Gem Sockets: Diamond, Ruby, Jade
 * - All 11 Spirits with exact tooltips (including dynamic Cyclius & Rigidel active bonuses!)
 * - Supports BOTH Click-to-Select -> Click-Socket (ergonomic TUI workflow!) AND Unslot!
 * - Worship Swaps counter, regeneration timer, and Sugar Lump Refill button!
 */

const { button } = require('../menu-style');
const {
  THEME,
  hex,
  ATTR_BOLD,
  ATTR_DIM,
  truncateText,
} = require('../../tui/screen');
const { blitHalfBlock } = require('../../tui/sprites');
const { fmtSeconds, safeTooltip } = require('../helpers');

const SLOT_COLORS = [
  hex('#7ceeff'), // Diamond
  hex('#ff6b8a'), // Ruby
  hex('#6ee68a'), // Jade
];

function performPantheonSlot(M, godId, targetSlot) {
  const god = M.godsById[godId];
  if (!god) return false;
  if (god.slot === targetSlot) return false;
  if (targetSlot !== -1 && M.swaps <= 0) return false;

  if (M.slotGod(god, targetSlot) === false) return false;
  if (targetSlot !== -1) {
    M.useSwap(1);
    M.lastSwapT = 0;
  }
  return true;
}

function renderDragGhost(screen, state) {
  if (state.draggingGodId < 0) return;
  const spirit = state.runtime.Game.Objects.Temple.minigame?.godsById[state.draggingGodId];
  if (!spirit) return;
  const x = Math.max(0, Math.min(screen.width - 6, state.mouse.x - 3));
  const y = Math.max(0, Math.min(screen.height - 3, state.mouse.y - 1));
  blitHalfBlock(screen, state.sprites.getIcon(spirit.icon, 6, 3), x, y,
    { brightness: 1.35, alphaScale: 0.9 });
}

function swapRemaining(M, now = Date.now()) {
  if (M.swaps >= 3) return 0;
  return Math.max(0, Math.ceil((M.swapT + [16, 4, 1][M.swaps] * 3600000 - now) / 1000));
}

function renderPantheon(screen, state, templeObj, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const M = templeObj.minigame;
  const { x, y, w, h } = rect;

  screen.fillRect(x, y, w, h, ' ', THEME.text, hex('#1a1410'));
  screen.pushClip(x, y, w, h);

  let curY = y;

  // 1. Header Bar: Pantheon + Worship Swaps + Regen Timer + [Refill] [Expand] [x]
  const remaining = swapRemaining(M);
  const swapInfo = `${M.swaps}/3${M.swaps < 3 ? ' +' + fmtSeconds(remaining) : ''}`;
  screen.fillRect(x, curY, w, 1, ' ', THEME.purple, hex('#261d33'));
  screen.drawText(x + 1, curY, w >= 52 ? `Pantheon   ${swapInfo}` : swapInfo, THEME.gold, hex('#261d33'), ATTR_BOLD, Math.max(8, w - 24));

  const refillW = w < 46 ? 4 : 10;
  const expLabel = state.minigameExpanded ? 'Split' : 'Expand';
  const expW = expLabel.length + 2;
  const refillX = x + w - 4 - expW - 1 - refillW - 1;
  if (refillX >= x + 10) {
    button(screen, state, refillX, curY, refillW, w < 46 ? '+1' : '♦ Refill', {
      id: 'pantheonRefill',
      z: 20,
      hover: mouse.y === curY && mouse.x >= refillX && mouse.x < refillX + refillW,
      fg: M.swaps < 3 && G.canRefillLump() ? THEME.lump : THEME.textDim,
      onClick: () => runtime.fireElementClick('templeLumpRefill'),
      tooltip: () => safeTooltip(() => M.refillTooltip()),
    });
  }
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
    onClick: () => { state.openMinigame = null; templeObj.switchMinigame(0); },
  });
  curY++;

  // 2. Active Selection / Drag-and-Drop Instruction Banner
  const dragGod = state.draggingGodId != null && state.draggingGodId >= 0 ? M.godsById[state.draggingGodId] : null;
  const selGod = dragGod || (state.selectedGodId != null && state.selectedGodId >= 0 ? M.godsById[state.selectedGodId] : null);
  const hint = dragGod
    ? `Dragging: ${dragGod.name} — release over Diamond / Ruby / Jade to slot (outside to unslot)`
    : selGod
    ? `Selected: ${selGod.name} — click a socket below to place it (or Esc to cancel)`
    : w < 88 ? 'Drag a spirit to a slot or select one and click a slot.'
    : 'Drag any Spirit onto Diamond/Ruby/Jade — or click Spirit then click Socket (Right-click to unslot)';
  screen.drawText(x + 1, curY, hint, selGod ? THEME.gold : THEME.textMuted, hex('#18131f'), selGod ? ATTR_BOLD : 0, w - 2);
  curY++;

  // 3. 3 Gem Sockets (Diamond, Ruby, Jade) with REAL Spirit Sprite Portraits!
  const slotBoxW = Math.floor((w - 4) / 3);
  const slotH = 4;
  for (let s = 0; s < 3; s++) {
    const sx = x + 1 + s * (slotBoxW + 1);
    const sw = s === 2 ? x + w - 1 - sx : slotBoxW;
    const godId = M.slot[s];
    const god = godId >= 0 ? M.godsById[godId] : null;
    const hover = mouse.x >= sx && mouse.x < sx + sw && mouse.y >= curY && mouse.y < curY + slotH;
    const borderCol = hover ? THEME.gold : SLOT_COLORS[s];
    const sockBg = hover ? hex('#33281d') : hex('#241c15');

    screen.drawBox(sx, curY, sw, slotH, {
      fg: borderCol,
      bg: sockBg,
      title: sw < 12 ? M.slotNames[s].slice(0, 3) : M.slotNames[s],
      titleFg: SLOT_COLORS[s],
      double: !!god,
      rounded: !god,
    });

    const icon = god ? sprites.getIcon(god.icon, 4, 2)
      : sprites.getSprite('icons.png', 1104 + (s === 1 ? 24 : 0), 720 + (s === 2 ? 24 : 0), 24, 24, 4, 2);
    blitHalfBlock(screen, icon, sx + (sw < 14 ? Math.floor(sw / 2) - 2 : 1), curY + 1,
      { brightness: hover ? 1.4 : 1, alphaScale: dragGod && dragGod === god ? 0.4 : 1 });
    if (sw >= 14) {
      screen.drawText(sx + 6, curY + 1, god ? god.name.split(',')[0] : 'Empty', SLOT_COLORS[s], sockBg, ATTR_BOLD, sw - 7);
      screen.drawText(sx + 6, curY + 2, selGod ? 'Place' : god ? 'Unslot' : 'Socket', THEME.textMuted, sockBg, 0, sw - 7);
    }

    screen.hits.add({
      x: sx,
      y: curY,
      w: sw,
      h: slotH,
      z: 22,
      id: `pantheonSlot-${s}`,
      onDragStart: god
        ? () => {
            state.draggingGodId = god.id;
            state.selectedGodId = god.id;
          }
        : undefined,
      onDragCancel: god
        ? () => {
            // Dragging an occupied spirit off its socket and releasing outside unslots it (free, 1:1!)
            performPantheonSlot(M, god.id, -1);
            state.selectedGodId = -1;
          }
        : undefined,
      onRightClick: () => {
        if (god) performPantheonSlot(M, god.id, -1);
        state.selectedGodId = -1;
      },
      onDrop: () => {
        if (state.draggingGodId != null && state.draggingGodId >= 0) {
          performPantheonSlot(M, state.draggingGodId, s);
          state.selectedGodId = -1;
        }
      },
      onClick: () => {
        if (selGod && !dragGod) {
          performPantheonSlot(M, selGod.id, s);
          state.selectedGodId = -1;
        } else if (god) {
          performPantheonSlot(M, god.id, -1);
        }
      },
      tooltip: () => safeTooltip(() => M.slotTooltip(s)()),
    });
  }
  curY += slotH;

  // 4. All 11 Spirits Grid
  const listH = Math.max(2, y + h - curY);
  const cols = w >= 60 ? 3 : 2;
  const colW = Math.floor((w - 2) / cols);
  const totalRows = Math.ceil(M.godsById.length / cols);
  const stride = colW >= 19 ? Math.min(5, Math.max(1, Math.floor(listH / totalRows))) : 1;
  const visible = Math.floor(listH / stride);
  const maxScroll = Math.max(0, totalRows - visible);
  state.scroll.pantheon = Math.max(0, Math.min(state.scroll.pantheon || 0, maxScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: listH,
    z: 19,
    id: 'pantheonScroll',
    onWheel: (dir) => {
      state.scroll.pantheon = Math.max(0, Math.min(maxScroll, (state.scroll.pantheon || 0) + dir));
    },
  });

  for (let r = 0; r < visible; r++) {
    const rowIdx = (state.scroll.pantheon || 0) + r;
    if (rowIdx >= totalRows) break;
    const ry = curY + r * stride;
    for (let c = 0; c < cols; c++) {
      const idx = rowIdx * cols + c;
      if (idx >= M.godsById.length) break;
      const god = M.godsById[idx];
      const gx = x + 1 + c * colW;
      const gw = colW - 1;
      const isSel = state.selectedGodId === god.id;
      const isSlotted = god.slot >= 0;
      const hover = mouse.y >= ry && mouse.y < ry + stride && mouse.x >= gx && mouse.x < gx + gw;
      const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : isSlotted ? hex('#292038') : hex('#1d1726');
      const slotTag = isSlotted ? `[${M.slotNames[god.slot][0]}] ` : '    ';
      const shortName = god.name.split(',')[0];
      const fg = isSel ? THEME.gold : isSlotted ? SLOT_COLORS[god.slot] : THEME.text;

      const iconH = Math.min(4, stride);
      screen.fillRect(gx, ry, gw, iconH, ' ', fg, bg);
      if (iconH > 1) {
        const iconW = iconH * 2;
        const labelX = gx + iconW + 1, labelW = gw - iconW - 1;
        blitHalfBlock(screen, sprites.getIcon(god.icon, iconW, iconH), gx, ry,
          { brightness: hover ? 1.2 : 1, alphaScale: dragGod === god ? 0.4 : 1 });
        const nameY = ry + (iconH >= 4 ? 1 : 0);
        screen.drawText(labelX, nameY, shortName, fg, bg, ATTR_BOLD, labelW);
        const title = god.name.split(',').slice(1).join(',').trim().replace(/^Spirit of /, '');
        screen.drawText(labelX, nameY + 1, isSlotted ? M.slotNames[god.slot] : title,
          isSlotted ? fg : THEME.textMuted, bg, 0, labelW);
      } else {
        screen.drawText(gx, ry, `${slotTag}${shortName}`, fg, bg, isSlotted || isSel ? ATTR_BOLD : 0, gw);
      }

      screen.hits.add({
        x: gx,
        y: ry,
        w: gw,
        h: iconH,
        z: 22,
        id: `pantheonGod-${god.id}`,
        onDragStart: () => {
          state.draggingGodId = god.id;
          state.selectedGodId = god.id;
        },
        onClick: () => {
          state.selectedGodId = state.selectedGodId === god.id ? -1 : god.id;
        },
        onRightClick: () => {
          if (god.slot >= 0) performPantheonSlot(M, god.id, -1);
        },
        tooltip: () => safeTooltip(() => M.godTooltip(god.id)()),
      });
    }
  }

  if (totalRows > listH) {
    screen.drawScrollbar(x + w - 1, curY, listH, state.scroll.pantheon || 0, totalRows, listH);
  }

  screen.popClip();
}

module.exports = { renderPantheon, renderDragGhost, swapRemaining };
