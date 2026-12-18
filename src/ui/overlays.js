'use strict';

/**
 * All Floating & Modal Overlays (strictly Z-ordered):
 * - z=88  Choice Selector & Full Jukebox (Milk / Background / Chime / Jukebox)
 * - z=90  Notifications (Game.Notes toast stack with icons & hover crateTooltips)
 * - z=93  Shimmers (Golden Cookies, Wrath Cookies, Reindeer, Cookie Storm drops) + Rising Popups
 * - z=95  Open Sesame Debug Panel (full 1:1 Dev Tools + Forced Golden Cookie Effects)
 * - z=97  Sleep Mode Overlay (when Game.timedout is active)
 * - z=100 Genuine Cookie Clicker Game.Prompt Modals (all 22+ prompt types including GiftSend/GiftRedeem/GiftSendReady/ModData!)
 * - z=102 Custom File Save / Load Modal
 * - z=105 Help & Shortcuts Overlay
 * - z=120 Floating Hover Tooltip (with real decoded icons.png / gardenPlants.png sprites!)
 */

const {
  THEME,
  hex,
  ATTR_BOLD,
  ATTR_DIM,
  ATTR_ITALIC,
  truncateText,
  stringDisplayWidth,
} = require('../tui/screen');
const { blitHalfBlock } = require('../tui/sprites');
const { fmt, safeTooltip } = require('./helpers');
const { stripHtml, parseRichHtml, drawRichLines } = require('../tui/richtext');
const { copyToClipboard, readFromClipboard } = require('../tui/clipboard');
const { MENU, dialog, button, section, caption, panel, plaque } = require('./menu-style');
const { drawPrice } = require('./right-panel');

/* ============================================================================
   1. SHIMMERS (Golden Cookies, Wrath Cookies, Reindeer, Cookie Storm)
   ============================================================================ */
function renderShimmers(screen, state) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const shimmers = G.shimmers || [];
  if (shimmers.length === 0) return;

  const w = screen.width;
  const h = screen.height;
  const winW = Math.max(300, G.windowW || 1200);
  const winH = Math.max(200, G.windowH || 720);


  for (let i = 0; i < shimmers.length; i++) {
    const s = shimmers[i];
    const isReindeer = s.type === 'reindeer';
    const isWrath = !isReindeer && !!s.wrath;
    const isStorm = !isReindeer && s.force === 'cookie storm drop';

    const spW = isReindeer ? 10 : isStorm ? 6 : 8;
    const spH = isReindeer ? 5 : isStorm ? 3 : 4;

    // The engine updates the element style every tick. Consume it directly
    // so the lifetime and visual envelope use the same clock, even on pause.
    const style = s.l?.style;
    const opacity = style?.opacity;
    const alpha = opacity == null || opacity === '' || !Number.isFinite(+opacity)
      ? 1 : Math.min(1, Math.max(0, Number(opacity)));
    const transform = String(style?.transform || '');
    const scale = Number(transform.match(/scale\(([\d.e+-]+)\)/)?.[1] ?? 1);
    const angle = Number(transform.match(/rotate\(([-.\d]+)deg\)/)?.[1] || 0) * Math.PI / 180;
    const steps = screen.pixels ? 4 : 1;
    const size = isReindeer ? spW : Math.round(Math.min(spW*scale,w-2,(h-3)*2)*steps)/steps;
    const art = isReindeer ? ['frostedReindeer.png'] :
      G.season === 'easter' ? ['bunnies.png', (s.id%4)*96, isWrath ? 96 : 0, 96, 96] :
      G.season === 'valentines' ? ['hearts.png',(s.id%8)*96,0,96,96] :
      G.season === 'fools' ? [isWrath ? 'wrathContract.png' : 'contract.png'] :
      G.season === 'halloween' && isWrath ? ['spookyCookie.png'] :
      [isWrath ? 'wrathCookie.png' : 'goldCookie.png'];

    let sx, sy;
    if (isReindeer) {
      const progress = s.dur > 0 ? 1 - Math.max(0, Math.min(1, s.life / (G.fps * s.dur))) : 0.5;
      const bounce = Math.abs(Math.sin((s.life || 0) * 0.1)) * 4;
      sx = progress * (w - spW - 2) + 1;
      sy = ((s.y ?? winH * 0.45) / winH) * (h - spH - 3) - bounce + 2;
    } else {
      sx = Math.round(((s.x ?? winW * 0.5) / winW) * (w - spW - 2)) + 1;
      sy = Math.round(((s.y ?? winH * 0.4) / winH) * (h - spH - 3)) + 2;
    }
    sx = Math.max(1, Math.min(w - spW - 1, sx));
    sy = Math.max(2, Math.min(h - spH - 1, sy));

    const hover = mouse.x >= sx && mouse.x < sx + spW && mouse.y >= sy && mouse.y < sy + spH;

    if (alpha > 0 && size > 0) {
      const [file, ax=0, ay=0, aw=0, ah=0] = art;
      const sprite = sprites?.getRotatedSprite(file,ax,ay,aw,ah,size,size/2,isReindeer?0:angle);
      if (sprite) {
        const dx = Math.max(0,Math.min(w-size,sx+(spW-size)/2));
        const dy = Math.max(0,Math.min(h-size/2,sy+(spW-size)/4));
        blitHalfBlock(screen,sprite,dx,dy,{ alphaScale:alpha,brightness:hover?1.2:1,keepText:true });
      } else {
        const label = isReindeer ? 'REINDEER' : isWrath ? 'WRATH' : 'GOLDEN';
        screen.drawOverlayText(sx,sy,label,isWrath?MENU.red:THEME.gold,spW,alpha);
      }
    }

    const hitW = Math.max(1,Math.round(size));
    const hitH = Math.max(1,Math.round(size/2));
    screen.hits.add({
      x: Math.max(0,Math.min(w-hitW,Math.round(sx+(spW-hitW)/2))),
      y: Math.max(0,Math.min(h-hitH,Math.round(sy+(spH-hitH)/2))),
      w: hitW,
      h: hitH,
      z: 93,
      id: `shimmer-${s.id}`,
      onClick: (ev) => runtime.clickShimmer(s, ev.x, ev.y),
      tooltip: () =>
        isReindeer
          ? `<div class="name">Reindeer!</div><div class="line"></div>Click fast to catch this festive reindeer!`
          : isWrath
          ? `<div class="name">Wrath Cookie</div><div class="line"></div><span class="red">Click at your own risk... or reward!</span>`
          : `<div class="name">Golden Cookie!</div><div class="line"></div><span class="green">Click before it vanishes!</span>`,
    });
  }
}

/* ============================================================================
   1B. FLOATING GAME POPUPS (Golden/Wrath Cookies, Reindeer, Wrinklers, Spells, Garden)
   ============================================================================ */
function renderPopups(screen, state) {
  const { runtime } = state;
  const G = runtime.Game;
  const popups = runtime.getActivePopups();
  if (popups.length === 0) return;

  const w = screen.width;
  const h = screen.height;
  const winW = Math.max(300, G.windowW || 1200);
  const winH = Math.max(200, G.windowH || 720);
  const now = Date.now();

  const recent = popups.slice(-6);
  for (let i = 0; i < recent.length; i++) {
    const p = recent[i];
    const age = (now - p.createdAt) / Math.max(1, p.ttl);
    if (age >= 1) continue;

    const lines = parseRichHtml(p.text, Math.min(44, Math.max(20, w - 6)));
    if (lines.length === 0) continue;

    let contentW = 12;
    for (const ln of lines) {
      if (ln.divider) continue;
      let lw = 0;
      for (const sp of ln) lw += stringDisplayWidth(sp.text);
      if (lw > contentW) contentW = lw;
    }
    const boxW = Math.min(w - 4, contentW + 4);
    const maxLines = Math.min(lines.length, 4);
    const boxH = maxLines + 2;

    const baseX = p.termX != null
      ? p.termX - Math.floor(boxW / 2)
      : p.x
      ? Math.round(p.x / winW * w - boxW / 2)
      : Math.floor((w - boxW) / 2);
    const baseY = p.termY != null
      ? p.termY - Math.floor(boxH / 2)
      : p.y
      ? Math.round(p.y / winH * h - boxH / 2)
      : Math.floor(h * 0.35);

    const floatRise = screen.pixels ? age*4 : Math.round(age*4);
    const px = Math.max(1,Math.min(w-boxW-1,baseX));
    const py = Math.max(1,Math.min(h-boxH-1,baseY-floatRise));
    const opacity = Math.min(1,(1-age)/0.28);
    const negative = /ruin|clot|backfire|lost|cursed/i.test(stripHtml(p.text));
    for (let r = 0; r < maxLines; r++) {
      if (!Array.isArray(lines[r])) continue;
      const flat = lines[r].map(s=>s.text).join('').trim();
      const fg = r ? THEME.textBright : negative ? MENU.red : THEME.gold;
      caption(screen,px+2,py+1+r,boxW-4,flat,fg,1,opacity);
    }
  }
}

/* ============================================================================
   2. CHOICE SELECTOR & FULL JUKEBOX (Milk / Background / Chime / Jukebox)
   ============================================================================ */
