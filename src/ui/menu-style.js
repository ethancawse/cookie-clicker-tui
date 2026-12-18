'use strict';

const { THEME, ATTR_BOLD, lerpColor: mix, stringDisplayWidth: width, truncateText } = require('../tui/screen');

const MENU = {
  base: 0x17110e, row: 0x1e1611, hover: 0x372519, well: 0x0e0b09, rule: 0x80532d,
  ink: 0xf6ead3, muted: 0xc4af96, gold: 0xffda88, green: 0xacf08d, red: 0xff957c,
};

function over(state, x, y, w, h = 1) {
  const m = state.mouse;
  return m.x >= x && m.x < x+w && m.y >= y && m.y < y+h;
}

// Draw original woodgrain, brass edges and fittings at the terminal's pixel
// dimensions. Each reusable background is independent of the text on it.
const textures = new Map();
function surface(screen, x, y, w, h, key, paint) {
  if (!screen.pixels || w < 1 || h < 1) return;
  const id = [key,w,h].join('/');
  if (!textures.has(id)) {
    if (textures.size >= 192) textures.clear();
    textures.set(id, { raster(cw, ch) {
      const width = w*cw, height = h*ch;
      const data = new Uint8Array(width*height*4);
      for (let j = 0, p = 0; j < height; j++) for (let i = 0; i < width; i++) {
        const color = paint(i,j,width,height);
        data[p++] = color >> 16;
        data[p++] = color >> 8;
        data[p++] = color;
        data[p++] = 255;
      }
      return { width, height, data };
    } });
  }
  screen.pixels.blit(screen, textures.get(id), x, y, { keepText: false });
}

// A centered caption with an optical baseline, including fractional rows.
function caption(screen,x,y,w,text,fg,scale=1,opacity=1) {
  const p = screen.pixels;
  const room = p && scale<1 ? Math.floor(w*p.cw/Math.round(p.cw*scale)) : w;
  const t = truncateText(text,room), n = width(t);
  if (p && n === t.length && scale !== 1) {
    const size = n * Math.round(p.cw*scale) / p.cw;
    const top = y + (1 - Math.round(p.ch*scale)/p.ch) / 2;
    if (size <= w && p.label(screen,t,x+(w-size)/2,top,fg,opacity,scale)) return;
  }
  screen.drawOverlayText(x+(w-Math.min(n,w))/2,y,t,fg,w,opacity);
}

// Fixed grain and specular highlights, so moving the pointer never
// changes the texture underneath the highlight.
function grain(i,j) {
  const t = j*1.67 + 0.8*Math.sin(i*0.08+j*0.57);
  return Math.sin(t)*0.047 + Math.cos(t*2.4+i*0.08)*0.03 + Math.sin(19*i+97*j)*0.021;
}

function bevel(i,j,w,h,base,rim) {
  const u = Math.min(i,w-i-1), v = Math.min(j,h-j-1);
  const d = Math.min(u,v,u+v-3);
  const top = Math.min(i,j) < Math.min(w-i-1,h-j-1);
  if (d <= 0) return 0x100905;
  if (d === 1) return mix(rim,top?0xffecac:0x0a0604,top?0.25:0.45);
  if (d === 2) return mix(base,top?rim:0x0b0502,0.66);
  if (d === 3) return mix(base,top?rim:0x090602,0.34);
  const light = 0.35 + 0.14*Math.sin(i/w*Math.PI) - 0.27*j/h + grain(i,j);
  return mix(mix(base,0x070402,0.48),rim,light);
}

