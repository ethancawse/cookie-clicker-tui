'use strict';

/**
 * Interactive Bank Minigame: Stock Market (1:1 with minigameMarket.js)
 * - Live Bank Office level & Upgrade button
 * - Brokers count, max brokers & Hire Broker button
 * - Loans 1, 2, 3 clickable buttons with full tooltips
 * - Live TrueColor price history for all visible stocks
 * - Scrollable trading table for all 18 goods (CRL..YOU):
 *     ticker, price, delta%, owned/max, hide toggle, Buy +1/+10/+100/Max, Sell -1/-10/-100/All!
 */

const { button } = require('../menu-style');
const {
  THEME,
  hex,
  ATTR_BOLD,
  ATTR_DIM,
  truncateText,
} = require('../../tui/screen');
const { fmt, fmtSeconds, safeTooltip } = require('../helpers');

const { blitHalfBlock } = require('../../tui/sprites');

const COLS = [0xf4cd67,0x56dce7,0x95e270,0xee868e,0xb3a3ff,0xf8a65c,
  0x61b8ff,0xeb85cc,0xbbcf69,0x4bdbad,0xce8fe6,0xeed49a,
  0x87bbae,0xed6955,0x939aff,0xe6ef8b,0x8bc3fb,0xf7b9df];

function renderStockChart(screen, M, selected, x, y, w, h, mode) {
  const stocks = M.goodsById.filter(g => g.active && !g.hidden);
  // Paint the selected series last so that it wins intersections.
  stocks.sort((a, b) => Number(a === selected) - Number(b === selected));
  const bg = 0x0a1219, cols = w - 8, rows = (h - 2) * 2;
  const title = stocks.length ? ` ${stocks.length} stocks   ${selected.symbol} $${selected.val.toFixed(2)} ` : ' All hidden ';
  screen.drawBox(x, y, w, h, { fg: THEME.border, bg, title: truncateText(title, w - 4), titleFg: THEME.cyan });
  if (!stocks.length) return;
  let max = 1;
  for (const g of stocks) max = Math.max(max, g.val, ...g.vals.slice(0, cols));
  const scale = (rows - 1) / max;
  screen.drawText(x + 1, y + 1, '$' + Math.ceil(max), THEME.textMuted, bg, 0, 5);
  screen.drawText(x + 1, y + h - 2, '$0', THEME.textMuted, bg);
  if (screen.pixels) {
    // Resolve line crossings at terminal pixel resolution, with the same
    // common zero-based price scale as the half-block graph.
    const raster = (cw, ch) => {
      const width = cols * cw, height = rows * ch / 2;
      const data = new Uint8Array(width * height * 4);
      const level = v => Math.round((height - 2) * (1 - v / max));
      const dot = (x,y,c) => {
        const p = (y * width + x) * 4;
        data[p] = c >> 16; data[p + 1] = c >> 8; data[p + 2] = c; data[p + 3] = 255;
      };
      for (let y = ch; y < height; y += ch)
        for (let x = 0; x < width; x += 3) dot(x, y, 0x24435a);
      for (const g of stocks) {
        const vals = g.vals.length ? g.vals : [g.val];
        for (let j = 0; j < Math.min(cols, vals.length); j++) {
          const a = level(vals[j]), b = level(vals[j + 1] ?? vals[j]);
          const color = mode === 'line' ? COLS[g.id] : a <= b ? THEME.green : THEME.red;
          for (let u = 0; u < cw; u++) {
            const x = width - 1 - j * cw - u;
            const line = mode === 'line';
            const start = line ? Math.round(a + (b - a) * u / cw) : a;
            const end = line ? Math.round(a + (b - a) * (u + 1) / cw) : b;
            if (!line && u === 0) continue;
            for (let py = Math.min(start,end); py <= Math.max(start,end) + (g === selected ? 1 : 0); py++)
              dot(x, py, color);
          }
        }
      }
      return { width, height, data };
    };
    blitHalfBlock(screen, { data: true, raster }, x + 6, y + 1, { fallbackBg: bg });
    return;
  }
  const points = new Uint32Array(cols * rows).fill(bg);
  const level = value => Math.max(0, rows - 1 - Math.round(value * scale));
  for (const g of stocks) {
    const vals = g.vals.length ? g.vals : [g.val];
    for (let j = 0; j < Math.min(vals.length, cols); j++) {
      const from = level(vals[j]), to = level(vals[j + 1] ?? vals[j]);
      const color = mode === 'line' ? COLS[g.id] : from <= to ? THEME.green : THEME.red;
      for (let py = Math.min(from, to); py <= Math.max(from, to); py++) {
        points[py * cols + cols - 1 - j] = color;
      }
    }
  }
  for (let row = 0; row < rows; row += 2) {
    for (let col = 0; col < cols; col++) {
      const i = row * cols + col;
      screen.setCell(x + 6 + col, y + 1 + row / 2, '▀', points[i], points[i + cols]);
    }
  }
}