function renderJukeboxOverlay(screen, state, upg) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const jb = G.jukebox;
  const sounds = (jb && jb.sounds) || [];
  const musicTracks = [
    { file: 'click.mp3', name: 'Click (C418)' },
    { file: 'preclick.mp3', name: 'Preclick (C418)' },
    { file: 'grandmapocalypse.mp3', name: 'Grandmapocalypse (C418)' },
    { file: 'ascend.mp3', name: 'Ascend (C418)' },
  ];

  const boxW = Math.min(screen.width - 4, 60);
  const boxH = Math.min(screen.height - 4, 21);
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Jukebox','choiceSelClose',()=>upg.buy(),89);
  screen.hits.add({ x: bx, y: by, w: boxW, h: boxH, z: 87, barrier: true, id: 'choiceSelBg', onClick: () => {} });

  // Top section: C418 Music Player Controls
  let ry = by + 2;
  const curTrack = musicTracks[state.jukeboxTrackIdx % musicTracks.length];
  screen.drawText(bx + 2, ry, `Music: ${curTrack.name}`, THEME.cyan, THEME.bgModal, ATTR_BOLD, boxW - 4);
  ry++;

  let mx = bx + 2;
  const mBtns = [
    {
      id: 'jbTrackPrev',
      lbl: '< Track',
      onClick: () => {
        if (jb) jb.trackAuto = false;
        state.jukeboxPaused = false;
        state.jukeboxTrackIdx = (state.jukeboxTrackIdx - 1 + musicTracks.length) % musicTracks.length;
        if (state.app) state.app._syncMusic(true);
      },
    },
    {
      id: 'jbTrackPlay',
      lbl: state.jukeboxPaused ? 'Play' : 'Pause',
      fg: state.jukeboxPaused ? THEME.green : THEME.amber,
      onClick: () => {
        state.jukeboxPaused = !state.jukeboxPaused;
        if (state.app) state.app._syncMusic(true);
      },
    },
    {
      id: 'jbTrackNext',
      lbl: 'Track >',
      onClick: () => {
        if (jb) jb.trackAuto = false;
        state.jukeboxPaused = false;
        state.jukeboxTrackIdx = (state.jukeboxTrackIdx + 1) % musicTracks.length;
        if (state.app) state.app._syncMusic(true);
      },
    },
    {
      id: 'jbTrackAuto',
      lbl: `Auto: ${jb && jb.trackAuto ? 'ON' : 'OFF'}`,
      active: !!(jb && jb.trackAuto),
      fg: jb && jb.trackAuto ? THEME.green : THEME.textMuted,
      onClick: () => {
        if (jb) jb.trackAuto = !jb.trackAuto;
        if (state.app) state.app._syncMusic(true);
      },
    },
    {
      id: 'jbTrackLoop',
      lbl: `Loop: ${jb && jb.trackLooped ? 'ON' : 'OFF'}`,
      active: !!(jb && jb.trackLooped),
      fg: jb && jb.trackLooped ? THEME.gold : THEME.textMuted,
      onClick: () => {
        if (jb) jb.trackLooped = !jb.trackLooped;
        state.app._syncMusic(true);
      },
    },
  ];
  for (const b of mBtns) {
    const bw = b.lbl.length + 1;
    if (mx + bw > bx + boxW - 2) break;
    button(screen,state,mx, ry, bw, b.lbl, {
      id: b.id,
      z: 89,
      active: !!b.active,
      hover: mouse.y === ry && mouse.x >= mx && mouse.x < mx + bw,
      fg: b.fg || THEME.textBright,
      onClick: b.onClick,
    });
    mx += bw + 1;
  }
  ry += 2;

  // Middle section: Sound Effects controls
  const curSndIdx = Math.max(0, Math.min(sounds.length - 1, (jb && jb.onSound) || 0));
  const curSndName = sounds[curSndIdx] || 'tick';
  screen.drawHLine(bx + 2, ry - 1, boxW - 4, THEME.border, THEME.bgModal, '─');
  screen.drawText(bx + 2, ry, `SFX (${curSndIdx + 1}/${sounds.length}): ${curSndName}.mp3`, THEME.gold, THEME.bgModal, ATTR_BOLD, boxW - 4);
  ry++;

  let sx = bx + 2;
  const sBtns = [
    { id: 'jbSfxPrev', lbl: '< Prev', onClick: () => jb && jb.setSound(curSndIdx - 1) },
    { id: 'jbSfxPlay', lbl: '♪ Play SFX', fg: THEME.green, onClick: () => jb && jb.setSound(curSndIdx) },
    { id: 'jbSfxNext', lbl: 'Next >', onClick: () => jb && jb.setSound(curSndIdx + 1) },
    { id: 'jbSfxRand', lbl: 'Random', fg: THEME.cyan, onClick: () => jb && jb.setSound(Math.floor(Math.random() * sounds.length)) },
  ];
  for (const b of sBtns) {
    const bw = b.lbl.length + 2;
    if (sx + bw > bx + boxW - 2) break;
    button(screen,state,sx, ry, bw, b.lbl, {
      id: b.id,
      z: 89,
      hover: mouse.y === ry && mouse.x >= sx && mouse.x < sx + bw,
      fg: b.fg || THEME.textBright,
      onClick: b.onClick,
    });
    sx += bw + 1;
  }
  ry += 2;

  // Scrollable list of all Cookie Clicker SFX
  const listH = Math.max(2, by + boxH - 1 - ry);
  const maxScroll = Math.max(0, sounds.length - listH);
  state.scroll.jukebox = Math.max(0, Math.min(state.scroll.jukebox || 0, maxScroll));

  screen.hits.add({
    x: bx + 1,
    y: ry,
    w: boxW - 2,
    h: listH,
    z: 88,
    id: 'jukeboxScroll',
    onWheel: (dir) => {
      state.scroll.jukebox = Math.max(0, Math.min(maxScroll, (state.scroll.jukebox || 0) + dir * 2));
    },
  });

  const listW = sounds.length > listH ? boxW - 5 : boxW - 4;
  for (let i = 0; i < listH; i++) {
    const idx = (state.scroll.jukebox || 0) + i;
    if (idx >= sounds.length) break;
    const sName = sounds[idx];
    const rowY = ry + i;
    const isSel = idx === curSndIdx;
    const hover = mouse.y === rowY && mouse.x >= bx + 2 && mouse.x < bx + 2 + listW;
    const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : THEME.bgPanel;
    screen.fillRect(bx + 2, rowY, listW, 1, ' ', THEME.text, bg);
    screen.drawText(bx + 3, rowY, `${isSel ? '♪ ' : '  '}${String(idx + 1).padStart(2)}. ${sName}.mp3`, isSel ? THEME.gold : THEME.textBright, bg, isSel ? ATTR_BOLD : 0, listW - 2);
    screen.hits.add({
      x: bx + 2,
      y: rowY,
      w: listW,
      h: 1,
      z: 89,
      id: `jbSfxRow-${idx}`,
      onClick: () => jb && jb.setSound(idx),
    });
  }
  if (sounds.length > listH) {
    screen.drawScrollbar(bx + boxW - 2, ry, listH, state.scroll.jukebox || 0, sounds.length, listH);
  }
}

function renderChoiceSelector(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  if (G.choiceSelectorOn == null || G.choiceSelectorOn === -1) return;

  const upg = G.UpgradesById[G.choiceSelectorOn];
  if (!upg) return;

  // Jukebox returns an HTML string from choicesFunction(), NOT an array — render dedicated interactive Jukebox!
  if (upg.name === 'Jukebox') {
    return renderJukeboxOverlay(screen, state, upg);
  }

  const choices = Array.isArray(G.choiceSelectorChoices) ? G.choiceSelectorChoices.filter(Boolean) : [];
  const boxW = Math.min(screen.width - 4, 52);
  const maxListH = Math.min(14, Math.max(4, screen.height - 10));
  const boxH = Math.min(screen.height - 4, choices.length > 0 ? Math.min(choices.length, maxListH) + 4 : 7);
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,upg.dname || upg.name,'choiceSelClose',()=>upg.buy(),89);
  screen.hits.add({ x: bx, y: by, w: boxW, h: boxH, z: 87, barrier: true, id: 'choiceSelBg', onClick: () => {} });

  const listY = by + 2;
  const listH = Math.max(1, boxH - 3);
  const maxScroll = Math.max(0, choices.length - listH);
  state.scroll.choiceSel = Math.max(0, Math.min(state.scroll.choiceSel || 0, maxScroll));

  screen.hits.add({
    x: bx + 1,
    y: listY,
    w: boxW - 2,
    h: listH,
    z: 88,
    id: 'choiceSelScroll',
    onWheel: (dir) => {
      state.scroll.choiceSel = Math.max(0, Math.min(maxScroll, (state.scroll.choiceSel || 0) + dir));
    },
  });

  for (let i = 0; i < listH; i++) {
    const idx = (state.scroll.choiceSel || 0) + i;
    if (idx >= choices.length) break;
    const ch = choices[idx];
    const ry = listY + i;
    const isSel = String(ch.id) === String(G.choiceSelectorSelected);
    const hover = mouse.y === ry && mouse.x >= bx + 2 && mouse.x < bx + boxW - 2;
    const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : THEME.bgPanel;
    screen.fillRect(bx + 2, ry, boxW - 4, 1, ' ', THEME.text, bg);
    screen.drawText(bx + 3, ry, `${isSel ? '* ' : '  '}${stripHtml(ch.name)}`, isSel ? THEME.gold : THEME.textBright, bg, isSel ? ATTR_BOLD : 0, boxW - 6);

    screen.hits.add({
      x: bx + 2,
      y: ry,
      w: boxW - 4,
      h: 1,
      z: 89,
      id: `choicePick-${ch.id}`,
      onClick: () => {
        upg.choicesPick(ch.id);
        if (G.choiceSelectorOn === upg.id) upg.buy();
        G.choiceSelectorOn = -1;
      },
    });
  }
}

/* ============================================================================
   3. NOTIFICATIONS (Game.Notes toast stack)
   ============================================================================ */
function renderNotifications(screen, state) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const notes = (G.Notes || []).filter(Boolean);
  if (notes.length === 0) return;

  const shown = notes.slice(0, 2).reverse();
  const toastW = Math.min(screen.width-2,54,Math.max(38,Math.floor(screen.width*0.42)));
  const tx = Math.floor((screen.width - toastW) / 2);
  let ty = screen.height - 2;

  if (notes.length > 1) {
    const closeAllLbl = ` Close all (${notes.length}) `;
    const cw = closeAllLbl.length;
    const cx = tx + Math.floor((toastW - cw) / 2);
    button(screen,state,cx,ty,cw,closeAllLbl,{
      id: 'closeAllNotes',
      z: 92,
      hover: mouse.y === ty && mouse.x >= cx && mouse.x < cx + cw,
      fg: THEME.textMuted,
      onClick: () => G.CloseNotes(),
    });
    ty -= 1;
  }

  for (let i = shown.length - 1; i >= 0; i--) {
    const n = shown[i];
    const title = stripHtml(n.title || '');
    const desc = stripHtml(n.desc || '').replace(/\s+/g, ' ').trim();
    const sp = Array.isArray(n.pic) && n.pic.length >= 2 && sprites?.getIcon(n.pic,4,2);
    const textX = tx + (sp ? 7 : 2);
    const textW = tx+toastW-2-textX;
    const lines = parseRichHtml(n.desc,textW).filter(Array.isArray);
    const body = lines.slice(0,2).map(line=>line.map(s=>s.text).join('').trim());
    if (lines.length > 2) body[1] = truncateText(body[1].trimEnd()+' ...',textW);
    const boxH = 4;
    ty -= boxH;
    if (ty < 3) break;

    const hover = mouse.x >= tx && mouse.x < tx+toastW && mouse.y >= ty && mouse.y < ty+boxH;
    const toastBg = hover ? 0x3a2b1f : 0x221913;
    const borderCol = hover ? THEME.gold : 0xc28a44;
    screen.drawBox(tx,ty,toastW,boxH,{fg:borderCol,bg:toastBg});
    panel(screen,tx,ty,toastW,boxH,toastBg,borderCol);
    if (sp) {
      if (screen.pixels) plaque(screen,tx+1,ty+0.5,5,3,0x28190d,0x916539);
      blitHalfBlock(screen,sp,tx+(screen.pixels?1.5:2),ty+1,{ brightness:hover?1.15:1 });
    }
    const first = screen.pixels ? ty+(body.length>1 ? 0.45 : 0.85) : ty;
    if (screen.pixels) screen.drawOverlayText(textX,first,title,MENU.gold,textW-3);
    else screen.drawText(tx+2,ty,' '+truncateText(title,toastW-8)+' ',MENU.gold,toastBg,ATTR_BOLD);
    body.forEach((line,k)=>screen.drawOverlayText(textX,first+1+k,line,
      k ? MENU.ink : 0xffffff,textW,1,body.length === 1 ? ATTR_BOLD : 0));

    const closeX = tx+toastW-4;
    const hot = mouse.y === ty && mouse.x >= closeX && mouse.x < closeX+3;
    if (screen.pixels) caption(screen,closeX,ty+0.28,3,'x',hot?0xffffff:MENU.red);
    else screen.drawText(closeX,ty,' x ',MENU.red,toastBg,ATTR_BOLD);
    screen.hits.add({x:closeX,y:ty,w:3,h:1,id:`closeNote-${n.id}`,z:92,
      onClick:()=>G.CloseNote(n.id)});

    const noteTooltipFn = () => {
      if (n.tooltip) {
        try {
          if (typeof n.tooltip === 'function') return String(n.tooltip() || '');
          const res = runtime.runCode(`(${n.tooltip})()`);
          if (res) return String(res);
        } catch {
          // fall back below
        }
      }
      if (desc && G.Achievements && G.Achievements[desc]) {
        return safeTooltip(() => G.crateTooltip(G.Achievements[desc], 'stats'));
      }
      return `<div class="name">${title || 'Notification'}</div><div class="line"></div>${n.desc || ''}`;
    };

    screen.hits.add({
      x: tx,
      y: ty,
      w: toastW,
      h: boxH,
      z: 90,
      barrier: true, id: `noteBox-${n.id}`,
      onClick: () => G.CloseNote(n.id),
      tooltip: noteTooltipFn,
    });
  }
}