function plaque(screen,x,y,w,h,bg,rim,meter=null) {
  if (!screen.pixels) return;
  const fill = meter == null ? -1 : Math.round(Math.max(0,w*screen.pixels.cw-12)*meter);
  surface(screen,x,y,w,h,'plaque/'+bg+'/'+rim+'/'+fill,(i,j,ww,hh) => {
    const depth = hh-1-j;
    if (fill >= 0 && i >= 5 && i < ww-5 && depth >= 4 && depth <= 11) {
      if (depth === 4 || i === 5 || i === ww-6) return 0x8d6d48;
      if (depth === 11 || depth === 5) return 0x09070a;
      if (i-6 >= fill) return mix(0x0b1324,0x263950,(depth-6)/4);
      if (i-6 === fill-1) return 0xf1ffff;
      return [0x1279cd,0x25aded,0x68d9fc,0xd5ffff,0x5cbdff][depth-6];
    }
    if (hh > 30) {
      const u = Math.min(i,ww-1-i)-6, v = Math.min(j,depth)-6;
      const d = Math.hypot(u,v);
      if (d < 2.3) return d > 1.65 ? 0x281308 : mix(0xffdb93,0x6e401b,(v+1)/2);
    }
    return bevel(i,j,ww,hh,bg,rim);
  });
}

// Inlaid panels for the news, reward cards and some menu surfaces.
function panel(screen,x,y,w,h,base,rim) {
  surface(screen,x,y,w,h,'panel/'+base+'/'+rim,(i,j,ww,hh) => {
    const dx = Math.min(i,ww-1-i), dy = Math.min(j,hh-1-j);
    const d = Math.min(dx,dy);
    if (!d) return 0x0d0704;
    if (d === 1) return mix(rim,0xffe5a5,j<hh/2?0.28:0.03);
    if (d === 2 || d === 4) return mix(rim,0x130a04,0.72);
    if (dx+dy <= 12 && Math.abs(dx-dy) <= 1) return rim;
    const light = Math.sin(Math.PI*i/ww)*Math.sin(Math.PI*j/hh);
    return mix(base,0x090604,0.60-0.53*light+grain(i,j)*0.6);
  });
}

function crate(screen,x,y,w,h,base,rim) {
  if (!screen.pixels) return screen.drawBox(x,y,w,h,{fg:rim,bg:base});
  surface(screen,x,y,w,h,'crate/'+base+'/'+rim,(i,j,ww,hh) => {
    const u = Math.min(i,ww-1-i), v = Math.min(j,hh-1-j);
    const edge = Math.min(u,v);
    if (edge < 5) return bevel(i,j,ww,hh,base,rim);
    if (edge === 5) return 0x130b06;
    if (u+v < 17) return u+v === 16 ? mix(rim,0xffebb8,0.2) : mix(rim,base,0.29);
    const dx = (i-ww/2)/ww, dy = (j-hh/2)/hh;
    const beam = Math.sin(Math.atan2(dy,dx)*16)*0.024;
    const l = 0.50 - Math.hypot(dx,dy)*1.07 + beam + grain(i,j)*0.25;
    return mix(base,rim,l);
  });
}

function divider(screen,x,y,w) {
  if (!screen.pixels) return screen.drawWoodBarH(x,y,w);
  surface(screen,x,y,w,1,'divider',wood);
}

// A recessed setting makes the earliest, very small growth stages legible.
function socket(screen,x,y,color) {
  surface(screen,x,y,3,1,'socket/'+color,(i,j,w,h) => {
    const u = (i+0.5-w/2)/(w/2), v = (j+0.5-h/2)/(h/2);
    const d = Math.hypot(u*1.25,v);
    if (d > 1) return bevel(i+w,j,4*w,h,0x241911,0x9b7549);
    if (d > 0.83) return mix(0x765336,0xf5cb80,(v+1)*0.5);
    const halo = (1-d)*(1-d)*0.68;
    return mix(0x100c0b,color,halo);
  });
}

function wood(i,j,w,h) {
  const d = Math.min(j,h-j-1);
  const light = 1 - Math.abs(2*i/w - 1);
  if (d === 0) return 0x170c06;
  if (d === 1 || d === 4) return mix(0x865127,0xffce74, light * (d === 1 ? 1 : 0.45));
  if (d < 4) return j < h/2 ? 0x653b1d : 0x361d0e;
  const grain = Math.sin(j*2.8 + Math.sin(i*0.03 + j*0.13)*0.9) * 0.05 +
    Math.sin(j*0.9 + Math.sin(i*0.06)) * 0.05;
  return mix(0x251309,0x84532a,0.12 + light*0.42 + grain + 0.12*Math.sin(j/h * Math.PI));
}

