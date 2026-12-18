'use strict';

const { writeAtomic } = require('./save-file');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

function decodeHtmlAttr(str) {
  if (!str) return '';
  return str
    .replace(/&#39;/g, "'")
    .replace(/&#34;/g, '"')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&');
}

class ShimCanvasRenderingContext2D {
  constructor(canvas) {
    this.canvas = canvas;
    this.fillStyle = '#000';
    this.strokeStyle = '#000';
    this.lineWidth = 1;
    this.lineCap = 'butt';
    this.lineJoin = 'miter';
    this.miterLimit = 10;
    this.font = '10px sans-serif';
    this.textAlign = 'start';
    this.textBaseline = 'alphabetic';
    this.globalAlpha = 1;
    this.globalCompositeOperation = 'source-over';
    this.shadowBlur = 0;
    this.shadowColor = 'rgba(0,0,0,0)';
    this.shadowOffsetX = 0;
    this.shadowOffsetY = 0;
    this.imageSmoothingEnabled = true;
  }
  save() {}
  restore() {}
  scale() {}
  rotate() {}
  translate() {}
  transform() {}
  setTransform() {}
  resetTransform() {}
  clearRect() { this._image = null; }
  fillRect() {}
  strokeRect() {}
  beginPath() {}
  closePath() {}
  moveTo() {}
  lineTo() {}
  quadraticCurveTo() {}
  bezierCurveTo() {}
  arc() {}
  arcTo() {}
  ellipse() {}
  rect() {}
  fill() {}
  stroke() {}
  clip() {}
  isPointInPath() { return false; }
  fillText() {}
  strokeText() {}
  measureText(text) { return { width: String(text || '').length * 7 }; }
  // Only the clone compositor reads pixels back. Leave other headless
  // canvases allocation-free, including the engine's 30 Hz background.
  drawImage(img, ...args) {
    if (!img?.alt || !/^you(Addons)?\.png/.test(img.alt)) return;
    const src = this.canvas.ownerDocument.spriteAtlas?.loadImage(img.alt.split('?')[0]);
    if (!src) return;
    const [x,y,w,h] = args.length === 8 ? args : [0,0,src.width,src.height];
    this._image = this.createImageData(w,h);
    for (let row = 0; row < h; row++) {
      const p = ((row + y) * src.width + x) * 4;
      this._image.data.set(src.data.subarray(p, p + 4*w), 4*row*w);
    }
  }
  createImageData(w, h) { return { width: w || 1, height: h || 1, data: new Uint8ClampedArray((w || 1) * (h || 1) * 4) }; }
  getImageData(x, y, w, h) {
    if (this._image?.width === w && this._image.height === h) return this._image;
    return this.createImageData(w, h);
  }
  putImageData(image) { this._image = image; }
  createLinearGradient() { return { addColorStop() {} }; }
  createRadialGradient() { return { addColorStop() {} }; }
  createPattern() { return {}; }
  setLineDash() {}
  getLineDash() { return []; }
}

function createNoopCanvasContext(canvas) {
  return new ShimCanvasRenderingContext2D(canvas);
}

class ShimClassList {
  constructor(el) {
    this._el = el;
  }
  _parts() {
    return (this._el._className || '').trim().split(/\s+/).filter(Boolean);
  }
  add(...names) {
    const set = new Set(this._parts());
    for (const n of names) if (n) set.add(n);
    this._el._className = Array.from(set).join(' ');
  }
  remove(...names) {
    const set = new Set(this._parts());
    for (const n of names) set.delete(n);
    this._el._className = Array.from(set).join(' ');
  }
  contains(name) {
    return this._parts().includes(name);
  }
  toggle(name, force) {
    if (force === true) { this.add(name); return true; }
    if (force === false) { this.remove(name); return false; }
    if (this.contains(name)) { this.remove(name); return false; }
    this.add(name); return true;
  }
}

class ShimEvent {
  constructor(type = '') {
    this.type = type;
    this.bubbles = true;
    this.cancelable = true;
    this.defaultPrevented = false;
    this._stopPropagation = false;
    this.target = null;
    this.currentTarget = null;
    this.button = 0;
    this.which = 1;
    this.keyCode = 0;
    this.shiftKey = false;
    this.ctrlKey = false;
    this.altKey = false;
    this.metaKey = false;
    this.clientX = 0;
    this.clientY = 0;
    this.pageX = 0;
    this.pageY = 0;
  }
  initEvent(type, bubbles = true, cancelable = true) {
    this.type = type;
    this.bubbles = !!bubbles;
    this.cancelable = !!cancelable;
  }
  preventDefault() {
    this.defaultPrevented = true;
  }
  stopPropagation() {
    this._stopPropagation = true;
  }
}

class ShimStyle {
  constructor() {
    this.display = '';
    this.visibility = '';
    this.opacity = '';
    this.left = '0px';
    this.top = '0px';
    this.right = '';
    this.bottom = '';
    this.width = '';
    this.height = '';
    this.background = '';
    this.backgroundImage = '';
    this.backgroundPosition = '0px 0px';
    this.transform = '';
    this.color = '';
    this.cssText = '';
  }
  setProperty(name, value) {
    this[name] = value;
  }
  getPropertyValue(name) {
    return this[name] || '';
  }
  removeProperty(name) {
    const old = this[name] || '';
    this[name] = '';
    return old;
  }
}

const VOID_TAGS = new Set([
  'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link',
  'meta', 'param', 'source', 'track', 'wbr',
]);

class ShimElement {
  constructor(tagName, ownerDocument) {
    this.nodeType = 1;
    this.tagName = String(tagName || 'DIV').toUpperCase();
    this.nodeName = this.tagName;
    this.ownerDocument = ownerDocument;
    this._id = '';
    this._className = '';
    this.classList = new ShimClassList(this);
    this.style = new ShimStyle();
    this.attributes = Object.create(null);
    this.dataset = Object.create(null);
    this.children = [];
    this.childNodes = this.children;
    this.parentNode = null;
    this._innerHTML = null;
    this._textContent = '';
    this._listeners = Object.create(null);
    this.value = '';
    this.checked = false;
    this.disabled = false;
    this.type = '';
    this.src = '';
    this.href = '';
    this.width = this.tagName === 'CANVAS' ? 400 : 0;
    this.height = this.tagName === 'CANVAS' ? 400 : 0;
    this._ctx = null;
    this._rect = { left: 0, top: 0, right: 400, bottom: 400, width: 400, height: 400, x: 0, y: 0 };
    this.scrollTop = 0;
    this.scrollLeft = 0;
    this.tabIndex = -1;
  }

  get id() {
    return this._id;
  }
  set id(val) {
    const str = String(val || '');
    if (this._id && this.ownerDocument && this.ownerDocument._idMap.get(this._id) === this) {
      this.ownerDocument._idMap.delete(this._id);
    }
    this._id = str;
    if (str && this.ownerDocument) {
      this.ownerDocument._idMap.set(str, this);
    }
  }

  get className() {
    return this._className;
  }
  set className(val) {
    this._className = String(val || '');
  }

  get offsetWidth() { return this.width || this._rect.width || 400; }
  get offsetHeight() { return this.height || this._rect.height || 300; }
  get clientWidth() { return this.offsetWidth; }
  get clientHeight() { return this.offsetHeight; }
  get scrollWidth() { return this.offsetWidth; }
  get scrollHeight() { return this.offsetHeight; }
  get firstChild() { return this.children[0] || null; }
  get lastChild() { return this.children[this.children.length - 1] || null; }

  get textContent() {
    if (this._textContent) return this._textContent;
    if (this._innerHTML) return this._innerHTML.replace(/<[^>]+>/g, '');
    return '';
  }
  set textContent(val) {
    this._clearChildren();
    this._textContent = String(val == null ? '' : val);
    this._innerHTML = this._textContent;
  }
  get innerText() { return this.textContent; }
  set innerText(val) { this.textContent = val; }

  get outerHTML() {
    if (this.tagName === '#TEXT') return this._textContent || '';
    const tag = this.tagName.toLowerCase();
    let attrs = '';
    for (const k of Object.keys(this.attributes)) {
      const v = String(this.attributes[k]).replace(/"/g, '&quot;');
      attrs += ` ${k}="${v}"`;
    }
    if (this._id && !this.attributes.id) attrs += ` id="${this._id}"`;
    if (this._className && !this.attributes.class) attrs += ` class="${this._className}"`;
    if (VOID_TAGS.has(tag)) return `<${tag}${attrs}>`;
    return `<${tag}${attrs}>${this.innerHTML}</${tag}>`;
  }

  get innerHTML() {
    if (this._innerHTML !== null) return this._innerHTML;
    if (this.children.length > 0) {
      return this.children.map((c) => c.outerHTML).join('');
    }
    return this._textContent || '';
  }
  set innerHTML(val) {
    const html = String(val == null ? '' : val);
    this._clearChildren();
    this._textContent = '';
    this._innerHTML = html;
    if (html && html.includes('<')) {
      parseHtmlIntoElement(this, html, this.ownerDocument);
      this._innerHTML = html;
    }
  }

  _clearChildren() {
    const unregister = (node) => {
      if (node._id && this.ownerDocument && this.ownerDocument._idMap.get(node._id) === node) {
        this.ownerDocument._idMap.delete(node._id);
      }
      if (node.children) {
        for (const ch of node.children) unregister(ch);
      }
    };
    for (const ch of this.children) {
      unregister(ch);
      ch.parentNode = null;
    }
    this.children.length = 0;
  }

  setAttribute(name, value) {
    const lower = String(name).toLowerCase();
    const val = String(value == null ? '' : value);
    this.attributes[lower] = val;
    if (lower === 'id') this.id = val;
    else if (lower === 'class') this.className = val;
    else if (lower === 'value') this.value = val;
    else if (lower === 'src') this.src = val;
    else if (lower === 'href') this.href = val;
    else if (lower === 'type') this.type = val;
    else if (lower === 'style') this.style.cssText = val;
    else if (lower.startsWith('data-')) {
      const key = lower.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      this.dataset[key] = val;
    }
  }

  getAttribute(name) {
    const lower = String(name).toLowerCase();
    if (lower === 'id') return this._id || null;
    if (lower === 'class') return this._className || null;
    return Object.prototype.hasOwnProperty.call(this.attributes, lower) ? this.attributes[lower] : null;
  }

  removeAttribute(name) {
    const lower = String(name).toLowerCase();
    delete this.attributes[lower];
    if (lower === 'id') this.id = '';
  }

  appendChild(child) {
    if (!child) return child;
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    this._innerHTML = null;
    if (child._id && this.ownerDocument) {
      this.ownerDocument._idMap.set(child._id, child);
    }
    if (this.tagName === 'HEAD' && child.tagName === 'SCRIPT' && child.src && this.ownerDocument._onScriptAppend) {
      this.ownerDocument._onScriptAppend(child);
    }
    return child;
  }

  insertBefore(newNode, refNode) {
    if (!newNode) return newNode;
    if (newNode.parentNode) newNode.parentNode.removeChild(newNode);
    newNode.parentNode = this;
    const idx = refNode ? this.children.indexOf(refNode) : -1;
    if (idx >= 0) this.children.splice(idx, 0, newNode);
    else this.children.push(newNode);
    if (newNode._id && this.ownerDocument) {
      this.ownerDocument._idMap.set(newNode._id, newNode);
    }
    return newNode;
  }

  removeChild(child) {
    const idx = this.children.indexOf(child);
    if (idx >= 0) {
      this.children.splice(idx, 1);
      child.parentNode = null;
      this._innerHTML = null;
      if (child._id && this.ownerDocument && this.ownerDocument._idMap.get(child._id) === child) {
        this.ownerDocument._idMap.delete(child._id);
      }
    }
    return child;
  }

  getContext(type) {
    if (type === '2d') {
      if (!this._ctx) this._ctx = createNoopCanvasContext(this);
      return this._ctx;
    }
    return null;
  }

  getBoundingClientRect() {
    const r = this._rect;
    return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height, x: r.left, y: r.top };
  }

  getBounds() {
    const bounds = this.getBoundingClientRect();
    const s = (this.ownerDocument && this.ownerDocument._vmContext && this.ownerDocument._vmContext.Game && this.ownerDocument._vmContext.Game.scale) || 1;
    bounds.x /= s;
    bounds.y /= s;
    bounds.width /= s;
    bounds.height /= s;
    bounds.top /= s;
    bounds.bottom /= s;
    bounds.left /= s;
    bounds.right /= s;
    return bounds;
  }

  addEventListener(type, fn) {
    if (!fn) return;
    if (!this._listeners[type]) this._listeners[type] = [];
    if (!this._listeners[type].includes(fn)) this._listeners[type].push(fn);
  }

  removeEventListener(type, fn) {
    const arr = this._listeners[type];
    if (!arr) return;
    const idx = arr.indexOf(fn);
    if (idx >= 0) arr.splice(idx, 1);
  }

  dispatchEvent(ev) {
    if (!ev) ev = new ShimEvent('');
    if (!ev.target) ev.target = this;
    ev.currentTarget = this;

    // 1. Inline attribute handler (e.g. onclick="...")
    const inlineAttr = this.attributes['on' + ev.type];
    if (inlineAttr && this.ownerDocument && this.ownerDocument._vmContext) {
      try {
        const code = `(function(event){ ${decodeHtmlAttr(inlineAttr)} })`;
        const fn = vm.runInContext(code, this.ownerDocument._vmContext);
        fn.call(this, ev);
      } catch (err) {
        if (this.ownerDocument._onError) this.ownerDocument._onError(err, inlineAttr);
      }
    }

    // 2. Direct property handler
    const propFn = this['on' + ev.type];
    if (typeof propFn === 'function') {
      propFn.call(this, ev);
    }

    // 3. Registered listeners
    const arr = this._listeners[ev.type];
    if (arr && arr.length) {
      for (const fn of arr.slice()) {
        fn.call(this, ev);
      }
    }

    // 4. Bubble
    if (ev.bubbles && !ev._stopPropagation) {
      if (this.parentNode && this.parentNode.dispatchEvent) {
        this.parentNode.dispatchEvent(ev);
      } else if (this.ownerDocument && this.ownerDocument.dispatchEvent) {
        this.ownerDocument.dispatchEvent(ev);
      }
    }
    return !ev.defaultPrevented;
  }

  click(extraEventProps) {
    const ev = new ShimEvent('click');
    if (extraEventProps) Object.assign(ev, extraEventProps);
    return this.dispatchEvent(ev);
  }

  focus() {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
  }
  blur() {
    if (this.ownerDocument && this.ownerDocument.activeElement === this) {
      this.ownerDocument.activeElement = this.ownerDocument.body;
    }
  }
  select() {}
  setSelectionRange() {}
  querySelectorAll() { return []; }
  querySelector() { return null; }
  getElementsByTagName(tag) {
    const upper = String(tag).toUpperCase();
    const out = [];
    const walk = (n) => {
      for (const c of n.children) {
        if (upper === '*' || c.tagName === upper) out.push(c);
        walk(c);
      }
    };
    walk(this);
    return out;
  }
}

/**
 * Fast, quote-aware HTML parser that creates ShimElements and registers every `id`.
 * Properly handles embedded quotes / JS in onclick / onmouseover attributes.
 */
function parseHtmlIntoElement(root, html, doc) {
  const len = html.length;
  let i = 0;
  const stack = [root];

  while (i < len) {
    const lt = html.indexOf('<', i);
    if (lt === -1) break;

    // Comment <!-- ... -->
    if (html.startsWith('<!--', lt)) {
      const end = html.indexOf('-->', lt + 4);
      i = end === -1 ? len : end + 3;
      continue;
    }

    // Doctype / PI
    if (html[lt + 1] === '!' || html[lt + 1] === '?') {
      const gt = html.indexOf('>', lt + 2);
      i = gt === -1 ? len : gt + 1;
      continue;
    }

    // Closing tag </tag>
    if (html[lt + 1] === '/') {
      const gt = html.indexOf('>', lt + 2);
      if (gt === -1) break;
      const closeName = html.slice(lt + 2, gt).trim().toUpperCase();
      for (let s = stack.length - 1; s >= 1; s--) {
        if (stack[s].tagName === closeName) {
          stack.length = s;
          break;
        }
      }
      i = gt + 1;
      continue;
    }

    // Opening tag: scan tag name
    let p = lt + 1;
    while (p < len && /[A-Za-z0-9_-]/.test(html[p])) p++;
    if (p === lt + 1) {
      i = lt + 1;
      continue;
    }
    const tagName = html.slice(lt + 1, p);
    const tagLower = tagName.toLowerCase();

    // Skip <script> bodies inside index.html
    if (tagLower === 'script' || tagLower === 'style') {
      const endTag = `</${tagLower}>`;
      const endIdx = html.toLowerCase().indexOf(endTag, p);
      i = endIdx === -1 ? len : endIdx + endTag.length;
      continue;
    }

    // Parse attributes up to unquoted '>'
    const attrs = [];
    let selfClosing = false;
    while (p < len) {
      while (p < len && /\s/.test(html[p])) p++;
      if (p >= len) break;
      if (html[p] === '>') { p++; break; }
      if (html[p] === '/' && html[p + 1] === '>') { selfClosing = true; p += 2; break; }

      // Attribute name
      const nameStart = p;
      while (p < len && !/[\s=/>]/.test(html[p])) p++;
      const attrName = html.slice(nameStart, p).toLowerCase();
      if (!attrName) { p++; continue; }

      while (p < len && /\s/.test(html[p])) p++;
      let attrVal = '';
      if (html[p] === '=') {
        p++;
        while (p < len && /\s/.test(html[p])) p++;
        if (html[p] === '"' || html[p] === "'") {
          const quote = html[p++];
          const valStart = p;
          while (p < len && html[p] !== quote) p++;
          attrVal = html.slice(valStart, p);
          if (p < len && html[p] === quote) p++;
        } else {
          const valStart = p;
          while (p < len && !/[\s>]/.test(html[p])) p++;
          attrVal = html.slice(valStart, p);
        }
      }
      attrs.push([attrName, attrVal]);
    }

    const parent = stack[stack.length - 1];
    const el = new ShimElement(tagName, doc);
    for (const [k, v] of attrs) {
      el.setAttribute(k, decodeHtmlAttr(v));
    }
    // Preserve raw attribute for inline event handlers cleanly
    for (const [k, v] of attrs) {
      if (k.startsWith('on')) el.attributes[k] = v;
    }
    parent.appendChild(el);

    if (!selfClosing && !VOID_TAGS.has(tagLower)) {
      stack.push(el);
    }

    // For <textarea>, capture initial inner text into `.value`
    if (tagLower === 'textarea' && !selfClosing) {
      const closeTa = html.toLowerCase().indexOf('</textarea>', p);
      if (closeTa !== -1) {
        el.value = decodeHtmlAttr(html.slice(p, closeTa));
        el._textContent = el.value;
        stack.pop();
        p = closeTa + 11;
      }
    }

    i = p;
  }
}

class FileBackedStorage {
  constructor(filePath) {
    this._filePath = filePath;
    this._data = Object.create(null);
    this._load();
  }
  _load() {
    if (!this._filePath) return;
    try {
      if (fs.existsSync(this._filePath)) {
        const parsed = JSON.parse(fs.readFileSync(this._filePath, 'utf8'));
        if (parsed && typeof parsed === 'object') {
          Object.assign(this._data, parsed);
        }
      }
    } catch {
      // start fresh on corrupt storage json
    }
  }
  _persist() {
    if (!this._filePath) return;
    try {
      const { CookieClickerGame, ...settings } = this._data;
      writeAtomic(this._filePath, JSON.stringify(settings, null, 2));
    } catch {
      // ignore write failures in restricted environments
    }
  }
  getItem(key) {
    return Object.prototype.hasOwnProperty.call(this._data, key) ? this._data[key] : null;
  }
  setItem(key, val) {
    this._data[key] = String(val);
    if (key !== 'CookieClickerGame') this._persist();
  }
  removeItem(key) {
    delete this._data[key];
    if (key !== 'CookieClickerGame') this._persist();
  }
  clear() {
    this._data = Object.create(null);
    this._persist();
  }
}

function createHeadlessBrowser({ srcDir, storagePath, onError, onSound, onConsole }) {
  const timers = new Set();
  const intervals = new Set();

  const document = {
    _idMap: new Map(),
    _listeners: Object.create(null),
    _vmContext: null,
    _onScriptAppend: null,
    _onError: onError || null,
    title: 'Cookie Clicker',
    hidden: false,
    visibilityState: 'visible',
    cookie: '',
    hasFocus() { return true; },
    createElement(tag) { return new ShimElement(tag, document); },
    createElementNS(ns, tag) { return new ShimElement(tag, document); },
    createTextNode(txt) {
      const el = new ShimElement('#text', document);
      el._textContent = String(txt || '');
      return el;
    },
    createEvent() { return new ShimEvent(''); },
    getElementById(id) { return document._idMap.get(String(id)) || null; },
    getElementsByTagName(tag) { return document.documentElement.getElementsByTagName(tag); },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    addEventListener(type, fn) {
      if (!document._listeners[type]) document._listeners[type] = [];
      if (!document._listeners[type].includes(fn)) document._listeners[type].push(fn);
    },
    removeEventListener(type, fn) {
      const arr = document._listeners[type];
      if (!arr) return;
      const idx = arr.indexOf(fn);
      if (idx >= 0) arr.splice(idx, 1);
    },
    dispatchEvent(ev) {
      const arr = document._listeners[ev.type];
      if (arr) for (const fn of arr.slice()) fn.call(document, ev);
      return !ev.defaultPrevented;
    },
  };

  document.documentElement = new ShimElement('html', document);
  document.head = new ShimElement('head', document);
  document.body = new ShimElement('body', document);
  document.documentElement.appendChild(document.head);
  document.documentElement.appendChild(document.body);
  document.activeElement = document.body;

  // Populate initial DOM tree directly from Cookie Clicker's index.html
  const indexHtml = fs.readFileSync(path.join(srcDir, 'index.html'), 'utf8');
  const bodyMatch = indexHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
  if (bodyMatch) {
    parseHtmlIntoElement(document.body, bodyMatch[1], document);
  }

  // Reasonable default element bounds so Cookie Clicker math (cookie center, wrinklers, shimmers) works
  const updateViewportMetrics = (cols = 120, rows = 36) => {
    const winW = Math.max(300, cols * 10);
    const winH = Math.max(200, rows * 20);
    window.innerWidth = winW;
    window.innerHeight = winH;
    const leftW = Math.floor(winW * 0.30);
    const rightW = Math.floor(winW * 0.28);
    const midW = winW - leftW - rightW;

    const setRect = (id, x, y, w, h) => {
      const el = document.getElementById(id);
      if (!el) return;
      el._rect = { left: x, top: y, right: x + w, bottom: y + h, width: w, height: h, x, y };
      if (el.tagName === 'CANVAS') { el.width = w; el.height = h; }
    };
    setRect('wrapper', 0, 0, winW, winH);
    setRect('game', 0, 0, winW, winH);
    setRect('sectionLeft', 0, 0, leftW, winH);
    setRect('backgroundLeftCanvas', 0, 0, leftW, winH);
    setRect('backgroundCanvas', 0, 0, winW, winH);
    setRect('bigCookie', Math.floor(leftW * 0.2), Math.floor(winH * 0.28), Math.floor(leftW * 0.6), Math.floor(leftW * 0.6));
    setRect('sectionMiddle', leftW, 0, midW, winH);
    setRect('centerArea', leftW, 96, midW, winH - 96);
    setRect('sectionRight', leftW + midW, 0, rightW, winH);
    setRect('store', leftW + midW, 0, rightW, winH);
  };

  class ShimImage {
    constructor() {
      this._src = '';
      this.width = 64;
      this.height = 64;
      this.complete = true;
      this.onload = null;
      this.onerror = null;
    }
    get src() { return this._src; }
    set src(val) {
      this._src = String(val || '');
      const t = setTimeout(() => {
        timers.delete(t);
        if (typeof this.onload === 'function') this.onload({ target: this });
      }, 0);
      timers.add(t);
    }
  }

  class ShimAudio {
    constructor(src) {
      this.src = src || '';
      this.volume = 1;
      this.currentTime = 0;
      this.paused = true;
    }
    play() {
      this.paused = false;
      if (onSound) onSound(this.src, this.volume);
      return Promise.resolve();
    }
    pause() { this.paused = true; }
    load() {}
    cloneNode() { return new ShimAudio(this.src); }
  }

  class ShimXMLHttpRequest {
    constructor() {
      this.readyState = 0;
      this.status = 0;
      this.responseText = '';
      this.onreadystatechange = null;
    }
    open() {}
    setRequestHeader() {}
    overrideMimeType() {}
    send() {}
  }

  const localStorage = new FileBackedStorage(storagePath);

  const windowListeners = Object.create(null);
  const window = {
    document,
    localStorage,
    // seedrandom otherwise walks the entire shim window each time it reseeds.
    crypto: { getRandomValues: require('node:crypto').randomFillSync },
    innerWidth: 1200,
    innerHeight: 720,
    devicePixelRatio: 1,
    location: {
      protocol: 'file:',
      host: 'localhost',
      hostname: 'localhost',
      pathname: '/cookie-clicker-tui/',
      href: 'file:///cookie-clicker-tui/index.html',
      search: '',
      hash: '',
      reload() {},
    },
    navigator: {
      userAgent: 'CookieClickerTUI/1.0 Node',
      language: 'en-US',
      platform: process.platform,
    },
    screen: { width: 1920, height: 1080 },
    event: null,
    onbeforeunload: null,
    onload: null,
    Element: ShimElement,
    HTMLElement: ShimElement,
    HTMLCanvasElement: ShimElement,
    CanvasRenderingContext2D: ShimCanvasRenderingContext2D,
    Node: ShimElement,
    Event: ShimEvent,
    MouseEvent: ShimEvent,
    Blob: globalThis.Blob,
    URL: globalThis.URL,
    Image: ShimImage,
    Audio: ShimAudio,
    XMLHttpRequest: ShimXMLHttpRequest,
    AudioContext: undefined,
    webkitAudioContext: undefined,
    getComputedStyle(el) {
      return (el && el.style) || new ShimStyle();
    },
    getSelection() {
      return { removeAllRanges() {}, addRange() {}, toString() { return ''; } };
    },
    open() {},
    close() {},
    alert() {},
    confirm() { return true; },
    prompt() { return ''; },
    addEventListener(type, fn) {
      if (!windowListeners[type]) windowListeners[type] = [];
      if (!windowListeners[type].includes(fn)) windowListeners[type].push(fn);
    },
    removeEventListener(type, fn) {
      const arr = windowListeners[type];
      if (!arr) return;
      const idx = arr.indexOf(fn);
      if (idx >= 0) arr.splice(idx, 1);
    },
    dispatchEvent(ev) {
      const arr = windowListeners[ev.type];
      if (arr) for (const fn of arr.slice()) fn.call(window, ev);
      return !ev.defaultPrevented;
    },
    setTimeout(fn, ms, ...args) {
      const t = setTimeout(() => {
        timers.delete(t);
        if (typeof fn === 'function') fn(...args);
        else if (typeof fn === 'string') vm.runInContext(fn, context);
      }, ms);
      timers.add(t);
      return t;
    },
    clearTimeout(t) {
      timers.delete(t);
      clearTimeout(t);
    },
    setInterval(fn, ms, ...args) {
      const iv = setInterval(() => {
        if (typeof fn === 'function') fn(...args);
        else if (typeof fn === 'string') vm.runInContext(fn, context);
      }, ms);
      intervals.add(iv);
      return iv;
    },
    clearInterval(iv) {
      intervals.delete(iv);
      clearInterval(iv);
    },
    requestAnimationFrame(fn) {
      return window.setTimeout(() => fn(Date.now()), 33);
    },
    cancelAnimationFrame(id) {
      window.clearTimeout(id);
    },
    console: {
      log: (...a) => { if (onConsole) onConsole('log', a); },
      warn: (...a) => { if (onConsole) onConsole('warn', a); },
      error: (...a) => { if (onConsole) onConsole('error', a); },
      info: (...a) => { if (onConsole) onConsole('info', a); },
      debug: () => {},
    },
    performance: { now: () => Date.now() },
    btoa: (str) => Buffer.from(String(str), 'binary').toString('base64'),
    atob: (str) => Buffer.from(String(str), 'base64').toString('binary'),
    VERSION: 2.053,
    BETA: 0,
    App: 0,
  };

  window.window = window;
  window.self = window;
  window.top = window;
  window.parent = window;
  window.frames = window;
  window.globalThis = window;

  const context = vm.createContext(window);
  document._vmContext = context;
  updateViewportMetrics(120, 36);

  // Script loader: intercepts `<script src="loc/EN.js">` and `<script src="minigameGarden.js">`
  document._onScriptAppend = (scriptEl) => {
    const rawSrc = scriptEl.src || '';
    const cleanRel = rawSrc.split('?')[0].split('#')[0].replace(/^\/+/, '');
    const fullPath = path.resolve(srcDir, cleanRel);
    const t = setTimeout(() => {
      timers.delete(t);
      try {
        if (!fs.existsSync(fullPath)) {
          if (typeof scriptEl.onerror === 'function') scriptEl.onerror(new Error('Not found: ' + fullPath));
          return;
        }
        const code = fs.readFileSync(fullPath, 'utf8');
        vm.runInContext(code, context, { filename: fullPath });
        if (typeof scriptEl.onload === 'function') scriptEl.onload();
      } catch (err) {
        if (onError) onError(err, fullPath);
        if (typeof scriptEl.onerror === 'function') scriptEl.onerror(err);
      }
    }, 0);
    timers.add(t);
  };

  const destroy = () => {
    for (const t of timers) clearTimeout(t);
    timers.clear();
    for (const iv of intervals) clearInterval(iv);
    intervals.clear();
  };

  return {
    window,
    document,
    context,
    localStorage,
    ShimEvent,
    updateViewportMetrics,
    destroy,
  };
}

module.exports = {
  createHeadlessBrowser,
  ShimElement,
  ShimEvent,
  decodeHtmlAttr,
};