/* ============================================================================
   4. OPEN SESAME DEBUG PANEL (1:1 with main.js Game.OpenSesame!)
   ============================================================================ */
function renderSesamePanel(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  if (!G.sesame || !state.showSesame) return;

  const w = Math.min(60, screen.width - 4);
  const h = Math.min(22, screen.height - 4);
  const x = 2;
  const y = 2;

  screen.drawBox(x, y, w, h, {
    fg: THEME.pink,
    bg: THEME.bgModal,
    title: 'Open Sesame (Dev Tools)',
    titleFg: THEME.pink,
    double: true,
  });
  screen.hits.add({ x, y, w, h, z: 94, barrier: true, id: 'sesameBg', onClick: () => {} });
  button(screen, state, x + w - 4, y, 3, 'x', {
    id: 'sesameClose',
    z: 96,
    hover: mouse.y === y && mouse.x >= x + w - 4 && mouse.x < x + w - 1,
    fg: THEME.red,
    onClick: () => { state.showSesame = false; },
  });

  // Tab bar: [General Tools] [Forced Golden Effects]
  const tab = state.sesameTab || 'general';
  button(screen, state, x + 2, y + 1, 15, 'General Tools', {
    id: 'sesameTab-general',
    z: 96,
    active: tab === 'general',
    hover: mouse.y === y + 1 && mouse.x >= x + 2 && mouse.x < x + 17,
    fg: tab === 'general' ? THEME.gold : THEME.textMuted,
    onClick: () => { state.sesameTab = 'general'; },
  });
  button(screen, state, x + 18, y + 1, 20, 'Golden Cookie FX', {
    id: 'sesameTab-golden',
    z: 96,
    active: tab === 'golden',
    hover: mouse.y === y + 1 && mouse.x >= x + 18 && mouse.x < x + 38,
    fg: tab === 'golden' ? THEME.gold : THEME.textMuted,
    onClick: () => { state.sesameTab = 'golden'; },
  });

  let actions = [];
  if (tab === 'golden') {
    actions = [
      ['Golden Cookie', () => runtime.runCode("new Game.shimmer('golden');")],
      ['Wrath Cookie', () => runtime.runCode("new Game.shimmer('golden',{wrath:true});")],
      ['Spawn Reindeer', () => runtime.runCode("new Game.shimmer('reindeer');")],
      ['Spawn Wrinkler', () => G.SpawnWrinkler()],
      ['Pop Wrinklers', () => G.CollectWrinklers()],
    ];
    const choices = G.goldenCookieChoices || [];
    for (let i = 0; i < choices.length; i += 2) {
      const label = choices[i];
      const force = choices[i + 1];
      if (!label || !force) continue;
      actions.push([
        label,
        () => runtime.runCode(`var s=new Game.shimmer('golden');s.force=${JSON.stringify(force)};`),
      ]);
    }
  } else {
    actions = [
      ['Ascend', () => G.Ascend(1)],
      ['x10', () => { G.cookies = Math.max(10, G.cookies * 10); G.cookiesEarned = Math.max(10, G.cookiesEarned * 10); }],
      ['/10', () => { G.cookies /= 10; G.cookiesEarned /= 10; }],
      ['x1k', () => { G.cookies = Math.max(1000, G.cookies * 1000); G.cookiesEarned = Math.max(1000, G.cookiesEarned * 1000); }],
      ['/1k', () => { G.cookies /= 1000; G.cookiesEarned /= 1000; }],
      ['Buy 100 all', () => { for (const b of G.ObjectsById) b.buyFree(100); }],
      ['Sell 100 all', () => { for (const b of G.ObjectsById) b.sell(100); }],
      ['+10 lumps', () => G.gainLumps(10)],
      ['+1k lumps', () => G.gainLumps(1000)],
      ['Reset levels', () => { for (const b of G.ObjectsById) { b.level = 0; b.onMinigame = false; b.refresh(); } G.recalculateGains = 1; }],
      ['HC x1k', () => { G.cookiesReset += G.HowManyCookiesReset((G.heavenlyChips || 1) * 1000); G.EarnHeavenlyChips(0, true); G.recalculateGains = 1; }],
      ['Ruin The Fun', () => G.RuinTheFun(1)],
      ['All debugs', () => G.GetAllDebugs()],
      ['No upgrades', () => G.SetAllUpgrades(0)],
      ['All upgrades', () => G.SetAllUpgrades(1)],
      ['No achievs', () => G.SetAllAchievs(0)],
      ['All achievs', () => G.SetAllAchievs(1)],
      ['Reset specials', () => { G.santaLevel = 0; G.dragonLevel = 0; }],
      ['Max specials', () => G.MaxSpecials()],
      ['Reset refills', () => { G.lumpRefill = 0; }],
      ['Re-seed', () => { G.seed = G.makeSeed(); }],
      ['Max heralds', () => { G.heralds = 100; G.externalDataLoaded = true; G.recalculateGains = 1; }],
      ['Minigames Lv10', () => { for (const n of ['Farm', 'Bank', 'Temple', 'Wizard tower']) { G.Objects[n].level = Math.max(10, G.Objects[n].level); } G.LoadMinigames(); }],
      ['Wipe', () => G.SesameReset()],
    ];
  }

  let ay = y + 3;
  let ax = x + 2;
  for (let i = 0; i < actions.length; i++) {
    const [lbl, fn] = actions[i];
    const bw = Math.min(w - 4, lbl.length + 2);
    if (ax + bw > x + w - 2) {
      ax = x + 2;
      ay += 2;
    }
    if (ay >= y + h - 1) break;
    button(screen, state, ax, ay, bw, lbl, {
      id: `sesameAct-${tab}-${i}`,
      z: 96,
      hover: mouse.y === ay && mouse.x >= ax && mouse.x < ax + bw,
      fg: lbl === 'Wipe' || lbl === 'Ruin The Fun' ? THEME.red : THEME.gold,
      onClick: fn,
    });
    ax += bw + 1;
  }
}

/* ============================================================================
   4B. SLEEP MODE OVERLAY (1:1 with Game.Timeout / Game.Resume!)
   ============================================================================ */