function button(screen, state, x, y, w, label, opts = {}) {
  const hover = over(state,x,y,w) && !opts.disabled;
  const top = opts.disabled ? 0x271f1a : opts.danger ? 0x632f24 : opts.bg ??
    (opts.active ? 0x875527 : opts.primary ? 0x375532 : 0x483323);
  const bg = hover ? mix(top,0xe2ab60,0.22) : top;
  const fg = opts.disabled ? 0x857564 : hover ? 0xffffff :
    opts.fg ?? (opts.active ? 0xffe2a3 : MENU.ink);
  screen.drawButton(x,y,w,label,{ z:18, ...opts, fg, bg, hover });
  if (w < 1 || !screen.pixels) return;
  const rim = opts.active || hover ? 0xe8b85d : opts.disabled ? 0x392e24 : mix(bg,0xe0ac69,0.35);
  plaque(screen,x,y,w,1,bg,rim);
  const t = truncateText(label,w);
  const offset = opts.align === 'left' ? Math.min(1,w-width(t)) : (w-width(t))/2;
  if (w===width(t)) caption(screen,x,y,w,t,fg,0.87);
  else screen.drawOverlayText(x+offset,y,t,fg);
}

function banner(screen, state, rect, title, closeId, close, z = 18) {
  const { x,y,w } = rect;
  const t = truncateText(title, Math.max(4,w-9));
  screen.fillRect(x,y,w,2,' ',MENU.gold,0x472919);
  screen.drawHLine(x,y+1,w,MENU.rule,0x27180e,'▀');
  screen.drawCentered(x+4,y,w-8,t,MENU.gold,0x472919,ATTR_BOLD);
  if (screen.pixels) {
    surface(screen,x,y,w,2,'header',wood);
    const scale = width(t)*1.42 <= w-9 ? 1.4 : 1;
    caption(screen,x+4,y+0.5,w-8,t,0xffedc1,scale);
  }
  if (close) {
    const hot = over(state,x+w-4,y,4,2);
    if (screen.pixels) {
      screen.pixels.plate(screen, x+w-4,y+0.5,3,hot?0x8a3020:0x250f06,0.88);
      screen.drawOverlayText(x+w-3,y+0.5,'x',hot?0xffffff:MENU.gold);
    } else screen.drawText(x+w-4,y,'[x]',hot?THEME.textBright:MENU.red,0x361b11,ATTR_BOLD);
    screen.hits.add({x:x+w-4,y,w:4,h:2,id:closeId,z,onClick:close});
  }
}

function dialog(screen,state,x,y,w,h,title,closeId,close,z=101) {
  screen.drawBox(x,y,w,h,{fg:MENU.rule,bg:THEME.bgModal,double:true});
  banner(screen,state,{x,y,w},title,closeId,close,z);
}

function section(screen,x,y,w,title) {
  screen.fillRect(x,y,w,1,' ',MENU.gold,0x2d1d13);
  screen.drawHLine(x+1,y,w-2,MENU.rule,0x2d1d13);
  screen.drawCentered(x+1,y,w-2,' '+title+' ',MENU.gold,0x2d1d13,ATTR_BOLD);
  if (!screen.pixels) return;
  const t = truncateText(title,w-4);
  const gap = width(t) + 2;
  surface(screen,x,y,w,1,'section/'+gap,(i,j,ww,hh) => {
    const distance = Math.abs(i-ww/2) - gap*ww/w/2;
    const edge = Math.min(i,ww-i-1);
    const mid = Math.abs(j - Math.floor(hh/2));
    if (distance > 0 && mid === 0) return mix(0x57351d,0xc69148,Math.min(1,edge/40));
    if (Math.abs(distance) + mid < 3.5) return 0xd3a359;
    return mix(0x1b120d,0x442916, Math.sin(i/ww*Math.PI)*0.64);
  });
  screen.drawOverlayText(x+(w-width(t))/2,y,t,MENU.gold);
}