function renderMarket(screen, state, bankObj, rect) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const M = bankObj.minigame;
  const { x, y, w, h } = rect;

  screen.fillRect(x, y, w, h, ' ', THEME.text, hex('#0c151c'));
  screen.pushClip(x, y, w, h);

  let curY = y;

  const activeGoods = M.goodsById.filter((g) => g && g.active);
  const hiddenCount = activeGoods.filter((g) => g.hidden).length;
  const chartMode = M.graphLines ? 'line' : 'bars';
  state.marketChartMode = chartMode;

  // 1. Header Bar: Stock Market + Profits + Next Tick + [Bars/Line] [Show] [Expand] [x]
  const tickSec = Math.max(0, Math.ceil((M.secondsPerTick - M.tickT / G.fps)));
  const profitColor = M.profit >= 0 ? THEME.green : THEME.red;
  const profitStr = `${M.profit >= 0 ? '+' : '-'}$${fmt(runtime, Math.abs(M.profit), 2)}`;
  screen.fillRect(x, curY, w, 1, ' ', THEME.gold, hex('#132433'));

  let rEdge = x + w - 4;
  button(screen, state, rEdge, curY, 3, 'x', {
    id: 'mgClose',
    z: 20,
    hover: mouse.y === curY && mouse.x >= rEdge && mouse.x < rEdge + 3,
    fg: THEME.red,
    onClick: () => { state.openMinigame = null; bankObj.switchMinigame(0); },
  });
  const expLabel = state.minigameExpanded ? 'Split' : 'Expand';
  const expW = expLabel.length + 2;
  rEdge -= expW + 1;
  button(screen, state, rEdge, curY, expW, expLabel, {
    id: 'mgExpand',
    z: 20,
    hover: mouse.y === curY && mouse.x >= rEdge && mouse.x < rEdge + expW,
    fg: THEME.textMuted,
    onClick: () => { state.minigameExpanded = !state.minigameExpanded; },
  });
  const modeLbl = chartMode === 'line' ? 'Line' : 'Bars';
  const modeW = modeLbl.length + 2;
  rEdge -= modeW + 1;
  if (rEdge > x + 2) {
    button(screen, state, rEdge, curY, modeW, modeLbl, {
      id: 'marketChartModeBtn',
      z: 20,
      hover: mouse.y === curY && mouse.x >= rEdge && mouse.x < rEdge + modeW,
      fg: THEME.cyan,
      onClick: () => { runtime.fireElementClick('bankGraphLines'); },
      tooltip: () => `<div class="name">Chart Display Mode</div><div class="line"></div>Switch between Bars and Line price history chart.`,
    });
  }
  if (hiddenCount > 0) {
    const shLbl = w < 44 ? 'All' : `Show(${hiddenCount})`;
    const shW = shLbl.length + 2;
    rEdge -= shW + 1;
    if (rEdge > x + 2) {
      button(screen, state, rEdge, curY, shW, shLbl, {
        id: 'marketShowAllBtn',
        z: 20,
        hover: mouse.y === curY && mouse.x >= rEdge && mouse.x < rEdge + shW,
        fg: THEME.amber,
        onClick: () => {
          for (const g of activeGoods) {
            g.hidden = false;
            M.updateGoodStyle(g.id);
          }
          M.checkGraphScale();
        },
        tooltip: () => `<div class="name">Show All Stocks</div><div class="line"></div>Unhide all ${hiddenCount} hidden stock rows.`,
      });
    }
  }
  screen.drawText(x + 1, curY, w < 51 ? profitStr : `Market  ${profitStr}  ${fmtSeconds(tickSec)}`, profitColor, hex('#132433'), ATTR_BOLD, Math.max(0, rEdge - x - 2));
  curY++;

  // 2. Management Bar: [Office] [Hire Broker] [Loan 1] [Loan 2] [Loan 3]
  let bx = x + 1;
  const curOffice = M.offices[M.officeLevel];
  const nextOffice = M.offices[M.officeLevel + 1];
  const officeLabel = w < 52 ? `Office ${M.officeLevel + 1}` : nextOffice ? `Office: ${curOffice.name} (Up)` : `Office: ${curOffice.name} (Max)`;
  const officeW = Math.min(26, officeLabel.length + 2);
  button(screen, state, bx, curY, officeW, officeLabel, {
    id: 'bankOfficeBtn',
    z: 20,
    hover: mouse.y === curY && mouse.x >= bx && mouse.x < bx + officeW,
    fg: nextOffice ? THEME.amber : THEME.gold,
    onClick: () => runtime.fireElementClick('bankOfficeUpgrade'),
    tooltip: () => safeTooltip(() => M.officeTooltip()()),
  });
  bx += officeW + 1;

  const maxBrokers = M.getMaxBrokers();
  const brokerPrice = M.getBrokerPrice();
  const canBroker = M.brokers < maxBrokers && G.cookies >= brokerPrice;
  const overheadPct = (20 * Math.pow(0.95, M.brokers || 0)).toFixed(1);
  const brkLabel = w < 38 ? `Brk ${M.brokers} ${overheadPct}%` : `Brk ${M.brokers}/${maxBrokers} (${overheadPct}%)`;
  const brkW = brkLabel.length + 2;
  if (bx + brkW < x + w) {
    button(screen, state, bx, curY, brkW, brkLabel, {
      id: 'bankBrokerBtn',
      z: 20,
      disabled: M.brokers >= maxBrokers,
      hover: mouse.y === curY && mouse.x >= bx && mouse.x < bx + brkW,
      fg: canBroker ? THEME.green : THEME.textMuted,
      onClick: () => runtime.fireElementClick('bankBrokersBuy'),
      tooltip: () => safeTooltip(() => M.brokersTooltip()()),
    });
    bx += brkW + 1;
  }

  if (M.officeLevel >= 2) { bx = x + 1; curY++; }
  for (let loanId = 1; loanId <= 3; loanId++) {
    const reqOffice = loanId === 1 ? 2 : loanId === 2 ? 4 : 5;
    if (M.officeLevel < reqOffice) continue;
    const debt = G.hasBuff(`Loan ${loanId} (interest)`);
    const buff = debt || G.hasBuff(`Loan ${loanId}`);
    const lw = Math.floor((w - 4) / 3);
    const text = buff ? `${debt ? '-' : '+'}${loanId} ${fmtSeconds(buff.time / G.fps)}` : `Loan ${loanId}`;
    button(screen, state, bx, curY, lw, text, {
      id: `bankLoanBtn-${loanId}`, z: 20, disabled: !!buff,
      hover: mouse.y === curY && mouse.x >= bx && mouse.x < bx + lw,
      fg: debt ? THEME.red : buff ? THEME.green : THEME.cyan,
      onClick: () => runtime.fireElementClick(`bankLoan${loanId}`),
      tooltip: () => buff ? `<div class="name">${debt ? 'Interest' : 'Loan'} ${loanId}</div>${buff.desc}<br>${fmtSeconds(buff.time / G.fps)}` : safeTooltip(() => M.loanTooltip(loanId)()),
    });
    bx += lw + 1;
  }
  curY++;

  // 3. Live Price Chart (when height permits)
  const showChart = h >= 10 && activeGoods.length > 0;
  if (showChart) {
    const chartH = Math.min(12, Math.max(4, Math.floor(h * 0.38)));
    const chartGood = activeGoods.find(g => !g.hidden && g.id === state.selectedStockId)
      || activeGoods.find(g => !g.hidden) || activeGoods[0];
    renderStockChart(screen, M, chartGood, x + 1, curY, w - 2, chartH, chartMode);
    curY += chartH;
  }

  // 4. Scrollable Trading Table
  const stride = w < 67 ? 2 : 1;
  const tableH = Math.max(1, Math.floor((y + h - curY) / stride));
  const maxScroll = Math.max(0, activeGoods.length - tableH);
  state.scroll.market = Math.max(0, Math.min(state.scroll.market || 0, maxScroll));

  screen.hits.add({
    x,
    y: curY,
    w,
    h: tableH * stride,
    z: 19,
    id: 'marketScroll',
    onWheel: (dir) => {
      state.scroll.market = Math.max(0, Math.min(maxScroll, (state.scroll.market || 0) + dir * 2));
    },
  });

  if (activeGoods.length === 0) {
    screen.drawCentered(x, curY + Math.floor(tableH / 2), w, 'Buy Farm, Mine, Factory, etc. to unlock tradable stocks!', THEME.textMuted, hex('#0c151c'));
    screen.popClip();
    return;
  }

  const needsBar = activeGoods.length > tableH;
  const listW = needsBar ? w - 1 : w;

  for (let i = 0; i < tableH; i++) {
    const idx = (state.scroll.market || 0) + i;
    if (idx >= activeGoods.length) break;
    const g = activeGoods[idx];
    const ry = curY + i * stride;
    const isSel = state.selectedStockId === g.id;
    const rowBg = isSel ? hex('#192d3d') : (i % 2 === 0 ? hex('#101c26') : hex('#14222e'));
    screen.fillRect(x, ry, listW, stride, ' ', THEME.text, rowBg);

    const price = M.getGoodPrice(g);
    const delta = M.goodDelta(g.id);
    const maxStock = M.getGoodMaxStock(g);
    const dColor = delta > 0 ? THEME.green : delta < 0 ? THEME.red : THEME.textMuted;
    const arrow = delta > 0 ? '▲' : delta < 0 ? '▼' : '·';

    let cx = x + 1;
    // Per-stock Hide/Show toggle (Shift+Click toggles all OTHER stocks — 1:1 with minigameMarket.js:592!)
    const hHover = mouse.y === ry && mouse.x >= cx && mouse.x < cx + 2;
    button(screen, state, cx, ry, 2, g.hidden ? '+' : '-', {
      id: `mktHide-${g.id}`,
      z: 22,
      hover: hHover,
      fg: g.hidden ? THEME.amber : THEME.textDim,
      bg: hHover ? THEME.bgButtonHover : rowBg,
      onClick: (ev) => {
        if (ev && ev.shift) {
          const allOthersHidden = activeGoods.every((o) => o.id === g.id || o.hidden);
          for (const o of activeGoods) {
            if (o.id === g.id) o.hidden = false;
            else o.hidden = !allOthersHidden;
          }
        } else {
          g.hidden = !g.hidden;
        }
        for (const item of activeGoods) M.updateGoodStyle(item.id);
        M.checkGraphScale();
      },
      tooltip: () => `<div class="name">${g.hidden ? 'Show' : 'Hide'} ${g.symbol}</div><div class="line"></div>Click to ${g.hidden ? 'expand' : 'collapse'} this stock.<br><small>Shift+Click to solo/toggle all other stocks.</small>`,
    });
    cx += 3;

    // Symbol + Price + Delta + Stock (click to focus chart!)
    const symStr = g.symbol.padEnd(3);
    screen.drawText(cx, ry, symStr, g.hidden ? THEME.textDim : COLS[g.id], rowBg, g.hidden ? 0 : ATTR_BOLD, 4);
    cx += 4;
    const prStr = `$${price.toFixed(2)}`.padStart(7);
    screen.drawText(cx, ry, prStr, g.hidden ? THEME.textDim : THEME.textBright, rowBg, 0, 8);
    cx += 8;
    const dStr = `${arrow}${Math.abs(delta).toFixed(1)}%`.padStart(6);
    screen.drawText(cx, ry, dStr, g.hidden ? THEME.textDim : dColor, rowBg, 0, 7);
    cx += 7;
    const stStr = listW < 32 ? String(g.stock) : `${g.stock}/${maxStock}`.padStart(8);
    screen.drawText(cx, ry, stStr, g.hidden ? THEME.textDim : (g.stock > 0 ? THEME.cyan : THEME.textMuted), rowBg, !g.hidden && g.stock > 0 ? ATTR_BOLD : 0, 9);

    // Click left info area to display this stock in chart + show goodTooltip on hover
    screen.hits.add({
      x: x + 4,
      y: ry,
      w: Math.max(8, cx + 8 - (x + 4)),
      h: 1,
      z: 21,
      id: `mktGoodInfo-${g.id}`,
      onClick: () => { state.selectedStockId = g.id; },
      tooltip: () => safeTooltip(() => M.goodTooltip(g.id)()),
    });

    if (g.hidden) {
      screen.drawRight(cx + 9, ry, Math.max(6, x + listW - (cx + 9) - 1), '(hidden)', THEME.textDim, rowBg);
      continue;
    }

    // Right-aligned Buy/Sell buttons: [+1][+10][Max] [-1][-10][All] (plus +100/-100 when wide!)
    const actions = listW >= 24
      ? [
          { lbl: '+1', n: 1 },
          { lbl: '+10', n: 10 },
          { lbl: '+100', n: 100 },
          { lbl: 'Max', n: 10000 },
          { lbl: '-1', n: -1 },
          { lbl: '-10', n: -10 },
          { lbl: '-100', n: -100 },
          { lbl: 'All', n: -10000 },
        ]
      : [
          { lbl: '+1', n: 1 },
          { lbl: '+10', n: 10 },
          { lbl: 'Max', n: 10000 },
          { lbl: '-1', n: -1 },
          { lbl: '-10', n: -10 },
          { lbl: 'All', n: -10000 },
        ];

    const gap = listW < 32 ? 0 : 1;
    const totalBtnW = actions.reduce((s, a) => s + a.lbl.length + gap, 0);
    const actionY = ry + stride - 1;
    let ax = stride === 1 ? x + listW - totalBtnW : x + Math.max(0, Math.floor((listW - totalBtnW) / 2));
    for (const act of actions) {
      if (!gap && act.n === -1 && listW >= totalBtnW + 2) ax += 1;
      const bw = act.lbl.length;
      if (ax + bw > x + listW) break;
      const isBuy = act.n > 0;
      const disabled = isBuy ? (g.stock >= maxStock) : (g.stock <= 0);
      const hover = mouse.y === actionY && mouse.x >= ax && mouse.x < ax + bw;
      button(screen, state, ax, actionY, bw, act.lbl, {
        id: `mktAct-${g.id}-${act.n}`,
        z: 22,
        disabled,
        hover,
        fg: disabled ? THEME.textDim : isBuy ? THEME.green : THEME.red,
        bg: hover && !disabled ? THEME.bgButtonHover : isBuy
          ? (act.n === 1 || act.n === 100 ? 0x183626 : 0x10261a)
          : (act.n === -1 || act.n === -100 ? 0x401e22 : 0x281619),
        onClick: () => {
          state.selectedStockId = g.id;
          if (isBuy) M.buyGood(g.id, act.n);
          else M.sellGood(g.id, -act.n);
        },
        tooltip: () => safeTooltip(() => M.tradeTooltip(g.id, act.n)()),
      });
      ax += bw + gap;
    }
  }

  if (needsBar) {
    screen.drawScrollbar(x + w - 1, curY, tableH * stride, state.scroll.market || 0, activeGoods.length, tableH);
  }

  screen.popClip();
}

module.exports = { renderMarket, renderStockChart };