function renderSleepOverlay(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  if (!G.timedout) return;

  const sw = screen.width;
  const sh = screen.height;
  screen.hits.add({ x: 0, y: 0, w: sw, h: sh, z: 97, id: 'sleepBackdrop', onClick: () => G.Resume() });

  const boxW = Math.min(sw - 4, 58);
  const boxH = 9;
  const bx = Math.floor((sw - boxW) / 2);
  const by = Math.floor((sh - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Sleep Mode');

  const msg = G.Has('Twin Gates of Transcendence')
    ? 'Cookie Clicker is in sleep mode and generating offline CpS.'
    : 'Cookie Clicker is in sleep mode to save resources while inactive.';
  screen.drawCentered(bx + 2, by + 2, boxW - 4, msg, THEME.textBright, THEME.bgModal, 0);
  screen.drawCentered(bx + 2, by + 4, boxW - 4, 'Click below or press Space / Enter to resume.', THEME.textMuted, THEME.bgModal, ATTR_ITALIC);

  const btnW = 16;
  const btnX = bx + Math.floor((boxW - btnW) / 2);
  const btnY = by + boxH - 2;
  button(screen, state, btnX, btnY, btnW, 'Resume Bakery', {
    id: 'sleepResumeBtn',
    z: 98,
    hover: mouse.y === btnY && mouse.x >= btnX && mouse.x < btnX + btnW,
    fg: THEME.green,
    onClick: () => G.Resume(),
  });
}

/* ============================================================================
   5. GENUINE COOKIE CLICKER PROMPTS (all 22+ Game.Prompt dialogs!)
   ============================================================================ */
function syncGiftRedeemValidation(runtime, pState) {
  const gc = runtime.getElement('giftCode');
  if (gc) {
    gc.value = pState.value || '';
    try {
      gc.dispatchEvent({ type: 'keyup', keyCode: 0, preventDefault() {}, stopPropagation() {} });
    } catch {}
  }
  const errEl = runtime.getElement('giftError');
  pState.error = errEl ? stripHtml(errEl.innerHTML || '').trim() : '';
}

function triggerGiftSendWrap(state) {
  const { runtime } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const designs = G.giftBoxDesigns || [[34, 6]];
  const design = designs[pState.boxIdx % designs.length] || [34, 6];

  const amtNum = Math.max(1, Math.min(1000, parseInt(pState.amount || '1', 10) || 1));
  const amtEl = runtime.getElement('giftAmount');
  if (amtEl) amtEl.value = String(amtNum);
  const msgEl = runtime.getElement('giftMessage');
  if (msgEl) msgEl.value = String(pState.message || '').slice(0, 100);
  const boxEl = runtime.getElement('giftBoxDesign');
  if (boxEl) {
    boxEl.dataset.icon = `${design[0]} ${design[1]}`;
  }
  if (!runtime.fireElementClick('promptOption0')) {
    pState.error = 'Need at least 1 billion cookies and no active Gifted Out cooldown.';
  }
}

function ensurePromptInputState(state, runtime, prompt) {
  const promptKey = prompt.serial;
  if (state.promptInput.key === promptKey) return state.promptInput;

  let initial = '';
  let editable = false;
  let amount = '';
  let message = '';
  let boxIdx = 0;

  if (prompt.id === 'NameBakery') {
    initial = runtime.Game.bakeryName || '';
    editable = true;
  } else if (prompt.id === 'ImportSave') {
    initial = '';
    editable = true;
  } else if (prompt.id === 'ExportSave') {
    initial = runtime.exportSave();
    editable = false;
  } else if (prompt.id === 'GiftRedeem') {
    initial = '';
    editable = true;
  } else if (prompt.id === 'GiftSend') {
    const amtEl = runtime.getElement('giftAmount');
    amount = (amtEl && amtEl.value) ? String(amtEl.value) : String(1 + Math.floor(Math.random() * 999));
    message = '';
    boxIdx = 0;
    initial = amount;
    editable = true;
  } else if (prompt.id === 'GiftSendReady') {
    const gc = runtime.getElement('giftCode');
    initial = (gc && gc.value) || '';
    editable = false;
  } else {
    const ta = runtime.getElement('textareaPrompt');
    const inp = runtime.getElement('bakeryNameInput') || runtime.getElement('giftCode');
    if (ta) {
      initial = ta.value || '';
      editable = !/\breadonly\b/i.test(prompt.rawContent);
    } else if (inp) {
      initial = inp.value || '';
      editable = true;
    }
  }

  // Default promptOptionFocus to 0
  if (runtime.Game) runtime.Game.promptOptionFocus = 0;

  state.promptInput = {
    key: promptKey,
    value: initial,
    cursor: initial.length,
    editable,
    scroll: 0,
    error: '',
    field: 0,
    amount,
    message,
    boxIdx,
  };
  return state.promptInput;
}

function drawTextInputBox(screen, x, y, w, value, cursor, placeholder = '', focused = true) {
  const bg = focused ? 0x372619 : MENU.well;
  screen.fillRect(x, y, w, 1, ' ', THEME.textBright, bg);
  const innerW = Math.max(4, w - 2);
  let display = value;
  let offset = 0;
  if (value.length > innerW - 1) {
    offset = Math.max(0, cursor - (innerW - 2));
    display = value.slice(offset, offset + innerW);
  }
  if (!value && placeholder) {
    screen.drawText(x + 1, y, placeholder, THEME.textDim, bg, ATTR_ITALIC, innerW);
  } else {
    screen.drawText(x + 1, y, display, THEME.textBright, bg, 0, innerW);
  }
  if (focused) {
    const cx = x + 1 + Math.max(0, Math.min(innerW - 1, cursor - offset));
    const chAt = display[cursor - offset] || ' ';
    screen.setCell(cx, y, chAt, THEME.bgDeep, THEME.gold, ATTR_BOLD);
  }
}

function renderGamePrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  if (!G.promptOn || !runtime.activePrompt) return;

  const prompt = runtime.activePrompt;
  const pState = ensurePromptInputState(state, runtime, prompt);
  const sw = screen.width;
  const sh = screen.height;

  screen.hits.add({ x: 0, y: 0, w: sw, h: sh, z: 98, id: 'promptBackdrop', onClick: () => {} });

  // Specialized interactive modals for rich Cookie Clicker prompts:
  if (prompt.id === 'PickPermaUpgrade') return renderPickPermaUpgradePrompt(screen, state, prompt);
  if (prompt.id === 'PickDragonAura') return renderPickDragonAuraPrompt(screen, state, prompt);
  if (prompt.id === 'PickChallengeMode') return renderPickChallengeModePrompt(screen, state, prompt);
  if (prompt.id === 'ChangeLanguage') return renderChangeLanguagePrompt(screen, state, prompt);
  if (prompt.id === 'CustomizeYou') return renderCustomizeYouPrompt(screen, state, prompt);
  if (prompt.id === 'GiftSend') return renderGiftSendPrompt(screen, state, prompt);
  if (prompt.id === 'GiftSendReady') return renderGiftSendReadyPrompt(screen, state, prompt);
  if (prompt.id === 'GiftRedeem') return renderGiftRedeemPrompt(screen, state, prompt);
  if (prompt.id === 'ModData') return renderModDataPrompt(screen, state, prompt);

  // Standard / Input Prompts (NameBakery, ExportSave, ImportSave, Ascend, Reincarnate, WipeSave, SpendLump, GiftRedeemed, Generic)
  const boxW = Math.min(sw - 4, Math.max(44, Math.min(68, Math.floor(sw * 0.62))));
  const innerW = boxW - 4;
  const cleaned = prompt.rawContent.replace(/<textarea\b[^>]*>[\s\S]*?<\/textarea>/gi, '');
  const parsedLines = parseRichHtml(cleaned, innerW);
  if (!/<h[1-4]\b/i.test(cleaned)) {
    const label = prompt.id === 'SpendLump' ? 'Spend sugar lumps' : 'Confirm';
    parsedLines.unshift([{ text: label }]);
  }
  const titleLine = parsedLines.length > 0 && Array.isArray(parsedLines[0])
    ? parsedLines[0].map((s) => s.text).join('').trim()
    : (prompt.id || 'Prompt');
  const bodyLines = parsedLines.slice(1);

  const geneExport = !prompt.id && !pState.editable && !!pState.value;
  const hasInput = pState.editable || geneExport || prompt.id === 'ExportSave';
  const extraInputH = hasInput ? 4 : 0;
  const maxBodyH = Math.max(3, Math.min(bodyLines.length, sh - 12 - extraInputH));
  const boxH = Math.min(sh - 2, maxBodyH + extraInputH + 6);
  const bx = Math.floor((sw - boxW) / 2);
  const by = Math.floor((sh - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,titleLine,'promptCloseX',
    prompt.noClose ? null : ()=>G.ClosePrompt());

  let cy = by + 2;
  const maxBodyScroll = Math.max(0, bodyLines.length - maxBodyH);
  pState.scroll = Math.max(0, Math.min(pState.scroll, maxBodyScroll));
  if (maxBodyScroll) screen.hits.add({ x: bx, y: by, w: boxW, h: boxH, z: 100, id: 'promptScroll',
    onWheel: dir => { pState.scroll = Math.max(0, Math.min(pState.scroll + dir, maxBodyScroll)); } });
  drawRichLines(screen, bodyLines, bx + 2, cy, innerW, maxBodyH, THEME.bgModal, pState.scroll);
  cy += maxBodyH + 1;

  if (prompt.id === 'NameBakery') {
    drawTextInputBox(screen, bx + 2, cy, innerW, pState.value, pState.cursor, 'Type bakery name...', true);
    cy += 2;
  } else if (prompt.id === 'ExportSave') {
    const preview = pState.value.slice(0, innerW * 2);
    screen.drawText(bx + 2, cy, truncateText(preview, innerW), THEME.cyan, hex('#081018'), 0, innerW);
    cy += 1;
    let ex = bx + 2;
    button(screen,state,ex, cy, 20, 'Copy to Clipboard', {
      id: 'exportCopyClip',
      z: 101,
      hover: mouse.y === cy && mouse.x >= ex && mouse.x < ex + 20,
      fg: THEME.green,
      onClick: () => {
        copyToClipboard(pState.value, process.stdout);
        G.Notify('Copied!', 'Save string copied to clipboard.', [16, 5], 3);
      },
    });
    ex += 21;
    button(screen,state,ex, cy, 16, 'Save to File...', {
      id: 'exportSaveFile',
      z: 101,
      hover: mouse.y === cy && mouse.x >= ex && mouse.x < ex + 16,
      fg: THEME.cyan,
      onClick: () => {
        G.ClosePrompt();
        state.customModal = {
          type: 'saveFile',
          title: 'Save to File (.txt / .cki)',
          input: runtime.savePath,
          cursor: runtime.savePath.length,
        };
      },
    });
    cy += 2;
  } else if (prompt.id === 'ImportSave') {
    drawTextInputBox(screen, bx + 2, cy, innerW, pState.value, pState.cursor, 'Paste save code (Ctrl+V) or click buttons below...', true);
    cy += 1;
    if (pState.error) {
      screen.drawText(bx + 2, cy, pState.error, THEME.red, THEME.bgModal, ATTR_BOLD, innerW);
    }
    cy += 1;
    let ix = bx + 2;
    const pasteBtnW = 19;
    button(screen,state,ix, cy, pasteBtnW, 'Paste Clipboard', {
      id: 'importPasteClip',
      z: 101,
      hover: mouse.y === cy && mouse.x >= ix && mouse.x < ix + pasteBtnW,
      fg: THEME.cyan,
      onClick: () => {
        const clip = readFromClipboard();
        if (clip) {
          pState.value = clip;
          pState.cursor = clip.length;
          pState.error = '';
        } else {
          pState.error = 'Clipboard empty (try pasting directly into terminal).';
        }
      },
    });
    ix += pasteBtnW + 1;

    const fileBtnW = 15;
    if (ix + fileBtnW < bx + boxW - 2) {
      button(screen,state,ix, cy, fileBtnW, 'Load File...', {
        id: 'importLoadFile',
        z: 101,
        hover: mouse.y === cy && mouse.x >= ix && mouse.x < ix + fileBtnW,
        fg: THEME.gold,
        onClick: () => {
          G.ClosePrompt();
          const defPath = runtime.paths.steamSavePath || runtime.savePath;
          state.customModal = {
            type: 'loadFile',
            title: 'Load Real Cookie Clicker Save File (.txt / .cki)',
            input: defPath,
            cursor: defPath.length,
          };
        },
      });
      ix += fileBtnW + 1;
    }

    if (runtime.paths.steamSavePath && ix + 13 < bx + boxW - 2) {
      button(screen,state,ix, cy, 13, 'Steam Save', {
        id: 'importSteamBtn',
        z: 101,
        hover: mouse.y === cy && mouse.x >= ix && mouse.x < ix + 13,
        fg: THEME.amber,
        onClick: () => {
          const ok = runtime.importSteamSave();
          if (ok) {
            runtime.waitForMinigames(1000);
            G.Notify('Steam Save Loaded!', `${G.bakeryName}'s bakery imported.`, [16, 5], 4);
          }
        },
      });
    }
    cy += 2;
  } else if (geneExport) {
    screen.drawText(bx + 2, cy, pState.value, THEME.cyan, THEME.bgModal, 0, innerW);
    button(screen,state,bx + 2, cy + 1, 15, 'Copy genes', { id: 'copyGenes', z: 101,
      onClick: () => copyToClipboard(pState.value, process.stdout) });
  } else if (hasInput) {
    const error = runtime.getElement('importError')?.innerHTML;
    if (error) screen.drawText(bx + 2, cy + 1, stripHtml(error), THEME.red, THEME.bgModal, 0, innerW);
    drawTextInputBox(screen, bx + 2, cy, innerW, pState.value, pState.cursor, 'Type here...', true);
    cy += 2;
  }

  // Bottom Prompt Option Buttons (highlighting G.promptOptionFocus for Tab/Enter navigation!)
  const btnY = by + boxH - 2;
  const optButtons = prompt.id === 'TuiQuit' ? [
    {label:'Cancel', w:12, onClick:()=>G.ClosePrompt()},
    {label:'Save and quit', w:18, onClick:()=>{ G.ClosePrompt(); state.app.saveAndQuit(); }},
  ] : buildPromptButtons(runtime, prompt, pState);
  const focusIdx = Math.max(0, Math.min(optButtons.length - 1, G.promptOptionFocus || 0));
  const limit = Math.floor((boxW - 3) / optButtons.length) - 1;
  for (const option of optButtons) option.w = Math.min(limit, option.w);
  const totalW = optButtons.reduce((s, b) => s + b.w + 1, -1);
  let ox = bx + Math.max(2, Math.floor((boxW - totalW) / 2));

  for (let i = 0; i < optButtons.length; i++) {
    const b = optButtons[i];
    if (ox + b.w > bx + boxW - 1) break;
    const isFocused = !pState.editable && optButtons.length > 1 && i === focusIdx;
    button(screen,state,ox, btnY, b.w, isFocused ? `>${b.label}<` : b.label, {
      id: `promptBtn-${i}`,
      z: 101,
      active: isFocused,
      hover: mouse.y === btnY && mouse.x >= ox && mouse.x < ox + b.w,
      fg: isFocused ? THEME.gold : (b.fg || THEME.textBright),
      onClick: b.onClick,
    });
    ox += b.w + 1;
  }
}

function renderGiftSendPrompt(screen, state) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const designs = G.giftBoxDesigns || [[34, 6]];
  const curDesign = designs[pState.boxIdx % designs.length] || [34, 6];

  const boxW = Math.min(screen.width - 4, 60);
  const boxH = 15;
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Send a Gift (Wrapping Paper)');

  // Cookies amount input (1..1000)
  screen.drawText(bx + 2, by + 2, 'Cookies to wrap (1 - 1000): [Tab switches field]', THEME.textMuted, THEME.bgModal, 0, boxW - 4);
  drawTextInputBox(screen, bx + 2, by + 3, 18, pState.amount || '', pState.field === 0 ? pState.cursor : 0, '1..1000', pState.field === 0);
  screen.hits.add({
    x: bx + 2,
    y: by + 3,
    w: 18,
    h: 1,
    z: 101,
    id: 'giftAmountFocus',
    onClick: () => { pState.field = 0; pState.cursor = (pState.amount || '').length; },
  });

  // Box design picker with live icons.png preview
  const dX = bx + 23;
  screen.drawText(dX, by + 2, `Box design (${(pState.boxIdx % designs.length) + 1}/${designs.length}):`, THEME.textMuted, THEME.bgModal, 0, boxW - 25);
  const sp = sprites && sprites.getIcon(curDesign, 4, 2);
  if (sp) blitHalfBlock(screen, sp, dX, by + 3, { fallbackBg: THEME.bgModal });
  button(screen,state,dX + 5, by + 3, 5, ' < ', {
    id: 'giftBoxPrev',
    z: 101,
    hover: mouse.y === by + 3 && mouse.x >= dX + 5 && mouse.x < dX + 10,
    onClick: () => { pState.boxIdx = (pState.boxIdx - 1 + designs.length) % designs.length; },
  });
  button(screen,state,dX + 11, by + 3, 5, ' > ', {
    id: 'giftBoxNext',
    z: 101,
    hover: mouse.y === by + 3 && mouse.x >= dX + 11 && mouse.x < dX + 16,
    onClick: () => { pState.boxIdx = (pState.boxIdx + 1) % designs.length; },
  });

  // Message note input (max 100 chars)
  screen.drawText(bx + 2, by + 6, `Optional message (${(pState.message || '').length}/100 chars):`, THEME.textMuted, THEME.bgModal, 0, boxW - 4);
  drawTextInputBox(screen, bx + 2, by + 7, boxW - 4, pState.message || '', pState.field === 1 ? pState.cursor : 0, 'Write a nice note...', pState.field === 1);
  screen.hits.add({
    x: bx + 2,
    y: by + 7,
    w: boxW - 4,
    h: 1,
    z: 101,
    id: 'giftMsgFocus',
    onClick: () => { pState.field = 1; pState.cursor = (pState.message || '').length; },
  });

  if (pState.error) {
    screen.drawText(bx + 2, by + 9, pState.error, THEME.red, THEME.bgModal, ATTR_BOLD, boxW - 4);
  } else {
    screen.drawText(bx + 2, by + 9, 'Generates a shareable gift code (1 per hour; expires in 2 days).', THEME.textDim, THEME.bgModal, 0, boxW - 4);
  }

  const btnY = by + boxH - 2;
  button(screen,state,bx + 2, btnY, 14, '* Wrap Gift', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 16,
    fg: THEME.green,
    onClick: () => triggerGiftSendWrap(state),
  });
  button(screen,state,bx + boxW - 12, btnY, 10, 'Cancel', {
    id: 'promptBtn-1',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 12 && mouse.x < bx + boxW - 2,
    fg: THEME.textMuted,
    onClick: () => G.ClosePrompt(),
  });
}

