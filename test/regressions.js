'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { setTimeout: wait } = require('node:timers/promises');
const { CookieClickerTUI } = require('../src/app');
const { writablePath, writeAtomic } = require('../src/engine/save-file');
const { TerminalInput } = require('../src/tui/input');
const { SoundEngine } = require('../src/tui/audio');
const { ScreenBuffer } = require('../src/tui/screen');
const { encodeSixel } = require('../src/tui/sixel');
const { blitHalfBlock } = require('../src/tui/sprites');
const { cursorPose } = require('../src/ui/left-panel');
const { lumpFrames } = require('../src/ui/middle-panel');
const { buildingName } = require('../src/ui/helpers');
const { swapRemaining } = require('../src/ui/minigames/pantheon');
const { renderStockChart } = require('../src/ui/minigames/market');
const { renderShimmers, renderPopups } = require('../src/ui/overlays');
const { decodeSixel } = require('./decode-sixel');

module.exports = async function regressions({ test, clickRegionById, hoverRegionById, pressKey }) {
  const headless = { headless: true, ephemeral: true, cols: 144, rows: 44 };
  await test('Reserved save names and filesystem aliases are rejected before opening a writer', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tui-guard-'));
    const file = path.join(dir, 'fixture'), alias = path.join(dir, 'other.txt');
    try {
      for (const name of ['save.cki', 'SAVE.CKI', 'Save.cki.', 'save.cki:stream'])
        assert.throws(() => writablePath(path.join(dir, name)), /read-only/);
      fs.writeFileSync(file, 'untouched');
      fs.linkSync(file, alias);
      assert.throws(() => writeAtomic(alias, 'bad', file), /read-only/);
      assert.equal(fs.readFileSync(file, 'utf8'), 'untouched');
    } finally {
      for (const item of [alias, file]) fs.rmSync(item, { force: true });
      fs.rmdirSync(dir);
    }
  });

  await test('Isolated TUI save, failure reporting, resolution preference and fresh profile isolation', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tui-profile-'));
    const savePath = path.join(dir, 'profile.txt'), storage = path.join(dir, 'settings.json');
    const profile = (fresh = false) => {
      const a = new CookieClickerTUI({ headless: true, savePath, fresh });
      a.runtime.paths.storagePath = storage;
      return a;
    };
    let a = profile();
    try {
      await a.start();
      const G = a.runtime.Game;
      assert.equal(a.state.highRes, true);
      a.toggleResolution();
      G.bakeryNameSet('Test Batch');
      G.Earn(98765);
      assert(a.runtime.saveNow());
      assert(decodeURIComponent(fs.readFileSync(savePath, 'utf8')).endsWith('!END!'));
      assert(!('CookieClickerGame' in JSON.parse(fs.readFileSync(storage, 'utf8'))));
      a.runtime.savePath = dir;
      assert.equal(a.runtime.saveNow(), false);
      assert(a.runtime.saveError);
      a.runtime.savePath = savePath;
      a.stop();
      a = profile();
      await a.start();
      assert.equal(a.runtime.Game.bakeryName, 'Test Batch');
      assert.equal(a.state.highRes, false);
      a.stop();
      a = profile(true);
      await a.start();
      assert.equal(a.runtime.Game.cookies, 0);
      assert.equal(a.runtime.errors.length, 0);
    } finally {
      a.stop();
      for (const item of [storage, savePath]) fs.rmSync(item, { force: true });
      fs.rmdirSync(dir);
    }
  });

  await test('Sixel round-trip covers RLE, multiple colors, band breaks and partial bottom band', () => {
    const data = Uint32Array.from({ length: 30 * 17 }, (_, i) => [0,0xff0000,0xff00,0xff,0xffffff][Math.floor(i / 7) % 5]);
    const encoded = encodeSixel(data, 30, 17);
    assert(encoded.includes('!'));
    const result = decodeSixel('\x1b[1;1H' + encoded, 1, 2, 30, 17);
    assert.deepEqual(result.slice(0, data.length), data);
    assert.throws(() => decodeSixel('\x1b[2;1H' + encoded, 1, 2, 30, 17), /only 17px remain/);
  });

  await test('Bottom-row Sixel runs fit full six-pixel bands and leave preceding text untouched', () => {
    const s = new ScreenBuffer(91,70);
    for (const ch of [6, 7, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 32, 64]) {
      s.setPixelSize(10,ch);
      s.clear();
      const { colors, mask, size } = s.pixels;
      const last = (s.height - 1) * s.width;
      s.drawText(0, s.height - 2, 'Keep this row');
      mask[last] = mask[last + 20] = 1;
      colors.fill(0xff0000, last * size, (last+1) * size);
      colors.fill(0x00ff00, (last+20) * size, (last+21) * size);
      const first = s.renderDiff();
      const image = decodeSixel(first, s.width, s.height, 10, ch);
      assert(image.subarray(0, last * size).every(p => p === 0xffffffff));
      assert(image.subarray(last * size, (last+1) * size).every(p => p === 0xff0000));
      assert(image.subarray((last+20)*size, (last+21)*size).every(p => p === 0x00ff00));
      assert.equal(s.renderDiff(), '');
      colors[(last+1) * size - 1] = 0x0000ff;
      const update = s.renderDiff();
      assert.equal((update.match(/\x1bP/g) || []).length, 1);
      const patch = decodeSixel(update, s.width, s.height, 10, ch);
      assert.equal(patch[(last+1) * size - 1], 0x0000ff);
      assert.equal(patch[(last+20) * size], 0xffffffff);
    }
  });

  await test('Floating text preserves the artwork between strokes and restores it on expiry', () => {
    const s = new ScreenBuffer(40,16);
    for (const [cw,ch] of [[9,19], [10,20], [12,24]]) {
      s.setPixelSize(cw,ch);
      const { colors, mask, size } = s.pixels;
      const first = 4 * s.width + 2;
      mask.fill(1, first, first + 6);
      const region = colors.subarray(first * size, (first + 6) * size);
      for (let i = 0; i < region.length; i++) region[i] = i % 2 ? 0x804020 : 0x285472;
      const clean = region.slice();
      const frame = () => decodeSixel(s.renderDiff(), s.width, s.height, cw, ch);
      const start = frame();
      s.pushClip(3,4,4,1);
      s.drawOverlayText(2,4,'o+ 29*',0xffffff);
      s.popClip();
      assert(mask.subarray(first, first+6).every(Boolean));
      for (const i of [0,5]) {
        assert.deepEqual(region.slice(i*size,(i+1)*size), clean.slice(i*size,(i+1)*size));
      }
      // Only the one-pixel outlines of neighboring characters may reach
      // into a space. The entire interior must be unchanged.
      for (let y = 0; y < ch; y++) {
        const p = 2*size + y*cw;
        assert.deepEqual(region.slice(p+1,p+cw-1), clean.slice(p+1,p+cw-1));
      }
      const plus = region.subarray(size, size*2);
      assert(plus.some(p => p === 0xffffff));
      assert(plus.some((p,i) => p === clean[i+size]));
      const drawn = frame();
      assert(drawn.subarray((first+1)*size, (first+2)*size).some(p => p === 0xffffff));
      assert.equal(s.renderDiff(), '');
      region.set(clean);
      s.drawOverlayText(3,4,'+ 29',0xffffff,null,0.4);
      assert(plus.some((p,i) => p !== clean[i+size]));
      assert(plus.every(p => p !== 0xffffff));
      frame();
      region.set(clean);
      s.drawOverlayText(3,4,'+ 29',0xffffff,null,0);
      const restored = frame();
      for (const i of [1,3,4]) {
        const offset = (first+i)*size;
        assert.deepEqual(restored.slice(offset, offset+size), start.slice(offset, offset+size));
      }
      s.drawText(3,4,'X',0xffffff,0);
      assert(!mask[first+1] && s.renderDiff().includes('X'));
    }
  });

  await test('Block mode and missing glyphs use the local backdrop and preserve spaces', () => {
    const s = new ScreenBuffer(40,16);
    s.setCell(0,0,'▀',0x202020,0x404040);
    s.setCell(1,0,'▀',0x102030,0x324960);
    s.drawOverlayText(0,0,'+ 1',0xffff00);
    assert.equal(s.bg[0],0x303030);
    assert.equal(s.chars.slice(0,3).join(''),'+▀1');
    s.setPixelSize(9,19);
    const { mask, colors, size } = s.pixels;
    mask.fill(1,0,4);
    colors.fill(0x401020,0,size*4);
    s.pixels.fonts = new Map([[1, () => null]]);
    s.drawOverlayText(0,0,'a b',0xffffff);
    assert.equal(s.bg[0],0x401020);
    assert.deepEqual([...mask.slice(0,4)], [0,1,0,1]);
    s.drawOverlayText(0,0,'\u4e2d',0xffffff);
    assert.equal(s.chars[1],'');
    assert(!mask[1]);
  });

  await test('Mixed Unicode, a missing glyph and explicit backgrounds affect only their own cells', () => {
    const s = new ScreenBuffer(40,16);
    s.setPixelSize(9,19);
    const p = s.pixels;
    p.mask.fill(1);
    for (let j=0; j<p.colors.length; j++) p.colors[j] = j%2 ? 0x234567 : 0x103816;
    const before = p.colors.slice();
    const cell = i => p.colors.subarray(i*p.size,(i+1)*p.size);
    const painted = i => {
      const same = cell(i).filter((v,j)=>v === before[i*p.size+j]).length;
      assert(same > p.size/5 && same < p.size,'Lost background or glyph in cell '+i);
    };
    const font = p.glyphFor();
    assert(font('é') && font('ñ'));
    p.fonts.set(1,c=>c==='X' ? null : font(c));
    s.drawOverlayText(0,0,'Cafe\u0301 X 42 中!',0xffffff);
    assert.deepEqual([...p.mask.slice(0,13)],[1,1,1,1,1,0,1,1,1,1,0,0,1]);
    assert.equal(s.chars[5],'X');
    assert.equal(s.chars[10],'中');
    assert.equal(s.chars[11],'');
    for (const i of [0,3,7,8,12]) painted(i);
    s.drawText(14,0,'a b',0xffffff,null,4);
    s.setCell(18,0,'+',0xffffff);
    s.fillRect(20,0,2,1,'*',0xffffff);
    for (const i of [14,16,18,20,21]) painted(i);
    s.fillRect(20,0,2,1,' ',0x001122,0x334455);
    assert(!p.mask[20] && !p.mask[21] && p.mask[19] && p.mask[22]);
  });

  await test('Sprite edges preserve ANSI text, dividers and both halves of native blocks', () => {
    const s = new ScreenBuffer(40,16);
    const bg = 0x102030, fg = 0xffffff;
    s.setPixelSize(9,19);
    s.drawText(0,0,'A▀▄▐─中',fg,bg);
    const {cw,ch,size,colors,mask} = s.pixels;
    const data = new Uint8Array(7*cw*ch*4);
    for (let i=0;i<7;i++) data.set([255,0,0,255],4*i*cw);
    const sp = {data,raster:()=>({data,width:7*cw,height:ch})};
    blitHalfBlock(s,sp,0,0);
    assert.deepEqual([...mask.slice(0,8)],[1,1,1,1,1,0,0,0]);
    assert(colors.slice(0,size).includes(fg));
    assert.equal(colors[size],0xff0000);
    for (let i=1; i<size; i++) {
      const upper = Math.floor(i/cw) < (ch>>1);
      assert.equal(colors[size+i],upper ? fg : bg);
      assert.equal(colors[2*size+i],upper ? bg : fg);
      assert.equal(colors[3*size+i],i%cw >= (cw>>1) ? fg : bg);
      assert.equal(colors[4*size+i],Math.floor(i/cw) === (ch>>1) ? fg : bg);
    }
    s.clear();
    s.drawText(0,0,'B',fg,bg);
    s.pixels.line(s,0,0,3,0,0x55ff55,false);
    assert(colors.slice(0,size).includes(fg));
    s.setPixelSize();
    s.drawText(0,0,'B▄',fg,bg);
    blitHalfBlock(s,{width:2,height:2,data:Uint8Array.from([0,0,0,30,255,0,0,255,0,0,0,0,0,0,0,0])},0,0);
    assert.equal(s.chars[0],'B');
    assert.equal(s.bg[1],fg);
  });

  await test('Clipped hits, modal barriers, safe glyphs and fragmented terminal input', () => {
    const scr = new ScreenBuffer(80,24);
    scr.pushClip(8,8,3,3);
    scr.hits.add({ x: 0, y: 0, w: 50, h: 50, z: 1, onWheel() {} });
    scr.popClip();
    assert(!scr.hits.hitTest(1,1));
    assert(scr.hits.hitTest(8,8));
    scr.hits.add({ x: 8, y: 8, w: 1, h: 1, barrier: true, z: 3 });
    assert(!scr.hits.hitTest(8,8,r => r.onWheel));
    scr.drawText(0,0,'\u2581\u2582\u2605\u2726\u{1f512}\u{1f36a}');
    assert.equal(scr.chars.slice(0,6).join(''), '******');
    const input = new TerminalInput(), keys = [], mouse = [];
    input.on('key', e => keys.push(e.name));
    input.on('mouse', e => mouse.push(e));
    input.feed('\x1b'); input.feed('[<20;7;9M\x1b[<32;8;9M\x1b[<2;9;9M');
    assert(mouse[0].shift && mouse[0].ctrl && mouse[1].type === 'drag' && mouse[2].button === 2);
    const bytes = Buffer.from('\u00e9');
    input._onData(bytes.subarray(0,1)); input._onData(bytes.subarray(1));
    input.feed('\x1b[17~');
    assert.deepEqual(keys, ['\u00e9', 'f6']);
  });

  await test('Cursor ring spacing and individual poke animation, all five lump types and seven phases', () => {
    for (let i = 0; i < 5; i++) assert.equal(cursorPose(i*50,0,false).distance, 140 + i*16);
    assert(Array.from({length: 300}, (_,t) => cursorPose(0,t,true)).some(p => p.poke === 6));
    for (let type = 0; type < 5; type++) for (let phase = 0; phase <= 6; phase++) {
      const f = lumpFrames({ lumpT: 0, lumpOverripeAge: 700, lumpCurrentType: type }, phase*100);
      const row = phase >= (type === 1 ? 6 : 4) ? [14,15,16,17,27][type] : 14;
      assert.deepEqual(phase === 6 ? f.next : f.base, [23 + phase, row]);
    }
    assert.equal(lumpFrames({ lumpT: 0, lumpOverripeAge: 700, lumpCurrentType: 2 }, 350).alpha, 0.5);
  });

  await test('Every visible stock contributes a separate line and hidden series disappear in both modes', () => {
    const goodsById = [1, 2, 3].map((val, id) => ({ id, symbol: 'ABC', val, vals: Array(30).fill(val), active: true }));
    const scr = new ScreenBuffer(80,24);
    for (const high of [false,true]) {
      if (high) scr.setPixelSize(10,20);
      for (const hidden of [false,true]) {
        scr.clear(); goodsById[1].hidden = hidden;
        renderStockChart(scr, { goodsById }, goodsById[0], 0,0,38,8,'line');
        const colors = new Set(high ? scr.pixels.colors : [...scr.fg, ...scr.bg]);
        assert(colors.has(0xf4cd67) && colors.has(0x95e270));
        assert.equal(colors.has(0x56dce7), !hidden);
      }
    }
  });

  await test('Click animation uses elapsed time, keeps the cursor ring fixed and preserves the hit target', async () => {
    const a = new CookieClickerTUI({...headless,cols:91,rows:35});
    try {
      await a.start();
      const {runtime:r,screen:s,sprites} = a;
      const G = r.Game;
      G.Earn(30000);
      G.Objects.Cursor.buyFree(15);
      assert.equal(G.Objects.Cursor.amount,15);
      G.prefs.wobbly = G.prefs.cursors = 1;
      G.CloseNotes();
      r.lastCookieClickAt = 1000;
      const spring = r.stepCookieSpring.bind(r);
      assert.equal(spring(false,false,1000),0.91);
      assert.equal(spring(false,false,1000),0.91);
      assert(spring(false,false,1120)>1);
      assert.equal(spring(false,false,1500),1);
      for (const [cw,ch] of [[9,19],[10,20],[0,0]]) {
        s.setPixelSize(cw,ch);
        const hands = new Set();
        const originalRotate = sprites.getRotatedSprite.bind(sprites);
        const originalDisc = sprites.getScaledDisc.bind(sprites);
        let cookie;
        sprites.getRotatedSprite = (...args)=>{
          const sprite = originalRotate(...args);
          if (args[0]==='cursor.png') hands.add(sprite);
          return sprite;
        };
        sprites.getScaledDisc = (...args)=>{
          const sprite = originalDisc(...args);
          if (args[0]==='perfectCookie.png') cookie=sprite;
          return sprite;
        };
        let trace, size;
        if (s.pixels) {
          const blit = s.pixels.blit.bind(s.pixels);
          s.pixels.blit = (screen,sprite,x,y,opts)=>{
            if (hands.has(sprite)) trace.push([x,y]);
            if (sprite===cookie) {
              size = sprite.raster(cw,ch).width;
              trace.push([Math.round(x*cw)+size/2,Math.round(y*ch)+size/2]);
            }
            blit(screen,sprite,x,y,opts);
          };
        }
        let first;
        const diameters = new Set();
        for (const now of [1000,1025,1050,1075,1100,1125,1200,1500]) {
          trace = [];
          r.stepCookieSpring = ()=>spring(false,false,now);
          a.renderToBuffer();
          const {x,y,w,h} = s.hits.regions.find(r=>r.id==='bigCookie');
          if (cw) {
            assert.equal(trace.length,16);
            diameters.add(size);
          } else trace.push([cookie.width,cookie.height]);
          trace.push([x,y,w,h]);
          first ??= trace;
          assert.deepEqual(trace,first);
        }
        if (cw) assert(diameters.size>=4);
        sprites.getRotatedSprite = originalRotate;
        sprites.getScaledDisc = originalDisc;
      }
      assert.equal(r.errors.length,0);
    } finally { a.stop(); }
  });

  await test('Shimmer graphics follow live fade, size and expiry without consuming a game tick', async () => {
    const a = new CookieClickerTUI(headless);
    try {
      await a.start();
      const {screen:s,runtime:r,state}=a;
      const G = r.Game;
      const reward = r.runCode("new Game.shimmer('golden')");
      reward.x=200; reward.y=200;
      s.setPixelSize(9,19);
      const opacity = [];
      const original = s.pixels.blit.bind(s.pixels);
      s.pixels.blit = (screen,sprite,x,y,opts)=>{
        opacity.push(opts.alphaScale);
        original(screen,sprite,x,y,opts);
      };
      const samples = [];
      for (const fraction of [0,0.08,0.5,0.95]) {
        reward.life = Math.round(reward.dur*G.fps*(1-fraction));
        G.Logic();
        const before = reward.life;
        s.clear();
        opacity.length=0;
        renderShimmers(s,state);
        assert.equal(reward.life,before);
        const hit = s.hits.regions.find(h=>h.id==='shimmer-'+reward.id);
        assert(hit?.onClick);
        assert.equal(opacity[0]??0,Number(reward.l.style.opacity));
        samples.push([opacity[0]??0,hit.w]);
      }
      assert(samples[0][0]===0 && samples[1][0]>0 && samples[1][0]<samples[2][0]);
      assert(samples[2][0]>0.95 && samples[3][0]<samples[2][0]);
      assert(samples[1][1]<samples[2][1] && samples[3][1]<samples[2][1]);
      reward.life=1;
      G.Logic(); s.clear(); renderShimmers(s,state);
      assert(!s.hits.regions.some(h=>h.id==='shimmer-'+reward.id));
      assert.equal(r.errors.length,0);
    } finally {a.stop();}
  });

  await test('Reindeer crossings and floating rewards preserve every uncovered pixel', async () => {
    const app = new CookieClickerTUI(headless);
    try {
      await app.start();
      const {screen:s,runtime:r,state} = app, G = r.Game;
      const deer = r.runCode("new Game.shimmer('reindeer')");
      deer.l.style.opacity = '1';
      deer.y = G.windowH*0.44;
      s.resize(91,35);
      s.setPixelSize(9,19);
      const p = s.pixels, { colors, size, mask, cw, ch } = p;
      mask.fill(1);
      for (let j=0;j<colors.length;j++) colors[j] = j%2 ? 0x123345 : 0x342314;
      const clean = colors.slice();
      const sprite = app.sprites.getRotatedSprite('frostedReindeer.png',0,0,0,0,10,5,0).raster(cw,ch);
      for (const life of [80,79,78]) {
        colors.set(clean);
        s.hits.clear();
        deer.life = life;
        renderShimmers(s,state);
        assert(s.hits.regions.some(hit=>hit.id==='shimmer-'+deer.id));
        const dx = Math.round((1+(1-life/(deer.dur*G.fps))*79)*cw);
        const dy = Math.round((2+0.44*27-4*Math.abs(Math.sin(life*0.1)))*ch);
        let changed = 0;
        for (let j=0;j<colors.length;j++) {
          if (colors[j] === clean[j]) continue;
          const cell = Math.floor(j/size);
          const x = cell%s.width*cw + j%cw - dx;
          const y = Math.floor(cell/s.width)*ch + Math.floor(j%size/cw) - dy;
          assert(x>=0 && y>=0 && x<sprite.width && y<sprite.height);
          assert(sprite.data[(y*sprite.width+x)*4+3]>0);
          changed++;
        }
        assert(changed>100 && mask.every(Boolean));
        s.renderDiff();
      }
      colors.set(clean);
      r.popups=[{text:'Reindeer found!<br>+100 cookies',termX:21,termY:10,createdAt:Date.now(),ttl:2000}];
      renderPopups(s,state);
      assert(mask.every(Boolean) && colors.some((v,i)=>v!==clean[i]));
      assert(colors.every((v,i)=>i%size!==0 || v===clean[i]));
      assert.equal(r.errors.length,0);
    } finally { app.stop(); }
  });

  const a = new CookieClickerTUI(headless);
  const { screen, runtime, state } = a;
  const click = (id, extra) => clickRegionById(a,id,extra);
  const hover = id => hoverRegionById(a,id);
  const key = name => pressKey(a,name);
  const region = id => screen.hits.regions.find(r => r.id === id);
  const resize = (w,h) => { screen.resize(w,h); runtime.updateViewport(w,h); a.renderToBuffer(); };
  const rowOf = r => screen.chars.slice(r.y * screen.width + r.x, r.y * screen.width + r.x + r.w).join('');
  try {
    await a.start();
    const G = runtime.Game;
    await test('DA1 detection, cell metrics, high-res default, F6, Options and damage tracking', () => {
      assert(state.highRes && !screen.pixels);
      a.input = new TerminalInput();
      a._bindInput();
      a.input.feed('\x1b[?61;6;7c');
      assert(!screen.pixels);
      a.input.feed('\x1b'); a.input.feed('[?61;4;6;7c\x1b[6;18;9t');
      assert.equal(screen.pixels.cw, 9);
      assert.equal(screen.pixels.ch, 18);
      screen.clear();
      const sprite = a.sprites.getFullSprite('perfectCookie.png', 10,5);
      screen.pushClip(1,1,8,3);
      blitHalfBlock(screen, sprite,0,0);
      screen.popClip();
      assert(screen.pixels.mask[145] && !screen.pixels.mask[1]);
      assert(screen.renderDiff().includes('\x1bP'));
      assert.equal(screen.renderDiff(), '');
      screen.drawText(1,1,'X',0xffffff,0);
      assert(!screen.pixels.mask[145]);
      assert(screen.renderDiff().includes('X'));
      a.input.feed('\x1b[17~');
      assert(!screen.pixels);
      key('o'); click('resolutionToggle');
      assert(screen.pixels);
      assert.equal(runtime.browser.localStorage.getItem('tuiResolution'), 'high');
      click('resolutionToggle'); key('o');
      assert(!screen.pixels);
    });
    await test('Ctrl+L requests a complete redraw, including inside Options', () => {
      key('o');
      const render = a.renderFrame;
      let stream = '';
      try {
        a.renderFrame = () => { a.renderToBuffer(); stream = screen.renderDiff(); };
        a.input.feed('\x0c');
        assert(stream.includes('\x1b[2J\x1b[H'));
        assert(stream.includes('Options') && stream.includes('Store'));
        assert.equal(G.onMenu, 'prefs');
      } finally {
        a.renderFrame = render;
        key('o');
      }
    });
    await test('Options navigation, slider clicks, drag, wheel and quit confirmation work at 80 columns', () => {
      const original = {volume:G.volume,volumeMusic:G.volumeMusic,warn:G.prefs.warn};
      try {
        resize(80,24); key('o');
        key('tab');
        assert.equal(state.optionsJump,'audio');
        for (const [id,prop] of [['volSlider','volume'],['volMusicSlider','volumeMusic']]) {
          const slider = region(id);
          const send = (type,x) => a.handleMouse({type,button:0,x,y:slider.y});
          send('down',slider.x);
          assert.equal(G[prop],0);
          send('drag',slider.x+slider.w+3);
          assert.equal(G[prop],100);
          send('up',slider.x+slider.w);
          send('wheeldown',slider.x+1);
          assert.equal(G[prop],95);
          assert(!state.slider);
        }
        click('optionsSection-view');
        assert(region('resolutionToggle') && region('optToggle-fancy'));
        pressKey(a,'tab',{shift:true});
        assert.equal(state.optionsJump,'audio');
        click('optionsSection-play');
        G.prefs.warn=0; click('optToggle-warn');
        assert(G.prefs.warn);
        key('q');
        assert.equal(runtime.activePrompt.id,'TuiQuit');
        assert(!region('product-0'));
        key('enter');
        assert(!G.promptOn && !a._cleanedUp);
        key('end');
        assert(screen.chars.join('').includes('Wipe save'));
      } finally {
        G.prefs.warn=original.warn; G.setVolume(original.volume); G.setVolumeMusic(original.volumeMusic);
        G.ClosePrompt(); G.ShowMenu(''); state.scroll.options=0; resize(144,44);
      }
    });

    await test('Narrow statistics, filters, Info links and scrollable Help work in both resolutions', () => {
      try {
        for (const [cw,ch] of [[0,0],[9,19]]) {
          screen.setPixelSize(cw,ch);
          resize(80,24); key('t');
          const mid = a.computeLayout().mid;
          const visible = id => {
            const b = region(id);
            assert(b && b.x>=mid.x && b.x+b.w<=mid.x+mid.w,id);
          };
          for (const id of ['overview','achievs','upgrades']) visible('statsTab-'+id);
          pressKey(a,'tab',{shift:true});
          assert.equal(state.statsTab,'achievs');
          for (const id of ['all','won','locked','shadow']) visible('statsFilter-achievs-'+id);
          click('statsFilter-achievs-shadow'); assert.equal(state.statsAchFilter,'shadow');
          click('statsFilter-achievs-all'); click('statsTab-overview');
          key('i'); click('infoSection-updates');
          const history = state.scroll.info;
          assert(history>0);
          click('infoSection-end'); assert(state.scroll.info>history);
          click('infoSection-about'); assert.equal(state.scroll.info,0);
          key('f1'); assert(region('helpDown') && !region('product-0'));
          click('helpDown'); assert(state.scroll.help>0);
          key('end'); assert(screen.chars.join('').includes('F6 / Ctrl+L'));
          key('home'); assert.equal(state.scroll.help,0);
          key('escape'); assert.equal(G.onMenu,'log');
          key('escape');
        }
      } finally {
        state.showHelp=false; G.ShowMenu(''); screen.setPixelSize(); resize(144,44);
      }
    });

    await test('Wide store uses drawn price markers and the same large count font for Cursor and Grandma', () => {
      const original = G.ObjectsById.slice(0,2).map(b=>b.amount);
      try {
        screen.setPixelSize(9,19);
        const labels = [];
        const label = screen.pixels.label.bind(screen.pixels);
        screen.pixels.label = (...args)=>{labels.push([args[1],args[6]]);return label(...args);};
        G.Objects.Cursor.amount=75; G.Objects.Grandma.amount=60;
        a.renderToBuffer();
        assert(labels.some(([t,scale])=>t==='75' && scale>1.5));
        assert(labels.some(([t,scale])=>t==='60' && scale>1.5));
        assert(!labels.some(([t])=>t==='o'));
        for (const id of [0,1]) {
          const hit=region('product-'+id);
          assert(screen.pixels.mask[(hit.y+1)*screen.width+hit.x+8]);
        }
      } finally {
        original.forEach((v,i)=>{G.ObjectsById[i].amount=v;});
        screen.setPixelSize();
      }
    });

    await test('Windows music commands switch track, adjust volume once, stop and change repeat', () => {
      const sound = new SoundEngine(runtime.paths.srcDir);
      const messages = [];
      sound.proc = { stdin: { write: s => messages.push(s.split('|')[0].trim()) } };
      sound.updateMusic('click.mp3',0.2);
      sound.updateMusic('click.mp3',0.2);
      sound.updateMusic('click.mp3',0.3);
      sound.updateMusic('ascend.mp3',0.3,false);
      sound.updateMusic(null,0);
      assert.deepEqual(messages, ['LOOP','MUSIC','MUSICVOL','LOOP','MUSIC','MUSICSTOP']);
    });
    await test('Every milk, selectable background, Grandmapocalypse stage and store tile decodes', () => {
      const pics = G.AllMilks.map(m => m.pic);
      const bg = Object.values(G.BGsByChoice).map(m => m.pic + '.jpg');
      for (const name of [...pics, ...bg, 'grandmas1.jpg','grandmas2.jpg','grandmas3.jpg','storeTile.jpg',
          'heraldFlag.png','shineGold.png','shineRed.png','smallCookies.png']) {
        const img = a.sprites.loadImage(name);
        assert(img?.width && img.data.length === img.width * img.height * 4, name);
      }
    });
    await test('Real SFX hook and automatic background music follow live volume and game state', () => {
      const events = [];
      const original = { bgMusic:G.prefs.bgMusic, volume:G.volume, volumeMusic:G.volumeMusic, wrath:G.elderWrath };
      try {
        a.sound = { playSfx: (...args) => events.push(args), updateMusic: (...args) => events.push(args) };
        G.setVolume(50);
        runtime.runCode("PlaySound('snd/tick.mp3', 0.5)");
        assert.deepEqual(events.at(-1), ['snd/tick.mp3',0.0625]);
        G.prefs.bgMusic = 1;
        G.volumeMusic = 50;
        G.elderWrath = 2;
        a._syncMusic(true);
        assert.equal(events.at(-1)[0], 'grandmapocalypse.mp3');
        G.elderWrath = 0;
        a._syncMusic(true);
        assert.equal(events.at(-1)[0], 'click.mp3');
        G.volumeMusic = 0;
        a._syncMusic(true);
        assert.deepEqual(events.at(-1), [null,0]);
      } finally {
        a.sound = null;
        G.prefs.bgMusic = original.bgMusic; G.volume = original.volume;
        G.volumeMusic = original.volumeMusic; G.elderWrath = original.wrath;
      }
    });
    await test('Name input mirrors the DOM, export and invalid/valid paste import keep prompts usable', () => {
      key('n');
      click('promptBtn-1');
      assert.equal(runtime.getElement('bakeryNameInput').value, state.promptInput.value);
      pressKey(a,'u',{ctrl:true}); a.handlePaste('Pastry');
      assert.equal(runtime.getElement('bakeryNameInput').value, 'Pastry');
      click('promptBtn-0');
      assert.equal(G.bakeryName,'Pastry');
      assert(G.HasAchiev("What's in a name"));
      key('e');
      const code = state.promptInput.value;
      assert(region('exportCopyClip') && region('exportSaveFile'));
      assert(decodeURIComponent(code).endsWith('!END!'));
      key('escape');
      G.bakeryNameSet('Another');
      pressKey(a,'o',{ctrl:true}); a.handlePaste('not a save'); key('enter');
      assert(G.promptOn && state.promptInput.error);
      pressKey(a,'u',{ctrl:true}); a.handlePaste(code); key('enter');
      assert(!G.promptOn && G.bakeryName === 'Pastry');
    });
    await test('Narrow and wide ticker clicks grant the correct achievements', () => {
      resize(80,24);
      click('newsTicker');
      assert(G.HasAchiev('Stifling the press'));
      resize(144,44);
      G.TickerClicks = 49;
      click('newsTicker');
      assert(G.HasAchiev('Tabloid addiction'));
    });
    await test('Protected language prompt resists Escape/Enter, and live localization round-trips', () => {
      G.showLangSelection(true);
      a.renderToBuffer();
      assert.equal(runtime.activePrompt.id, 'ChangeLanguage');
      key('escape'); key('enter');
      assert(G.promptOn);
      click('langPick-FR');
      assert(!G.promptOn);
      assert.notEqual(G.Objects.Grandma.dname, 'Grandma');
      G.showLangSelection();
      click('langPick-EN');
      assert.equal(G.Objects.Grandma.dname, 'Grandma');
    });
    await test('Wipe confirmation blocks underlying clicks and scroll, Tab/Enter cancels the second stage', () => {
      G.HardReset();
      a.renderToBuffer();
      assert.equal(runtime.activePrompt.id, 'WipeSave');
      assert(!region('bigCookie') && !region('product-0'));
      click('promptBtn-0');
      assert.equal(runtime.activePrompt.id, 'ReallyWipeSave');
      key('tab'); key('enter');
      assert(!G.promptOn && G.HasAchiev('Tabloid addiction'));
    });
    await test('SpendLump confirmation, ModData and nested clone gene prompts are interactive', async () => {
      G.lumps = 5;
      G.prefs.askLumps = 1;
      let calls = 0;
      G.spendLump(1,'test', () => calls++)();
      assert.equal(runtime.activePrompt.id, 'SpendLump');
      click('promptBtn-0');
      assert.equal(calls,1);
      assert.equal(G.lumps,4);
      G.modSaveData.example = 'example';
      G.CheckModData();
      assert.equal(runtime.activePrompt.id,'ModData');
      click('modDel-0');
      assert(!G.modSaveData.example);
      G.ClosePrompt();
      G.YouCustomizer.prompt();
      a.renderToBuffer();
      await wait(60);
      const before = a.sprites.getClone(G,12,6).raster(10,20).data;
      click('youGeneR-hair');
      assert.notDeepEqual(a.sprites.getClone(G,12,6).raster(10,20).data, before);
      const gene = G.YouCustomizer.save();
      click('youExp');
      assert.equal(state.promptInput.value, gene);
      assert(!state.promptInput.editable);
      click('promptBtn-0'); click('youImp');
      assert(state.promptInput.editable);
      a.handlePaste(gene);
      key('enter');
      assert.equal(runtime.activePrompt.id, 'CustomizeYou');
      click('promptBtn-0');
      assert(!G.promptOn);
    });


    await test('Offline CpS and two overdue normal sugar lumps accrue on import', async () => {
      G.Earn(2e9);
      G.Objects.Cursor.buyFree(10);
      G.Upgrades['Twin Gates of Transcendence'].bought = 1;
      G.CalculateGains();
      G.lumps = G.lumpsTotal = 5;
      G.lumpCurrentType = 0;
      G.computeLumpTimes();
      G.lumpT = Date.now() - Math.floor(G.lumpOverripeAge * 2.1);
      G.time = Date.now() - 600000;
      const before = G.cookies;
      const code = runtime.exportSave();
      G.time = G.lumpT = Date.now();
      const loaded = new CookieClickerTUI({ ...headless, importSaveData: code });
      try {
        await loaded.start();
        const g = loaded.runtime.Game;
        assert(g.cookies > before, 'Offline cookies did not accrue');
        assert.equal(g.lumps,7);
        assert.equal(loaded.runtime.errors.length,0);
      } finally { loaded.stop(); }
    });

    await test('Store hover animates a one-row shelf, buy-all gating and Business Day names', () => {
      G.CloseNotes();
      G.prefs.fancy = 1;
      G.Upgrades['Inspired checklist'].bought = 0;
      G.UpgradesInStore = Object.values(G.UpgradesById).slice(0,18);
      Object.assign(state.mouse, { x: -1, y: -1 });
      state.shelf = null;
      a.renderToBuffer();
      assert.equal(state.shelf.height, 4);
      assert(!region('storeBuyAll'));
      const target = screen.hits.regions.find(r => r.id.startsWith('upgrade-store-'));
      hover(target.id);
      state.shelf.time = Date.now() - 30;
      a.renderToBuffer();
      assert(state.shelf.height > 4 && state.shelf.height < 12);
      G.Upgrades['Inspired checklist'].bought = 1;
      Object.assign(state.mouse,{x:1,y:1});
      state.shelf.time = Date.now() - 500;
      a.renderToBuffer();
      assert.equal(state.shelf.height,4);
      assert(region('storeBuyAll'));
      G.season = 'fools';
      assert.equal(buildingName(G,G.Objects.Farm), G.foolObjects.Farm.name);
      G.season = '';
      G.RebuildUpgrades();
    });
    await test('Hover keys buy 100 and 10, right-click sells one, narrow tooltip avoids target', () => {
      G.CloseNotes();
      G.Earn(1e40);
      G.RefreshStore();
      const start = G.Objects.Cursor.amount;
      hover('product-0'); key('x');
      assert.equal(G.Objects.Cursor.amount, start + 100);
      hover('product-0'); key('v');
      assert.equal(G.Objects.Cursor.amount, start + 110);
      click('product-0', { button: 2 });
      assert.equal(G.Objects.Cursor.amount, start + 109);
      resize(80,24);
      const b = hover('product-0');
      a.renderToBuffer();
      const t = state.tooltipRect;
      assert(t && t.x >= 0 && t.y >= 0 && t.x + t.w <= 80 && t.y+t.h <= 24);
      assert(t.x + t.w <= b.x || t.x >= b.x + b.w || t.y+t.h <= b.y || t.y >= b.y + b.h);
      resize(144,44);
    });

    G.ClosePrompt(); G.CloseNotes();
    for (const b of G.ObjectsById.slice(1)) {
      b.buyFree(b.id === 7 ? 400 : 5);
      b.level = 10;
      b.highest = b.amount;
      b.mute(0);
    }
    G.LoadMinigames();
    await runtime.waitForMinigames(2500);
    G.CalculateGains();
    G.CloseNotes();
    state.minigameExpanded = true;
    const garden = G.Objects.Farm.minigame;
    const market = G.Objects.Bank.minigame;
    const temple = G.Objects.Temple.minigame;
    const spells = G.Objects['Wizard tower'].minigame;

    await test('Textured header, lumps and stacked notifications stay clickable at 80 columns', () => {
      const mouse = {...state.mouse};
      try {
        Object.assign(state.mouse,{x:-1,y:-1});
        G.CloseNotes();
        G.Notify('Achievement unlocked','Making some dough',[0,0],10);
        G.Notify('A long heading','This message should wrap into the second line without any boilerplate.',[1,0],10);
        screen.setPixelSize(9,19);
        resize(80,24);
        const {mask,colors,size} = screen.pixels;
        const notes = screen.hits.regions.filter(h=>h.id.startsWith('noteBox-'));
        assert.equal(notes.length,2);
        assert(notes[0].y>=notes[1].y+notes[1].h);
        for (const h of [...notes,...['navPrefs','navLog','navStats','navLegacy','sugarLump','newsTicker'].map(region)]) {
          assert(h && h.x>=0 && h.x+h.w<=80);
          for (let j=0;j<h.h;j++) {
            const cell = (h.y+j)*screen.width+h.x;
            assert(mask.slice(cell,cell+h.w).every(Boolean),h.id+' contains a hole');
            assert(new Set(colors.slice(cell*size,(cell+h.w)*size)).size>10,h.id+' is flat');
          }
        }
        const closer = region('closeNote-'+notes[0].id.slice('noteBox-'.length));
        assert.equal(screen.hits.hitTest(closer.x,closer.y).id,closer.id);
        const dismiss = region('closeAllNotes');
        assert.equal(screen.hits.hitTest(dismiss.x,dismiss.y).id,dismiss.id);
        dismiss.onClick();
        a.renderToBuffer();
        assert(!region('closeAllNotes') && !region(notes[0].id));
      } finally {
        G.CloseNotes();
        Object.assign(state.mouse,mouse);
        screen.setPixelSize();
        resize(144,44);
      }
    });

    await test('Upgrade and achievement cards avoid the target and restore the scene on exit', () => {
      const mouse = {...state.mouse};
      const oldUpgrades = G.UpgradesInStore;
      const tab = state.statsTab;
      try {
        G.UpgradesInStore = [G.UpgradesById[0]];
        screen.setPixelSize(10,20);
        for (const [menu,prefix] of [['','upgrade-store-'],['stats','crate-achievs-']]) {
          if (G.onMenu!==menu) G.ShowMenu(menu);
          state.statsTab = 'achievs';
          Object.assign(state.mouse,{x:-1,y:-1});
          resize(80,24);
          const hit = screen.hits.regions.find(r=>r.id.startsWith(prefix));
          assert(hit,prefix);
          Object.assign(state.mouse,{x:hit.x+1,y:hit.y+1});
          a.renderToBuffer();
          const t = state.tooltipRect;
          assert(t && t.x>=0 && t.y>=0 && t.x+t.w<=80 && t.y+t.h<=24);
          assert(t.x+t.w<=hit.x || t.x>=hit.x+hit.w || t.y+t.h<=hit.y || t.y>=hit.y+hit.h);
          for (let j=0;j<t.h;j++) {
            const i = (t.y+j)*80+t.x;
            assert(screen.pixels.mask.slice(i,i+t.w).every(Boolean));
          }
          assert.equal(screen.hits.hitTest(hit.x+1,hit.y+1).id,hit.id);
          Object.assign(state.mouse,{x:-1,y:-1});
          a.renderToBuffer();
          assert.equal(state.tooltipRect,null);
        }
      } finally {
        G.ShowMenu('');
        state.statsTab = tab;
        G.UpgradesInStore = oldUpgrades;
        Object.assign(state.mouse,mouse);
        screen.setPixelSize();
        resize(144,44);
      }
    });

    await test('Store text and diorama controls stay in the artwork when tooltips open and close', () => {
      const mouse = { ...state.mouse };
      try {
        Object.assign(state.mouse, { x: -1, y: -1 });
        for (const [w,h,cw,ch] of [[91,35,9,19], [144,44,10,20]]) {
          screen.setPixelSize(cw,ch);
          resize(w,h);
          const { mask } = screen.pixels;
          const card = region('product-1');
          const row = region('centerBldRow-1');
          assert(card && row);
          const painted = r => {
            const start = r.y * w + r.x;
            return mask.slice(start, start + r.w).every(Boolean);
          };
          for (let y = card.y; y < card.y + card.h; y++) assert(painted({ ...card, y }));
          assert(painted(row) && painted(region('openMg-2')));
          assert.equal(screen.hits.hitTest(card.x+8, card.y).id, card.id);
          Object.assign(state.mouse, { x: card.x+8, y: card.y });
          a.renderToBuffer();
          const tip = state.tooltipRect;
          assert(tip && painted(tip) && painted(card));
          assert(tip.x+tip.w<=card.x || tip.y+tip.h<=card.y || tip.y>=card.y+card.h);
          assert(!card.tooltip().includes('class="name">???'));
          assert.equal(region('lvlBld-1').y,row.y+row.h-1);
          if (G.prefs.extraButtons) assert.equal(region('muteBld-1').y,row.y+row.h-1);
          Object.assign(state.mouse, { x: -1, y: -1 });
          a.renderToBuffer();
          assert(painted(row) && painted(card));
        }
      } finally {
        Object.assign(state.mouse, mouse);
        screen.setPixelSize();
        resize(144,44);
      }
    });

    await test('Rapid clicks stack over the cookie without cutting holes for amounts or crumbs', () => {
      const { fancy, wobbly } = G.prefs;
      const { clickParticles, crumbParticles } = runtime;
      const mouse = { ...state.mouse };
      try {
        Object.assign(state.mouse,{x:-1,y:-1});
        Object.assign(G.prefs,{fancy:0,wobbly:0});
        runtime.clickParticles = [];
        runtime.crumbParticles = [];
        screen.setPixelSize(9,19);
        resize(91,35);
        const hit = region('bigCookie');
        const x = hit.x + hit.w/2, y = hit.y + hit.h/2;
        const { colors, mask, size } = screen.pixels;
        const before = colors.slice();
        const createdAt = Date.now() + 1000;
        runtime.clickParticles = Array.from({length:3}, () => ({x,y,text:'+2,997',createdAt}));
        runtime.crumbParticles = [{x,y:y+1,vx:0,vy:0,ch:'*',createdAt}];
        a.renderToBuffer();
        for (let dy = -2; dy <= 1; dy++) {
          const cell = (y+dy)*91 + x;
          assert(mask.slice(cell-3,cell+3).every(Boolean));
          const pixels = colors.subarray(cell*size,(cell+1)*size);
          assert(pixels.some((p,i) => p !== before[cell*size+i]));
          assert(pixels.some((p,i) => p === before[cell*size+i]));
        }
        for (const p of [...runtime.clickParticles,...runtime.crumbParticles]) p.createdAt -= 3000;
        a.renderToBuffer();
        const cell = y*91 + x;
        assert.deepEqual(colors.slice(cell*size,(cell+1)*size), before.slice(cell*size,(cell+1)*size));
      } finally {
        Object.assign(state.mouse,mouse);
        Object.assign(G.prefs,{fancy,wobbly});
        Object.assign(runtime,{clickParticles,crumbParticles});
        screen.setPixelSize();
        resize(144,44);
      }
    });

    await test('All 19 muted buildings wrap into clickable rows in a narrow terminal', () => {
      try {
        for (const b of G.ObjectsById.slice(1)) b.mute(1);
        resize(80,24);
        for (let i = 1; i <= 19; i++) assert(region('muteBld-' + i));
        click('muteBld-19');
        assert(!G.Objects.You.muted);
      } finally {
        for (const b of G.ObjectsById.slice(1)) b.mute(0);
      }
    });
    await test('All four minigames expose their actions at 80x24, including all eight trades', () => {
      market.officeLevel = 5;
      G.T = Math.ceil(G.T / 10) * 10;
      market.logic();
      market.tick();
      resize(80,24);
      key('1');
      for (const id of ['gardenToolBtn-3','gardenTile-5-5','gardenSeedBtn-0','gardenSoilBtn-4']) assert(region(id),id);
      key('2');
      for (const n of [1,10,100,10000,-1,-10,-100,-10000]) assert(region('mktAct-0-' + n),n);
      key('3');
      assert(region('pantheonSlot-2') && region('pantheonGod-0'));
      key('4');
      assert(region('grimoireSpellBtn-8'));
      key('4');
    });
    resize(144,44);
    if (state.openMinigame !== 'Farm') key('1');
    await test('Garden modifier fallback supports replanting, species harvest and protected harvest-all', () => {
      G.Earn(1e80);
      click('gardenSeedBtn-0');
      hover('gardenTile-0-0'); key('x');
      assert.equal(garden.plot[0][0][0],1);
      assert.equal(garden.seedSelected,0);
      hover('gardenTile-1-0'); key('x');
      garden.plot[0][0][1] = 99;
      hover('gardenSeedBtn-0'); key('z');
      assert.equal(garden.plot[0][0][0],0);
      assert.equal(garden.plot[0][1][0],1);
      garden.plot[0][0] = [1,99];
      const immortal = garden.plantsById.find(p => p.immortal);
      garden.plot[0][2] = [immortal.id + 1,99];
      click('gardenToolBtn-2', { ctrl:true, shift:true });
      assert.deepEqual(garden.plot[0].slice(0,3).map(t => t[0]).join(','), '0,1,' + (immortal.id+1));
      assert(!G.keys[16] && !G.keys[17]);
      click('gardenToolBtn-1');
      assert(garden.freeze);
      click('gardenToolBtn-1');
      click('gardenToolBtn-2');
      assert(!garden.plot[0].some(t => t[0]));
    });
    await test('Garden sacrifice cancel and confirm use native prompt and give exactly ten lumps', () => {
      for (const p of garden.plantsById) garden.unlockSeed(p);
      garden.plantsUnlockedN = garden.plantsN;
      const start = G.lumps;
      click('gardenToolBtn-4');
      assert(G.promptOn);
      click('promptBtn-1');
      assert.equal(G.lumps,start);
      click('gardenToolBtn-4'); click('promptBtn-0');
      assert(!G.promptOn);
      assert.equal(G.lumps,start+10);
      assert.equal(garden.plantsById.filter(p => p.unlocked).length,1);
      assert(G.HasAchiev('Seedless to nay'));
    });
    G.ClosePrompt(); G.CloseNotes();
    await test('Market shows active loan and debt separately, disables repeated borrowing', () => {
      key('2');
      click('bankLoanBtn-1');
      assert(G.hasBuff('Loan 1'));
      market.takeLoan(2,true);
      a.renderToBuffer();
      const loan = region('bankLoanBtn-1'), debt = region('bankLoanBtn-2');
      assert(loan.tooltip().includes('Loan 1') && !loan.onClick);
      assert(debt.tooltip().includes('Interest 2') && !debt.onClick);
    });
    await test('Pantheon regeneration intervals, live Cyclius and Rigidel descriptions and drag cancel', () => {
      key('3');
      for (const [swaps,hours] of [16,4,1,0].entries()) {
        assert.equal(swapRemaining({ swaps, swapT: 1 },1),hours*3600);
      }
      const gods = temple.godsById.filter(g => g.activeDescFunc);
      assert.equal(gods.length,2);
      for (const god of gods) {
        temple.slotGod(god,0);
        assert(hover('pantheonSlot-0').tooltip().includes(god.activeDescFunc()));
      }
      a.toggleResolution();
      const slot = hover('pantheonSlot-0');
      const id = temple.slot[0];
      a.handleMouse({ type:'down', button:0, x:slot.x+1, y:slot.y+1 });
      a.handleMouse({ type:'drag', button:0, x:71, y:36 });
      assert.equal(state.draggingGodId,id);
      assert(screen.pixels.mask[36*144+71]);
      key('escape');
      assert.equal(state.draggingGodId,-1);
      assert.equal(temple.slot[0],id);
      a.toggleResolution();
    });
    await test('Grimoire reports engine failure chances and casts a clickable Hand of Fate shimmer', () => {
      key('4');
      G.gainBuff('magic adept',120,1);
      spells.magic = spells.magicM = 100;
      const spell = spells.spellsById[1];
      a.renderToBuffer();
      assert(rowOf(region('grimoireSpellBtn-1')).includes(Math.ceil(spells.getFailChance(spell)*100) + '%!'));
      assert(!rowOf(region('grimoireSpellBtn-6')).includes('%!'));
      const count = G.shimmers.length;
      click('grimoireSpellBtn-1');
      assert.equal(G.shimmers.length,count + 1);
      const id = 'shimmer-' + G.shimmers.at(-1).id;
      const hit = region(id);
      assert(hit && hit.x > 0 && hit.y > 0 && hit.x+hit.w <= screen.width && hit.y+hit.h <= screen.height);
      click(id);
      assert(runtime.popups.length);
    });
    await test('Gambler shows immediate feedback and schedules a genuine delayed cast', async () => {
      G.CloseNotes();
      spells.magic = spells.magicM = 100;
      const original = spells.castSpell;
      let delayed = false;
      spells.castSpell = function (spell, options) {
        if (options?.passthrough) delayed = true;
        return original.call(this,spell,options);
      };
      try {
        click('grimoireSpellBtn-6');
        assert(runtime.popups.some(p => /Casting/.test(p.text)));
        assert(!delayed);
        await wait(1150);
        assert(delayed);
      } finally { spells.castSpell = original; }
    });
    await test('Secondary aura spends one highest building and permanent slot III keeps the chosen upgrade', () => {
      G.CloseNotes();
      G.killShimmers();
      G.dragonLevel = 25;
      G.dragonAura = 1;
      G.dragonAura2 = 0;
      const amount = G.Objects.You.amount;
      G.SelectDragonAura(1);
      click('auraPick-2');
      click('promptBtn-0');
      assert.equal(G.dragonAura2,2);
      assert.equal(G.dragonAura,1);
      assert.equal(G.Objects.You.amount,amount-1);
      const upgrade = G.UpgradesById[0];
      upgrade.bought = upgrade.unlocked = 1;
      G.AssignPermanentSlot(2);
      click('permaPick-' + upgrade.id);
      click('promptBtn-0');
      assert.equal(G.permanentUpgrades[2],upgrade.id);
    });

    await test('Engine periodic cheat and lucky checks run in the VM with deterministic inputs', () => {
      G.ClosePrompt();
      G.cookies = G.cookiesEarned * 2;
      // Only force the 1-in-a-million draw. Leave all other engine RNG alone.
      const line = fs.readFileSync(path.join(runtime.paths.srcDir,'main.js'),'utf8')
        .split('\n').findIndex(l => l.includes("Math.random()<1/1000000") && l.includes('Just plain lucky')) + 1;
      assert(line);
      runtime.runCode(`Math._testRandom = Math.random; Math.random = function () {
        return new Error().stack.includes('main.js:${line}:') ? 0 : Math._testRandom();
      }`);
      try {
        G.T = G.fps * 10;
        G.Logic();
      } finally { runtime.runCode('Math.random = Math._testRandom; delete Math._testRandom'); }
      assert(G.HasAchiev('Just plain lucky'), 'lucky');
      assert(G.HasAchiev('Cheated cookies taste awful'), 'cheat');
    });

    await test('Research confirmation supports cancel and purchase, with no stale prompt', () => {
      const u = G.Upgrades['One mind'];
      u.unlocked = 1;
      u.clickFunction();
      assert.equal(runtime.activePrompt.id,'RequiresConfirmation');
      click('promptBtn-1');
      assert(!G.promptOn && !u.bought);
      u.clickFunction();
      click('promptBtn-0');
      assert(!runtime.activePrompt && u.bought);
    });
    await test('Clipped pixel paths and tinting survive a redraw with changing opacity', () => {
      const s = new ScreenBuffer(80,24);
      s.setPixelSize(10,20);
      s.clear(0,0);
      const tile = { data: true, raster: () => ({ width: 1, height: 1, data: [255,0,0,255] }) };
      blitHalfBlock(s, tile, 0,0,{ tint: [0,0,255,1] });
      assert.equal(s.pixels.colors[0], 255);
      blitHalfBlock(s, tile, 0,0,{ alphaScale: 0.5 });
      assert.equal(s.pixels.colors[0], 0x7f007f);
      s.pushClip(10,10,10,5);
      s.pixels.line(s, 0,12,50,12,0x88bbff,true);
      s.popClip();
      assert(!s.pixels.mask[12*80+9] && s.pixels.mask[12*80+10] && !s.pixels.mask[12*80+20]);
      assert(s.renderDiff().includes('\x1bP'));
      assert.equal(s.renderDiff(),'');
    });
    await test('All additional interactive checks leave zero engine errors', () => {
      assert.deepEqual(runtime.errors.map(e => String(e.err)), []);
    });
  } finally {
    a.stop();
  }
};
