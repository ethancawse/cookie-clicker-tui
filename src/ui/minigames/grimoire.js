'use strict';

/**
 * Interactive Wizard Tower Minigame: Grimoire (1:1 with minigameGrimoire.js)
 * - Live Magic meter bar (current / max + regen/s)
 * - Sugar Lump Refill (+100 magic) button
 * - All 9 Spells with exact mana cost, live backfire %, affordability, clickable to cast, exact tooltips!
 */

const { button } = require('../menu-style');
const {
  THEME,
  hex,
  ATTR_BOLD,
  ATTR_DIM,
} = require('../../tui/screen');
const { blitHalfBlock } = require('../../tui/sprites');
const { stripHtml } = require('../../tui/richtext');
const { fmt, safeTooltip } = require('../helpers');

function renderGrimoire(screen, state, wizardObj, rect) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const M = wizardObj.minigame;
  const { x, y, w, h } = rect;

  screen.fillRect(x, y, w, h, ' ', THEME.text, hex('#121024'));
  screen.pushClip(x, y, w, h);

  let curY = y;

  // 1. Header Bar: Grimoire + Spells cast + [Expand] [x]
  screen.fillRect(x, curY, w, 1, ' ', THEME.purple, hex('#1f193d'));
  screen.drawText(
    x + 1,
    curY,
    `* Grimoire · Spells cast: ${fmt(runtime, M.spellsCast)} (total: ${fmt(runtime, M.spellsCastTotal)})`,
    THEME.purple,
    hex('#1f193d'),
    ATTR_BOLD,
    Math.max(8, w - 14)
  );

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
    onClick: () => { state.openMinigame = null; wizardObj.switchMinigame(0); },
  });
  curY++;

  // 2. Magic Meter Bar + Sugar Lump Refill (+100 MP)
  const magicPct = M.magicM > 0 ? M.magic / M.magicM : 0;
  const regen = (M.magicPS || 0) * G.fps;
  const barLabel = `Magic: ${Math.floor(M.magic)} / ${Math.floor(M.magicM)} (+${regen.toFixed(2)}/s)`;
  const refillW = 14;
  const barW = Math.max(10, w - refillW - 3);
  screen.drawProgressBar(x + 1, curY, barW, magicPct, hex('#4f38a8'), hex('#1d1733'), barLabel, THEME.textBright);

  const refillX = x + 2 + barW;
  button(screen, state, refillX, curY, refillW, '♦ +100 Magic', {
    id: 'grimoireRefillBtn',
    z: 20,
    hover: mouse.y === curY && mouse.x >= refillX && mouse.x < refillX + refillW,
    fg: M.magic < M.magicM && G.canRefillLump() ? THEME.lump : THEME.textDim,
    onClick: () => runtime.fireElementClick('grimoireLumpRefill'),
    tooltip: () => safeTooltip(() => M.refillTooltip()),
  });
  curY++;

  // 3. All 9 Spells Grid (2 columns if wide enough, else 1 column)
  const spells = M.spellsById || [];
  const listH = Math.max(2, y + h - curY);
  const cols = w >= 82 ? 2 : 1;
  const colW = Math.floor((w - 2) / cols);
  const totalRows = Math.ceil(spells.length / cols);
  const stride = colW >= 32 ? Math.min(4, Math.max(1, Math.floor(listH / totalRows))) : 1;
  const visible = Math.floor(listH / stride);
  const maxScroll = Math.max(0, totalRows - visible);
  state.scroll.grimoire = Math.max(0, Math.min(state.scroll.grimoire || 0, maxScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: listH,
    z: 19,
    id: 'grimoireScroll',
    onWheel: (dir) => {
      state.scroll.grimoire = Math.max(0, Math.min(maxScroll, (state.scroll.grimoire || 0) + dir));
    },
  });

  for (let r = 0; r < visible; r++) {
    const rowIdx = (state.scroll.grimoire || 0) + r;
    if (rowIdx >= totalRows) break;
    const ry = curY + r * stride;
    for (let c = 0; c < cols; c++) {
      const idx = rowIdx * cols + c;
      if (idx >= spells.length) break;
      const spell = spells[idx];
      const sx = x + 1 + c * colW;
      const sw = colW - 1;
      const cost = M.getSpellCost(spell);
      const canCast = M.magic >= cost;
      const failPct = Math.ceil(M.getFailChance(spell) * 100);
      const hover = mouse.y >= ry && mouse.y < ry + stride && mouse.x >= sx && mouse.x < sx + sw;
      const bg = hover ? THEME.bgHover : canCast ? hex('#241c45') : hex('#171429');

      const iconH = Math.min(3, stride);
      const labelX = sx + iconH * 2 + 2;
      screen.fillRect(sx, ry, sw, iconH, ' ', THEME.text, bg);
      const sp = sprites && spell.icon && sprites.getIcon(spell.icon, iconH * 2, iconH);
      if (sp) {
        blitHalfBlock(screen, sp, sx + 1, ry, { fallbackBg: bg, brightness: canCast ? 1.05 : 0.45 });
      }
      const rightStr = `${cost}MP` + (spell.fail ? ` ${failPct}%!` : '');
      const rw = rightStr.length + 1;
      screen.drawText(labelX, ry, spell.name, canCast ? THEME.textBright : THEME.textDim, bg, canCast ? ATTR_BOLD : 0, Math.max(5, sw - rw - (labelX - sx)));
      if (iconH > 1) {
        const info = stripHtml(spell.desc || '').replace(/\s+/g, ' ').trim();
        screen.drawText(labelX, ry + 1, info, THEME.textMuted, bg, 0, sx + sw - labelX - 1);
        if (iconH > 2 && spell.fail) {
          const backfire = stripHtml(spell.failDesc || '').replace(/\s+/g, ' ').trim();
          if (backfire) screen.drawText(labelX, ry + 2, 'Backfire - ' + backfire, THEME.amber, bg, 0, sx + sw - labelX - 1);
        }
      }
      screen.drawRight(sx, ry, sw - 1, rightStr, canCast ? (failPct > 30 ? THEME.amber : THEME.cyan) : THEME.red, bg);

      screen.hits.add({
        x: sx,
        y: ry,
        w: sw,
        h: iconH,
        z: 22,
        id: `grimoireSpellBtn-${spell.id}`,
        onClick: () => {
          if (M.magic >= M.getSpellCost(spell)) M.castSpell(spell);
        },
        tooltip: () => safeTooltip(() => M.spellTooltip(spell.id)()),
      });
    }
  }

  if (totalRows > listH) {
    screen.drawScrollbar(x + w - 1, curY, listH, state.scroll.grimoire || 0, totalRows, listH);
  }

  screen.popClip();
}

module.exports = { renderGrimoire };