function renderGiftSendReadyPrompt(screen, state) {
  const { runtime, mouse, sprites } = state;
  const G = runtime.Game;
  const gc = runtime.getElement('giftCode');
  const code = (gc && gc.value) || state.promptInput.value || '';

  const boxW = Math.min(screen.width - 4, 62);
  const boxH = 11;
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Gift Wrapped & Ready!');

  const sp = sprites && sprites.getIcon([34, 6], 4, 2);
  if (sp) blitHalfBlock(screen, sp, bx + 2, by + 2, { fallbackBg: THEME.bgModal });
  screen.drawText(bx + 7, by + 2, "Here's your gift code! Copy it to share:", THEME.textBright, THEME.bgModal, ATTR_BOLD, boxW - 9);
  screen.drawText(bx + 2, by + 5, truncateText(code, boxW - 4), THEME.cyan, hex('#081018'), 0, boxW - 4);

  const btnY = by + boxH - 2;
  button(screen,state,bx + 2, btnY, 18, 'Copy Gift Code', {
    id: 'giftCopyCode',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 20,
    fg: THEME.green,
    onClick: () => {
      copyToClipboard(code, process.stdout);
      G.Notify('Gift Code Copied!', 'Share it with any Cookie Clicker player.', [34, 6], 4);
    },
  });
  button(screen,state,bx + boxW - 10, btnY, 8, 'Done', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 10 && mouse.x < bx + boxW - 2,
    fg: THEME.gold,
    onClick: () => G.ClosePrompt(),
  });
}

function renderGiftRedeemPrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const opt0 = runtime.getElement('promptOption0');
  const isDisabled = opt0 ? opt0.classList.contains('disabled') : !pState.value;

  const boxW = Math.min(screen.width - 4, 60);
  const boxH = 12;
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Redeem a Gift');

  screen.drawText(bx + 2, by + 2, 'Paste a Cookie Clicker gift code (Ctrl+V or Paste button):', THEME.textMuted, THEME.bgModal, 0, boxW - 4);
  drawTextInputBox(screen, bx + 2, by + 3, boxW - 4, pState.value, pState.cursor, 'Paste gift code...', true);

  if (pState.error) {
    screen.drawText(bx + 2, by + 5, pState.error, THEME.red, THEME.bgModal, ATTR_BOLD, boxW - 4);
  } else if (!isDisabled && pState.value) {
    screen.drawText(bx + 2, by + 5, 'Valid gift code! Click Redeem or press Enter.', THEME.green, THEME.bgModal, ATTR_BOLD, boxW - 4);
  } else {
    screen.drawText(bx + 2, by + 5, 'You can redeem one gift per hour.', THEME.textDim, THEME.bgModal, 0, boxW - 4);
  }

  button(screen,state,bx + 2, by + 7, 19, 'Paste Clipboard', {
    id: 'giftPasteClip',
    z: 101,
    hover: mouse.y === by + 7 && mouse.x >= bx + 2 && mouse.x < bx + 21,
    fg: THEME.cyan,
    onClick: () => {
      const clip = readFromClipboard();
      if (clip) {
        pState.value = clip.trim();
        pState.cursor = pState.value.length;
        syncGiftRedeemValidation(runtime, pState);
      }
    },
  });

  const btnY = by + boxH - 2;
  button(screen,state,bx + 2, btnY, 12, 'Redeem', {
    id: 'promptBtn-0',
    z: 101,
    disabled: isDisabled,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 14,
    fg: isDisabled ? THEME.textDim : THEME.green,
    onClick: () => {
      syncGiftRedeemValidation(runtime, pState);
      runtime.fireElementClick('promptOption0');
    },
  });
  button(screen,state,bx + boxW - 12, btnY, 10, 'Cancel', {
    id: 'promptBtn-1',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 12 && mouse.x < bx + boxW - 2,
    fg: THEME.textMuted,
    onClick: () => G.ClosePrompt(),
  });
}

function renderModDataPrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const keys = Object.keys(G.modSaveData || {});

  const boxW = Math.min(screen.width - 4, 58);
  const boxH = Math.min(screen.height - 4, Math.max(9, Math.min(18, keys.length + 7)));
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,`Mod Save Data (${keys.length})`);

  if (keys.length === 0) {
    screen.drawCentered(bx + 2, by + 3, boxW - 4, 'No mod data present in your save.', THEME.textMuted, THEME.bgModal);
  } else {
    const listY = by + 2;
    const listH = Math.max(1, boxH - 5);
    const maxScroll = Math.max(0, keys.length - listH);
    pState.scroll = Math.max(0, Math.min(pState.scroll, maxScroll));
    screen.hits.add({ x: bx, y: listY, w: boxW, h: listH, id: 'modScroll', z: 100,
      onWheel: dir => { pState.scroll = Math.max(0, Math.min(maxScroll, pState.scroll + dir)); } });
    for (let i = 0; i < listH; i++) {
      const idx = pState.scroll + i;
      if (idx >= keys.length) break;
      const mk = keys[idx];
      const ry = listY + i;
      const len = String(G.modSaveData[mk] || '').length;
      const loaded = G.mods && G.mods[mk] ? ' (loaded)' : '';
      screen.drawText(bx + 2, ry, `${mk}${loaded} (${len} chars)`, THEME.textBright, THEME.bgModal, 0, boxW - 12);
      button(screen,state,bx + boxW - 8, ry, 6, 'Del', {
        id: `modDel-${idx}`,
        z: 101,
        hover: mouse.y === ry && mouse.x >= bx + boxW - 8 && mouse.x < bx + boxW - 2,
        fg: THEME.red,
        onClick: () => G.deleteModData(mk),
      });
    }
  }

  const btnY = by + boxH - 2;
  if (keys.length > 0) {
    button(screen,state,bx + 2, btnY, 14, 'Delete All', {
      id: 'modDelAll',
      z: 101,
      hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 16,
      fg: THEME.red,
      onClick: () => G.deleteAllModData(),
    });
  }
  button(screen,state,bx + boxW - 10, btnY, 8, 'Back', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 10 && mouse.x < bx + boxW - 2,
    fg: THEME.green,
    onClick: () => G.ClosePrompt(),
  });
}