// Fit every choice. Use the shorter labels as a set when space is tight.
function tabs(screen,state,x,y,w,choices,current,prefix,select) {
  const compact = choices.reduce((a,b) => a+width(b.label)+1,0) > w;
  const labels = choices.map(c => compact ? c.short || c.label : c.label);
  let left = x;
  let spare = w - labels.reduce((a,b) => a+width(b),0);
  choices.forEach((c,i) => {
    const pad = Math.floor(spare/(choices.length-i));
    const n = width(labels[i])+pad;
    button(screen,state,left,y,n,labels[i],{ id:prefix+c.id,active:current===c.id,onClick:()=>select(c.id) });
    spare -= pad;
    left += n;
  });
}

function switchRow(screen,state,x,y,w,label,on,id,onClick) {
  const hot = over(state,x,y,w);
  const bg = hot ? MENU.hover : y%2 ? MENU.row : MENU.base;
  screen.fillRect(x,y,w,1,' ',MENU.ink,bg);
  screen.drawText(x+1,y,label,hot?0xffffff:MENU.ink,bg,hot?ATTR_BOLD:0,w-11);
  screen.drawRight(x+w-9,y,3,on?'ON':'OFF',on?MENU.green:MENU.muted,bg,ATTR_BOLD);
  const tx = x+w-5;
  screen.drawText(tx,y,on?'[ +]':'[- ]',on?MENU.green:MENU.muted,bg,ATTR_BOLD);
  surface(screen,tx,y,4,1,'switch/'+bg+'/'+on,(i,j,ww,hh) => {
    const r = Math.min(ww/4,hh*0.4);
    const v = j-(hh-1)/2;
    const d = Math.hypot(Math.max(0,Math.abs(i-ww/2)-(ww/2-r-1)),v);
    if (d > r) return bg;
    if (d > r-1) return on?0xabc584:0x7e6347;
    const dx = i-(on ? ww-r-1 : r+1);
    if (Math.hypot(dx,v) < r-2) return mix(0xffedbf,0xb37c42,j/hh);
    return mix(on?0x235324:0x1c130f,on?0x60a941:0x533e32,j/hh);
  });
  screen.hits.add({x,y,w,h:1,id,z:17,onClick});
  return hot;
}

function volumeRow(screen,state,x,y,w,music) {
  const G = state.runtime.Game;
  const value = Math.round(music ? G.volumeMusic : G.volume);
  const id = music ? 'volMusic' : 'vol';
  const set = v => {
    v = Math.max(0,Math.min(100,Math.round(v)));
    if (music) { G.setVolumeMusic(v); state.app._syncMusic(true); }
    else G.setVolume(v);
  };
  const label = music ? 'Music' : 'Sound';
  const bg = MENU.base;
  screen.drawText(x+1,y,label,MENU.ink,bg,ATTR_BOLD);
  screen.drawRight(x+w-5,y,4,value+'%',MENU.gold,bg,ATTR_BOLD);
  const start = x+10, length = w-19;
  button(screen,state,start-3,y,3,'-',{id:id+'Down',onClick:()=>set(value-10)});
  button(screen,state,start+length,y,3,'+',{id:id+'Up',onClick:()=>set(value+10)});
  const fill = music ? 0x72bcab : 0xeca746;
  screen.drawProgressBar(start,y,length,value/100,fill,0x43301e);
  surface(screen,start,y,length,1,'volume/'+fill+'/'+value,(i,j,ww,hh) => {
    const r = Math.min(hh*0.35,ww/5);
    const center = r+(ww-2*r-1)*value/100;
    const v = j-(hh-1)/2, d = Math.hypot(i-center,v);
    if (d <= r) return d > r-1 ? 0x684321 : mix(0xfff4d4,0xd49b48,j/hh);
    if (Math.abs(v) > hh*0.16) return bg;
    return i<center ? fill : 0x533a23;
  });
  const point = e => set((e.x-start)*100/Math.max(1,length-1));
  screen.hits.add({x:start,y,w:length,h:1,z:18,id:id+'Slider',onClick:point,onSlide:point,
    onWheel:dir=>set(value-dir*5)});
}

module.exports = { MENU, over, button, banner, dialog, section, tabs, switchRow, volumeRow,
  caption, plaque, panel, crate, divider, socket };