function buildPromptButtons(runtime, prompt, pState) {
  const G = runtime.Game;
  if (prompt.id === 'NameBakery') {
    return [
      {
        label: 'Confirm',
        w: 11,
        fg: THEME.green,
        onClick: () => {
          const el = runtime.getElement('bakeryNameInput');
          if (el) el.value = pState.value;
          if (pState.value && pState.value.length > 0) {
            G.bakeryNameSet(pState.value);
            G.Win("What's in a name");
          }
          G.ClosePrompt();
        },
      },
      {
        label: 'Random',
        w: 10,
        fg: THEME.cyan,
        onClick: () => {
          G.bakeryNamePromptRandom();
          const r = runtime.getElement('bakeryNameInput').value;
          pState.value = r;
          pState.cursor = r.length;
        },
      },
      { label: 'Cancel', w: 10, fg: THEME.textMuted, onClick: () => G.ClosePrompt() },
    ];
  }
  if (prompt.id === 'ImportSave') {
    return [
      {
        label: 'Load Save',
        w: 13,
        fg: THEME.green,
        onClick: () => {
          const ok = runtime.importSave(pState.value);
          if (ok) {
            runtime.waitForMinigames(1000);
            G.Notify('Save Loaded!', `Welcome back, ${G.bakeryName}!`, [16, 5], 4);
          } else {
            pState.error = 'Invalid Cookie Clicker save code!';
          }
        },
      },
      { label: 'Cancel', w: 10, fg: THEME.textMuted, onClick: () => G.ClosePrompt() },
    ];
  }
  if (prompt.id === 'Ascend') {
    return [
      { label: '* Ascend!', w: 13, fg: THEME.heavenly, onClick: () => { G.ClosePrompt(); G.Ascend(1); } },
      { label: 'Cancel', w: 10, fg: THEME.textMuted, onClick: () => G.ClosePrompt() },
    ];
  }

  const out = [];
  for (let i = 0; i < prompt.options.length; i++) {
    const opt = prompt.options[i];
    if (opt === 'br') continue;
    const rawLabel = Array.isArray(opt) ? opt[0] : String(opt);
    const label = stripHtml(rawLabel) || 'OK';
    out.push({
      label,
      w: Math.max(8, label.length + 4),
      fg: i === 0 ? THEME.green : THEME.text,
      onClick: () => {
        const ta = runtime.getElement('textareaPrompt');
        if (ta && pState.editable) ta.value = pState.value;
        const gc = runtime.getElement('giftCode');
        if (gc && pState.editable) gc.value = pState.value;
        if (!runtime.fireElementClick(`promptOption${i}`)) {
          G.ClosePrompt();
        }
      },
    });
  }
  if (out.length === 0) {
    out.push({ label: 'OK', w: 8, fg: THEME.green, onClick: () => G.ClosePrompt() });
  }
  return out;
}

function renderPickPermaUpgradePrompt(screen, state, prompt) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const sw = screen.width;
  const sh = screen.height;

  const slotMatch = JSON.stringify(prompt.options).match(/permanentUpgrades\[(\d+)\]/);
  const slot = slotMatch ? parseInt(slotMatch[1], 10) : 0;

  const list = [];
  for (const k in G.Upgrades) {
    const me = G.Upgrades[k];
    if (me.bought && me.unlocked && !me.noPerm && (me.pool === '' || me.pool === 'cookie')) {
      let taken = false;
      for (let s = 0; s < G.permanentUpgrades.length; s++) {
        if (s !== slot && G.permanentUpgrades[s] === me.id) taken = true;
      }
      if (!taken) list.push(me);
    }
  }
  list.sort((a, b) => (a.order || 0) - (b.order || 0));

  const boxW = Math.min(sw - 4, 62);
  const boxH = Math.min(sh - 4, 22);
  const bx = Math.floor((sw - boxW) / 2);
  const by = Math.floor((sh - boxH) / 2);

  screen.drawBox(bx, by, boxW, boxH, {
    fg: MENU.rule,
    bg: THEME.bgModal,
    title: `Permanent Upgrade Slot ${['I', 'II', 'III', 'IV', 'V'][slot] || slot + 1}`,
    titleFg: THEME.heavenly,
    double: true,
  });

  const curSelId = G.SelectingPermanentUpgrade;
  const curSel = curSelId >= 0 ? G.UpgradesById[curSelId] : null;
  screen.drawText(bx + 2, by + 1, `Selected: ${curSel ? (curSel.dname || curSel.name) : '(None)'}`, THEME.gold, THEME.bgModal, ATTR_BOLD, boxW - 4);

  const listY = by + 3;
  const listH = Math.max(3, boxH - 6);
  const maxScroll = Math.max(0, list.length - listH);
  pState.scroll = Math.max(0, Math.min(pState.scroll, maxScroll));

  screen.hits.add({
    x: bx + 1,
    y: listY,
    w: boxW - 2,
    h: listH,
    z: 100,
    id: 'permaScroll',
    onWheel: (dir) => { pState.scroll = Math.max(0, Math.min(maxScroll, pState.scroll + dir * 2)); },
  });

  for (let i = 0; i < listH; i++) {
    const idx = pState.scroll + i;
    if (idx >= list.length) break;
    const u = list[idx];
    const ry = listY + i;
    const isSel = u.id === curSelId;
    const hover = mouse.y === ry && mouse.x >= bx + 2 && mouse.x < bx + boxW - 3;
    const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : THEME.bgPanel;
    screen.fillRect(bx + 2, ry, boxW - 5, 1, ' ', THEME.text, bg);
    screen.drawText(bx + 3, ry, `${isSel ? '* ' : '  '}${u.dname || u.name}`, isSel ? THEME.gold : THEME.textBright, bg, isSel ? ATTR_BOLD : 0, boxW - 7);
    screen.hits.add({
      x: bx + 2,
      y: ry,
      w: boxW - 5,
      h: 1,
      z: 101,
      id: `permaPick-${u.id}`,
      onClick: () => G.PutUpgradeInPermanentSlot(u.id, slot),
      tooltip: () => safeTooltip(() => G.crateTooltip(u, 'stats')),
    });
  }
  if (list.length > listH) {
    screen.drawScrollbar(bx + boxW - 2, listY, listH, pState.scroll, list.length, listH);
  }

  const btnY = by + boxH - 2;
  button(screen,state,bx + 2, btnY, 12, 'Confirm', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 14,
    fg: THEME.green,
    onClick: () => {
      G.permanentUpgrades[slot] = G.SelectingPermanentUpgrade;
      G.BuildAscendTree();
      G.ClosePrompt();
    },
  });
  button(screen,state,bx + 15, btnY, 10, 'Clear', {
    id: 'promptBtn-1',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 15 && mouse.x < bx + 25,
    fg: THEME.amber,
    onClick: () => G.PutUpgradeInPermanentSlot(-1, slot),
  });
  button(screen,state,bx + 26, btnY, 10, 'Cancel', {
    id: 'promptBtn-2',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 26 && mouse.x < bx + 36,
    fg: THEME.textMuted,
    onClick: () => G.ClosePrompt(),
  });
}

function renderPickDragonAuraPrompt(screen, state, prompt) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const pState = state.promptInput;
  const sw = screen.width;
  const sh = screen.height;

  const isSecondary = String(prompt.options[0]?.[1]).includes('Game.dragonAura2=');
  const slot = isSecondary ? 1 : 0;
  const otherAura = slot === 0 ? G.dragonAura2 : G.dragonAura;

  const auras = [];
  for (const k in G.dragonAuras) {
    const id = parseInt(k, 10);
    if (G.dragonLevel >= id + 4 && (id === 0 || id !== otherAura)) {
      auras.push({ id, aura: G.dragonAuras[id] });
    }
  }

  const boxW = Math.min(sw - 4, 62);
  const boxH = Math.min(sh - 4, 22);
  const bx = Math.floor((sw - boxW) / 2);
  const by = Math.floor((sh - boxH) / 2);

  screen.drawBox(bx, by, boxW, boxH, {
    fg: MENU.rule,
    bg: THEME.bgModal,
    title: isSecondary ? "Set Dragon's Secondary Aura" : "Set Dragon's Aura",
    titleFg: THEME.gold,
    double: true,
  });

  const curAuraObj = G.dragonAuras[G.SelectingDragonAura] || G.dragonAuras[0];
  screen.drawText(bx + 2, by + 1, `Selected: ${curAuraObj.dname || curAuraObj.name}`, THEME.gold, THEME.bgModal, ATTR_BOLD, boxW - 4);
  screen.drawText(bx + 2, by + 2, stripHtml(curAuraObj.desc || ''), THEME.cyan, THEME.bgModal, 0, boxW - 4);

  const listY = by + 4;
  const listH = Math.max(3, boxH - 7);
  const maxScroll = Math.max(0, auras.length - listH);
  pState.scroll = Math.max(0, Math.min(pState.scroll, maxScroll));

  screen.hits.add({
    x: bx + 1,
    y: listY,
    w: boxW - 2,
    h: listH,
    z: 100,
    id: 'auraScroll',
    onWheel: (dir) => { pState.scroll = Math.max(0, Math.min(maxScroll, pState.scroll + dir * 2)); },
  });

  for (let i = 0; i < listH; i++) {
    const idx = pState.scroll + i;
    if (idx >= auras.length) break;
    const { id, aura } = auras[idx];
    const ry = listY + i;
    const isSel = id === G.SelectingDragonAura;
    const hover = mouse.y === ry && mouse.x >= bx + 2 && mouse.x < bx + boxW - 3;
    const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : THEME.bgPanel;
    screen.fillRect(bx + 2, ry, boxW - 5, 1, ' ', THEME.text, bg);
    screen.drawText(bx + 3, ry, `${isSel ? '* ' : '  '}${aura.dname || aura.name}`, isSel ? THEME.gold : THEME.textBright, bg, isSel ? ATTR_BOLD : 0, boxW - 7);
    screen.hits.add({
      x: bx + 2,
      y: ry,
      w: boxW - 5,
      h: 1,
      z: 101,
      id: `auraPick-${id}`,
      onClick: () => G.SetDragonAura(id, slot),
      tooltip: () => `<div class="name">${aura.dname || aura.name}</div><div class="line"></div>${aura.desc || ''}`,
    });
  }

  const btnY = by + boxH - 2;
  const costsBuilding = String(prompt.options[0]?.[1]).includes('.sacrifice(');
  button(screen,state,bx + 2, btnY, 26, costsBuilding ? 'Confirm (-1 top building)' : 'Confirm (free)', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 28,
    fg: THEME.green,
    onClick: () => {
      if (!runtime.fireElementClick('promptOption0')) G.ClosePrompt();
    },
  });
  button(screen,state,bx + 30, btnY, 10, 'Cancel', {
    id: 'promptBtn-1',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 30 && mouse.x < bx + 40,
    fg: THEME.textMuted,
    onClick: () => G.ClosePrompt(),
  });
}

function renderPickChallengeModePrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const rawModes = G.ascensionModes || {};
  const modeEntries = Object.keys(rawModes)
    .map((k) => [parseInt(k, 10), rawModes[k]])
    .filter(([k, v]) => !isNaN(k) && v)
    .sort((a, b) => a[0] - b[0]);
  const boxW = Math.min(screen.width - 4, 56);
  const boxH = Math.min(screen.height - 4, Math.max(10, modeEntries.length * 3 + 5));
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Select Challenge Mode');

  let cy = by + 2;
  for (const [modeId, m] of modeEntries) {
    if (cy + 2 > by + boxH - 2) break;
    const isSel = G.nextAscensionMode === modeId;
    const hover = mouse.y >= cy && mouse.y < cy + 2 && mouse.x >= bx + 2 && mouse.x < bx + boxW - 2;
    const bg = isSel ? THEME.bgActive : hover ? THEME.bgHover : THEME.bgPanel;
    screen.fillRect(bx + 2, cy, boxW - 4, 2, ' ', THEME.text, bg);
    screen.drawText(bx + 3, cy, `${isSel ? '* ' : '  '}${m.name}`, isSel ? THEME.gold : THEME.textBright, bg, ATTR_BOLD, boxW - 6);
    screen.drawText(bx + 5, cy + 1, stripHtml(m.desc || ''), THEME.textMuted, bg, 0, boxW - 8);
    screen.hits.add({
      x: bx + 2,
      y: cy,
      w: boxW - 4,
      h: 2,
      z: 101,
      id: `challengePick-${modeId}`,
      onClick: () => { G.nextAscensionMode = modeId; },
    });
    cy += 3;
  }

  button(screen,state,bx + Math.floor(boxW / 2) - 5, by + boxH - 2, 10, 'Confirm', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === by + boxH - 2 && mouse.x >= bx + Math.floor(boxW / 2) - 5 && mouse.x < bx + Math.floor(boxW / 2) + 5,
    fg: THEME.green,
    onClick: () => G.ClosePrompt(),
  });
}

function renderChangeLanguagePrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const Langs = runtime.browser.context.Langs || {};
  const keys = Object.keys(Langs);
  const curLang = runtime.browser.localStorage.getItem('CookieClickerLang') || 'EN';

  const boxW = Math.min(screen.width - 4, 54);
  const boxH = Math.min(screen.height - 4, Math.ceil(keys.length / 2) + 5);
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Change Language (15 Languages)');

  const colW = Math.floor((boxW - 4) / 2);
  for (let i = 0; i < keys.length; i++) {
    const code = keys[i];
    const info = Langs[code];
    const r = Math.floor(i / 2);
    const c = i % 2;
    const lx = bx + 2 + c * colW;
    const ly = by + 2 + r;
    if (ly >= by + boxH - 2) break;
    const isCur = code === curLang;
    const hover = mouse.y === ly && mouse.x >= lx && mouse.x < lx + colW - 1;
    button(screen,state,lx, ly, colW - 1, `${isCur ? '* ' : ''}${info.name} (${code})`, {
      id: `langPick-${code}`,
      z: 101,
      align: 'left',
      active: isCur,
      hover,
      fg: isCur ? THEME.gold : THEME.textBright,
      onClick: () => runtime.switchLanguage(code),
    });
  }

  if (runtime.activePrompt.noClose) return;
  button(screen,state,bx + Math.floor(boxW / 2) - 5, by + boxH - 2, 10, 'Cancel', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === by + boxH - 2 && mouse.x >= bx + Math.floor(boxW / 2) - 5 && mouse.x < bx + Math.floor(boxW / 2) + 5,
    fg: THEME.textMuted,
    onClick: () => G.ClosePrompt(),
  });
}

function renderCustomizeYouPrompt(screen, state) {
  const { runtime, mouse } = state;
  const G = runtime.Game;
  const YC = G.YouCustomizer;
  const boxW = Math.min(screen.width - 4, 48);
  const boxH = 14;
  const bx = Math.floor((screen.width - boxW) / 2);
  const by = Math.floor((screen.height - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,'Customize Your Clones');

  blitHalfBlock(screen, state.sprites.getClone(G, 12, 6), bx + boxW - 20, by + 2);
  const rows = [
    ['hair', 'Hair'],
    ['hairCol', 'Hair color'],
    ['skinCol', 'Skin color'],
    ['head', 'Head shape'],
    ['face', 'Face'],
    ['acc1', 'Extra-A'],
    ['acc2', 'Extra-B'],
  ];

  let ry = by + 2;
  for (const [geneId, label] of rows) {
    const g = YC.genesById[geneId];
    const val = g ? (g.isList ? YC.currentGenes[g.n] + 1 : YC.currentGenes[g.n] + 1 - g.choices[0]) : 1;
    button(screen,state,bx + 2, ry, 5, ' < ', {
      id: `youGeneL-${geneId}`,
      z: 101,
      hover: mouse.y === ry && mouse.x >= bx + 2 && mouse.x < bx + 7,
      onClick: () => YC.offsetGene(geneId, -1),
    });
    screen.drawCentered(bx + 8, ry, boxW - 28, `${label}: #${val}`, THEME.textBright, THEME.bgModal, ATTR_BOLD);
    button(screen,state,bx + boxW - 7, ry, 5, ' > ', {
      id: `youGeneR-${geneId}`,
      z: 101,
      hover: mouse.y === ry && mouse.x >= bx + boxW - 7 && mouse.x < bx + boxW - 2,
      onClick: () => YC.offsetGene(geneId, 1),
    });
    ry++;
  }

  const btnY = by + boxH - 2;
  button(screen,state,bx + 2, btnY, 10, 'Random', {
    id: 'youRand',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 12,
    fg: THEME.cyan,
    onClick: () => YC.randomize(),
  });
  button(screen,state,bx + 13, btnY, 10, 'Export', {
    id: 'youExp',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 13 && mouse.x < bx + 23,
    fg: THEME.amber,
    onClick: () => YC.export(),
  });
  button(screen,state,bx + 24, btnY, 10, 'Import', {
    id: 'youImp',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + 24 && mouse.x < bx + 34,
    fg: THEME.amber,
    onClick: () => YC.import(),
  });
  button(screen,state,bx + boxW - 10, btnY, 8, 'Done', {
    id: 'promptBtn-0',
    z: 101,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 10 && mouse.x < bx + boxW - 2,
    fg: THEME.green,
    onClick: () => G.ClosePrompt(),
  });
}

/* ============================================================================
   6. CUSTOM SAVE/LOAD FILE MODAL (for .txt / .cki files)
   ============================================================================ */
function renderCustomModal(screen, state) {
  const { runtime, mouse } = state;
  const m = state.customModal;
  if (!m) return;

  const sw = screen.width;
  const sh = screen.height;
  screen.hits.add({ x: 0, y: 0, w: sw, h: sh, z: 101, id: 'customModalBg', onClick: () => {} });

  const boxW = Math.min(sw - 4, 68);
  const boxH = 9;
  const bx = Math.floor((sw - boxW) / 2);
  const by = Math.floor((sh - boxH) / 2);

  dialog(screen,state,bx,by,boxW,boxH,m.title);

  screen.drawText(bx + 2, by + 2, m.type === 'loadFile' ? 'Load a .txt or .cki save' : 'Save a copy to a .txt or .cki file', THEME.textMuted, THEME.bgModal, 0, boxW - 4);
  drawTextInputBox(screen, bx + 2, by + 3, boxW - 4, m.input || '', m.cursor || 0, 'C:\\path\\to\\save.txt', true);
  if (m.error) {
    screen.drawText(bx + 2, by + 5, m.error, THEME.red, THEME.bgModal, ATTR_BOLD, boxW - 4);
  }

  const btnY = by + boxH - 2;
  const actLabel = m.type === 'saveFile' ? 'Save File' : 'Load File';
  button(screen,state,bx + 2, btnY, 13, actLabel, {
    id: 'customModalConfirm',
    z: 103,
    hover: mouse.y === btnY && mouse.x >= bx + 2 && mouse.x < bx + 15,
    fg: THEME.green,
    onClick: () => executeCustomModal(state),
  });
  if (m.type === 'loadFile' && runtime.paths.steamSavePath) {
    const steamY = boxW < 49 ? btnY-1 : btnY;
    button(screen,state,bx + 2 + (steamY===btnY ? 14 : 0), steamY, 20, 'Use Steam save.cki', {
      id: 'customModalSteam',
      z: 103,
      hover: mouse.y === btnY && mouse.x >= bx + 16 && mouse.x < bx + 36,
      fg: THEME.amber,
      onClick: () => {
        m.input = runtime.paths.steamSavePath;
        m.cursor = m.input.length;
        m.error = '';
      },
    });
  }
  button(screen,state,bx + boxW - 12, btnY, 10, 'Cancel', {
    id: 'customModalCancel',
    z: 103,
    hover: mouse.y === btnY && mouse.x >= bx + boxW - 12 && mouse.x < bx + boxW - 2,
    fg: THEME.textMuted,
    onClick: () => { state.customModal = null; },
  });
}

function executeCustomModal(state) {
  const { runtime } = state;
  const G = runtime.Game;
  const m = state.customModal;
  if (!m) return;
  try {
    if (m.type === 'saveFile') {
      const saved = runtime.saveToFile(m.input.trim());
      if (saved) {
        G.Notify('Saved to File!', saved, [16, 5], 5);
        state.customModal = null;
      } else {
        m.error = 'Could not write save file.';
      }
    } else if (m.type === 'loadFile') {
      const ok = runtime.importSaveFromFile(m.input.trim());
      if (ok) {
        runtime.waitForMinigames(1000);
        G.Notify('Loaded from File!', `Loaded ${G.bakeryName}'s bakery.`, [16, 5], 5);
        state.customModal = null;
      } else {
        m.error = 'File is not a valid Cookie Clicker save!';
      }
    }
  } catch (err) {
    m.error = String(err.message || err);
  }
}

/* ============================================================================
   7. HELP OVERLAY (Full Accurate Hotkey & Mouse Controls Guide)
   ============================================================================ */
function renderHelpOverlay(screen, state) {
  if (!state.showHelp) return;
  const sw = screen.width;
  const sh = screen.height;
  screen.hits.add({ x: 0, y: 0, w: sw, h: sh, z: 104, id: 'helpBg', onClick: () => { state.showHelp = false; } });

  const tips = [
    ['Left Click', 'Click Cookie, Golden/Wrath Cookies, Wrinklers, Store, Menus, Minigames'],
    ['Right Click', 'Quick-sell 1 building in Store · Unslot spirit in Pantheon'],
    ['Shift + Click', 'Buy or sell 100 · Vault an upgrade · Plant multiple seeds'],
    ['Ctrl + Click', 'Buy or sell 10 · Harvest one species in the Garden'],
    ['Drag & Drop', 'Drag spirits to sockets in Pantheon · Pan Ascension constellation'],
    ['Mouse Wheel', 'Scroll panels/lists · Zoom Ascension · Click cookie (Trigger finger)'],
    ['Space / Enter', 'Click the Big Cookie (or confirm focused Prompt button)'],
    ['Ctrl+S / S', 'Save game immediately (autosaves every 60s)'],
    ['Ctrl+O / E', 'Import Save (Ctrl+O) · Export Save (E / Ctrl+E)'],
    ['O / T / I / A', 'Options · Stats (Tab cycles tabs) · Info · Legacy / Ascend'],
    ['N / G / U', 'Rename Bakery · Pop active Golden Cookie/Reindeer · Harvest Lump'],
    ['B / C / M', 'Toggle Buy/Sell · Toggle Store Cards/List · Mute/Unmute SFX'],
    ['1 / 2 / 3 / 4', 'Toggle Garden / Stock Market / Pantheon / Grimoire (when Lv.1+)'],
    ['Up/Dn/PgUp/Dn', 'Scroll active panel/menu/store (or pan Ascension map)'],
    ['Tab / Esc', 'Cycle menu sections or prompt buttons · Close a menu'],
    ['F6 / Ctrl+L', 'Resolution / redraw screen. [ and ] scroll tooltips'],
    ['Hover X/V/Z', 'Shift / Ctrl / both + click without holding keys'],
    ['? / F1 / Q', 'Show help · Q saves and quits during play'],
  ];

  const boxW = Math.min(sw-4,78);
  const rows = [];
  const groups = new Map([[0,'Mouse'],[6,'Bakery'],[13,'Navigation']]);
  for (const [index,[key,desc]] of tips.entries()) {
    if (groups.has(index)) rows.push({title:groups.get(index)});
    const lines = parseRichHtml(desc,boxW-21);
    for (let i=0;i<lines.length;i++) rows.push({key:i?'':key,line:lines[i]});
  }
  const boxH = Math.min(sh-2,rows.length+5);
  const bx = Math.floor((sw-boxW)/2), by = Math.floor((sh-boxH)/2);
  const height = boxH-5, limit = Math.max(0,rows.length-height);
  const scroll = pos=>{state.scroll.help=Math.max(0,Math.min(limit,pos));};
  scroll(state.scroll.help || 0);
  const hide = ()=>{state.showHelp=false;state.scroll.help=0;};
  dialog(screen,state,bx,by,boxW,boxH,'Controls & hotkeys','helpX',hide,106);
  screen.hits.add({x:bx,y:by,w:boxW,h:boxH,id:'helpScroll',z:105,barrier:true,
    onWheel:dir=>scroll(state.scroll.help+dir*3)});
  for (let i=0;i<height;i++) {
    const item = rows[state.scroll.help+i];
    const y = by+2+i;
    if (item.title) section(screen,bx+1,y,boxW-2,item.title);
    else {
      screen.drawText(bx+2,y,item.key,MENU.gold,THEME.bgModal,ATTR_BOLD,14);
      drawRichLines(screen,[item.line],bx+18,y,boxW-21,1,THEME.bgModal);
    }
  }
  screen.drawScrollbar(bx+boxW-2,by+2,height,state.scroll.help,rows.length,height);
  const y = by+boxH-2;
  if (limit) {
    button(screen,state,bx+2,y,5,'Up',{id:'helpUp',z:106,onClick:()=>scroll(state.scroll.help-height)});
    button(screen,state,bx+8,y,6,'Down',{id:'helpDown',z:106,onClick:()=>scroll(state.scroll.help+height)});
  }
  button(screen,state,bx+boxW-12,y,10,'Close',{id:'helpClose',z:106,primary:true,onClick:hide});
}

/* ============================================================================
   8. FLOATING HOVER TOOLTIP (with real decoded Cookie Clicker sprite icon!)
   ============================================================================ */
function extractTooltipSprite(html, sprites) {
  if (!sprites || typeof html !== 'string') return null;
  const iconTag = html.match(/<div[^>]*class="[^"]*\b(?:icon|gardenSeedIcon|gardenTileIcon)\b[^"]*"[^>]*style="([^"]+)"/i);
  if (!iconTag) return null;
  const style = iconTag[1];
  const pos = style.match(/background-position\s*:\s*(-?\d+)px\s+(-?\d+)px/i);
  if (!pos) return null;
  const sx = Math.abs(parseInt(pos[1], 10));
  const sy = Math.abs(parseInt(pos[2], 10));
  let sheet = 'icons.png';
  const imgM = style.match(/url\([^)]*\/([A-Za-z0-9_.-]+\.png)/i);
  if (imgM) sheet = imgM[1];
  else if (/garden(?:Seed|Tile)Icon/i.test(iconTag[0])) sheet = 'gardenPlants.png';
  return sprites.getSprite(sheet, sx, sy, 48, 48, 4, 2);
}

function tooltipArea(hit, screen) {
  const { width, height } = screen;
  const spaces = [
    { x: 0, y: 0, w: hit.x, h: height, left: true },
    { x: hit.x + hit.w, y: 0, w: width - hit.x - hit.w, h: height },
    { x: 0, y: 0, w: width, h: hit.y, above: true },
    { x: 0, y: hit.y + hit.h, w: width, h: height - hit.y - hit.h },
  ];
  const score = a => Math.min(54, a.w) * Math.min(20, a.h);
  return spaces.filter(a => a.w >= 19 && a.h >= 4).sort((a,b) => score(b) - score(a))[0];
}

function renderTooltip(screen, state) {
  state.tooltipRect = null;
  const { mouse, sprites } = state;
  if (mouse.x < 0 || mouse.y < 0) return;

  const hit = screen.hits.hitTest(mouse.x, mouse.y, (r) => !!r.tooltip);
  if (!hit || !hit.tooltip) return;

  const html = typeof hit.tooltip === 'function' ? hit.tooltip() : hit.tooltip;
  if (!html) return;

  const area = tooltipArea(hit,screen);
  if (!area) return;
  const icon = extractTooltipSprite(html,sprites);
  const maxW = Math.min(54,area.w);
  const indent = icon ? 5 : 0;
  // Level-up costs are part of an instruction, not a store price.
  const price = html.includes('id="tooltipLevel"') ? null :
    html.match(/<span\s+class="([^"]*\bprice\b[^"]*)"[^>]*>(.*?)<\/span>/i);
  const cost = price && stripHtml(price[2]);
  const priceColor = !price ? 0 : price[1].includes('disabled') ? THEME.red :
    price[1].includes('heavenly') ? THEME.heavenly : price[1].includes('lump') ? THEME.lump : THEME.green;
  const cookiePrice = price && !/heavenly|lump/.test(price[1]);
  const priceW = cost ? stringDisplayWidth(cost)+(cookiePrice ? 2 : 0) : 0;
  const source = cost ? html.replace(price[0],'') : html;
  const textOf = line => line.map(span=>span.text).join('').trimEnd();
  const length = line => line.divider ? 0 : stringDisplayWidth(textOf(line));

  // The icon occupies the heading only. Reflow the rest of the card at
  // full width so long production and synergy lists use the space below it.
  const headW = maxW-4-indent;
  const lines = parseRichHtml(source,headW);
  if (!lines.length) return;
  const split = lines.findIndex(line=>line.divider);
  if (split > 0 && indent) {
    const wide = parseRichHtml(source,maxW-4);
    lines.splice(split,lines.length,...wide.slice(wide.findIndex(line=>line.divider)));
  }
  if (cost) {
    if (length(lines[0])+priceW+2 <= headW) lines[0].price = true;
    else {
      const line = [];
      line.price = true;
      lines.splice(1,0,line);
    }
  }
  const contentW = Math.max(icon?32:15,...lines.map((line,i)=>
    length(line)+(i<2?indent:0)+(line.price?priceW+2:0)));
  const boxW = Math.min(maxW,contentW+4);
  const visible = Math.min(Math.max(lines.length,icon ? 2 : 1),area.h-2);
  const boxH = visible+2;
  const tx = area.left ? area.w-boxW : Math.max(area.x, Math.min(area.x+area.w-boxW,mouse.x-Math.floor(boxW/2)));
  const ty = area.above ? area.h-boxH : Math.max(area.y, Math.min(area.y+area.h-boxH,mouse.y-1));
  state.tooltipRect = { x:tx, y:ty, w:boxW, h:boxH };
  if (state.tipId !== hit.id) { state.tipId = hit.id; state.tipScroll = 0; }
  state.tipScroll = Math.min(state.tipScroll || 0,Math.max(0,lines.length-visible));
  const start = state.tipScroll;
  const bg = 0x130f0b;
  const pixels = screen.pixels;
  screen.drawBox(tx,ty,boxW,boxH,{ fg:0xc49952, bg, double:true });
  panel(screen,tx,ty,boxW,boxH,0x241d18,0xc49550);
  if (icon && !start) {
    blitHalfBlock(screen,icon,tx+2,ty+1);
  }
  for (let row = 0; row<visible && row+start<lines.length; row++) {
    const index = row+start, line = lines[index];
    const x = tx+2+(!start && index<2 ? indent : 0);
    const w = tx+boxW-2-x, y = ty+1+row;
    if (line.divider) {
      if (pixels) pixels.line(screen,x,y,x+w-1,y,0x886540,false);
      else screen.drawHLine(x,y,w,0x886540,bg);
      continue;
    }
    const text = textOf(line);
    if (line.price) {
      const room = Math.min(priceW,w);
      if (cookiePrice) drawPrice(screen,x+w-room,y,cost,priceColor,room);
      else screen.drawOverlayText(x+w-room,y,cost,priceColor,room);
    }
    if (pixels && /^\[[^\]]+\](?: \[[^\]]+\])*$/.test(text)) {
      let col = x;
      for (const tag of text.matchAll(/\[([^\]]+)\]/g)) {
        const n = stringDisplayWidth(tag[1])+2;
        const green = /owned|unlocked|purchased/i.test(tag[1]);
        screen.drawPlate(col,y,n,green ? 0x355539 : 0x544029,0.92);
        caption(screen,col,y,n,tag[1],green ? MENU.green : MENU.gold,0.87);
        col += n+1;
      }
    } else if (!index && /class="name"/.test(source)) {
      screen.drawOverlayText(x,y,text,MENU.ink,w);
    } else {
      const spans = line.map(span=>({...span, fg: span.attr & ATTR_ITALIC ? MENU.muted :
        span.fg === THEME.text ? MENU.ink : span.fg}));
      drawRichLines(screen,[spans],x,y,w,1,pixels ? null : bg);
    }
  }
  if (lines.length > visible) {
    const hint = '[ / ] scroll';
    screen.drawOverlayText(tx+boxW-2-hint.length,ty+boxH-1,hint,THEME.gold);
  }
}

module.exports = {
  renderShimmers,
  renderPopups,
  renderChoiceSelector,
  renderNotifications,
  renderSesamePanel,
  renderSleepOverlay,
  renderGamePrompt,
  renderCustomModal,
  executeCustomModal,
  renderHelpOverlay,
  renderTooltip,
  extractTooltipSprite,
  syncGiftRedeemValidation,
  triggerGiftSendWrap,
};
