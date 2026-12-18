'use strict';

const fs = require('fs');
const path = require('path');
const { writablePath, writeAtomic } = require('./save-file');
const vm = require('vm');
const { locateCookieClicker } = require('./locate');
const { createHeadlessBrowser } = require('./dom-shim');

class CookieClickerRuntime {
  constructor(options = {}) {
    this.options = options;
    this.paths = locateCookieClicker(options.gameDir);
    this.savePath = writablePath(options.savePath || this.paths.defaultSavePath, this.paths.steamSavePath);
    this.saveError = null;
    this.ephemeral = !!options.ephemeral; // true for automated tests
    this.browser = null;
    this.Game = null;
    this.ready = false;
    this.errors = [];
    this.popups = []; // floating click / garden / spell popups for TUI particles
    this.clickParticles = []; // { text, x, y, vx, vy, createdAt }
    this.crumbParticles = []; // { x, y, vx, vy, ch, createdAt }
    this.cookieRestScale = 1;
    this.cookiePoseAt = 0;
    this.lastCookieClickAt = 0;
    this.lastSound = null;
    this.promptSerial = 0;
    this.activePrompt = null; // structured capture of Game.Prompt(...)
    this.langCode = options.lang || null;
  }

  async start() {
    const storagePath = this.ephemeral ? null : this.paths.storagePath;
    this.browser = createHeadlessBrowser({
      srcDir: this.paths.srcDir,
      storagePath,
      onError: (err, src) => {
        if (this.errors.length >= 100) this.errors.shift();
        this.errors.push({ err, src, time: Date.now() });
      },
      onSound: (src, vol) => {
        this.lastSound = { src, vol, time: Date.now() };
      },
    });

    const { window, context, localStorage } = this.browser;

    // Default to EN on first launch unless user explicitly switches language later
    if (this.langCode) {
      localStorage.setItem('CookieClickerLang', this.langCode);
    } else if (!localStorage.getItem('CookieClickerLang')) {
      localStorage.setItem('CookieClickerLang', 'EN');
    }

    // A previous TUI version also kept the bakery in shared storage.json.
    // Never seed a fresh or custom profile from a different save.
    localStorage.removeItem('CookieClickerGame');
    // If a save file exists (and not ephemeral/fresh), seed localStorage before Game.Init loads it
    if (!this.options.fresh && !this.ephemeral && this.savePath && fs.existsSync(this.savePath)) {
      const raw = fs.readFileSync(this.savePath, 'utf8').trim();
      if (raw) localStorage.setItem('CookieClickerGame', raw);
    }

    // Load base64.js and main.js in exact index.html order
    const loadCore = (file) => {
      const fullPath = path.join(this.paths.srcDir, file);
      const code = fs.readFileSync(fullPath, 'utf8');
      vm.runInContext(code, context, { filename: fullPath });
    };

    loadCore('base64.js');
    loadCore('main.js');

    // Trigger window.onload to load loc/EN.js -> Game.Launch() -> Game.Load() -> Game.Init()
    if (typeof window.onload === 'function') {
      window.onload();
    }

    await this._waitForReady();
    this.Game = context.Game;
    this._installHooks();

    // If an explicit initial save string or file was passed (even in ephemeral mode)
    if (this.options.importSaveData) {
      this.importSave(this.options.importSaveData);
    } else if (this.options.importSaveFile) {
      this.importSaveFromFile(this.options.importSaveFile);
    }

    // Wait briefly so any unlocked minigames finish loading their scripts
    await this.waitForMinigames(800);
    this.ready = true;
    return this;
  }

  _waitForReady(timeoutMs = 10000) {
    return new Promise((resolve, reject) => {
      const start = Date.now();
      const check = () => {
        const G = this.browser.context.Game;
        if (
          G &&
          G.ready &&
          G.T >= 3 &&
          G.ObjectsById &&
          Object.keys(G.ObjectsById).length >= 20 &&
          G.UpgradesById &&
          Object.keys(G.UpgradesById).length > 500 &&
          G.AchievementsById &&
          Object.keys(G.AchievementsById).length > 500
        ) {
          resolve();
          return;
        }
        if (Date.now() - start > timeoutMs) {
          reject(new Error('Timed out waiting for Cookie Clicker engine to initialize. Errors: ' + JSON.stringify(this.errors.map(e => String(e.err)))));
          return;
        }
        setTimeout(check, 15);
      };
      check();
    });
  }

  waitForMinigames(timeoutMs = 1500) {
    return new Promise((resolve) => {
      const start = Date.now();
      const check = () => {
        const G = this.Game;
        if (!G || !G.Objects) { resolve(); return; }
        let loading = false;
        for (const k in G.Objects) {
          const obj = G.Objects[k];
          if (obj.minigameUrl && obj.level > 0 && !obj.minigameLoaded) {
            loading = true;
          }
        }
        if (!loading || Date.now() - start > timeoutMs) {
          resolve();
          return;
        }
        setTimeout(check, 20);
      };
      check();
    });
  }

  _installHooks() {
    const Game = this.Game;
    const self = this;

    // 1. Intercept Game.Prompt & Game.ClosePrompt to capture structured metadata cleanly
    const origPrompt = Game.Prompt;
    Game.Prompt = function (content, options, updateFunc, style) {
      let promptId = '';
      if (typeof content === 'string' && content.indexOf('<id ') === 0) {
        promptId = content.substring(4, content.indexOf('>'));
      }
      const clonedOptions = Array.isArray(options)
        ? options.map((o) => (Array.isArray(o) ? o.slice() : o))
        : [];
      const res = origPrompt.call(this, content, options, updateFunc, style);
      self.activePrompt = {
        id: promptId,
        rawContent: content,
        options: clonedOptions,
        style: style || '',
        noClose: !!Game.promptNoClose,
        serial: ++self.promptSerial,
        openedAt: Date.now(),
      };
      return res;
    };

    const origClosePrompt = Game.ClosePrompt;
    Game.ClosePrompt = function () {
      self.activePrompt = null;
      return origClosePrompt.call(this);
    };

    // 2. Intercept Game.Popup so TUI displays authentic rising floating popups
    //    (Golden Cookie / Wrath Cookie / Reindeer / Wrinkler / Grimoire / Garden rewards!)
    const origPopup = Game.Popup;
    Game.Popup = function (text, x, y) {
      self.popups.push({
        text: String(text || ''),
        x: x || 0,
        y: y || 0,
        termX: self._lastClickTermX != null ? self._lastClickTermX : null,
        termY: self._lastClickTermY != null ? self._lastClickTermY : null,
        createdAt: Date.now(),
        ttl: 3800,
      });
      if (self.popups.length > 16) self.popups.shift();
      return origPopup.call(this, text, x, y);
    };

    // 3. Intercept Game.WriteSave so real saves persist cleanly to save.txt as well as localStorage
    const origWriteSave = Game.WriteSave;
    Game.WriteSave = function (type) {
      const result = origWriteSave.call(this, type);
      if (!type && !self.ephemeral && self.savePath) {
        try {
          const exported = self.browser.localStorage.getItem(Game.SaveTo);
          if (!exported) throw new Error('The engine did not produce a save.');
          writeAtomic(self.savePath, exported, self.paths.steamSavePath);
          self.saveError = null;
        } catch (err) {
          self.saveError = err;
          Game.Notify('Save failed', String(err.message), [16, 5], 8);
        }
      }
      return result;
    };

    // 4. Intercept Game.ImportSave / ExportSave / LoadSave so File I/O and Steam imports are effortless
    // Keep native behavior 100% intact!
    // Also override window.location.reload so switching language cleanly switches in-place
    const origChangeLanguage = Game.SetLanguage;
    if (typeof origChangeLanguage === 'function') {
      Game.SetLanguage = function (lang) {
        self.switchLanguage(lang);
      };
    }

    // 5. Hook PlaySound cleanly so authentic Cookie Clicker SFX play at exact Game.volume
    const ctx = this.browser.context;
    const origPlaySound = ctx.PlaySound;
    ctx.PlaySound = function (url, vol, pitchVar) {
      const volume = typeof vol === 'undefined' ? 1 : vol;
      const vSetting = volume < -5 ? Game.volumeMusic : Game.volume;
      const effVol = volume < -5 ? volume + 10 : volume;
      if (vSetting && effVol > 0) {
        const finalVol = Math.pow((effVol * vSetting) / 100, 2);
        self.lastSound = { src: url, vol: finalVol, time: Date.now() };
        if (self.options.onSound) self.options.onSound(url, finalVol);
      }
      if (typeof origPlaySound === 'function') {
        try { origPlaySound.call(this, url, vol, pitchVar); } catch {}
      }
    };

  }

  switchLanguage(lang) {
    if (!lang || !Object.hasOwn(this.browser.context.Langs, lang)) return false;
    const { localStorage, context, document } = this.browser;
    const locFile = path.join(this.paths.srcDir, 'loc', `${lang}.js`);
    if (!fs.existsSync(locFile)) return false;
    try {
      localStorage.setItem('CookieClickerLang', lang);
      const code = fs.readFileSync(locFile, 'utf8');
      vm.runInContext(code, context, { filename: locFile });
      if (typeof context.LocalizeUpgradesAndAchievs === 'function') {
        context.LocalizeUpgradesAndAchievs();
      }
      for (const b of this.Game.ObjectsById) {
        b.dname = context.loc(b.name);
        b.single = context.loc(b.bsingle);
        b.plural = context.loc(b.bplural);
        b.desc = context.loc(context.FindLocStringByPart(b.name + ' quote'));
      }
      this.Game.RefreshStore();
      this.Game.upgradesToRebuild = 1;
      if (this.Game.onMenu) this.Game.UpdateMenu();
      this.Game.ClosePrompt();
      this.Game.Notify('Language changed', `Switched to ${lang}`, [0, 0], 4);
      return true;
    } catch (err) {
      this.errors.push({ err, src: locFile, time: Date.now() });
      return false;
    }
  }

  touchActivity() {
    if (this.Game) {
      this.Game.lastActivity = Date.now();
    }
  }

  updateViewport(cols, rows) {
    if (!this.browser) return;
    this.browser.updateViewportMetrics(cols, rows);
    if (this.Game && typeof this.Game.CalculateBounds === 'function') {
      this.Game.CalculateBounds();
    }
    if (this.Game) {
      this.Game.windowW = this.browser.window.innerWidth;
      this.Game.windowH = this.browser.window.innerHeight;
      if (this.Game.LeftBackground && this.Game.LeftBackground.canvas) {
        this.Game.LeftBackground.canvas.width = Math.floor(this.Game.windowW * 0.30);
        this.Game.LeftBackground.canvas.height = this.Game.windowH;
      }
    }
  }

  exportSave() {
    if (!this.Game) return '';
    return this.Game.WriteSave(1);
  }

  saveNow() {
    if (!this.Game) return false;
    this.Game.WriteSave();
    return !this.saveError;
  }

  saveToFile(filePath) {
    const data = this.exportSave();
    if (!data) return false;
    return writeAtomic(filePath, data, this.paths.steamSavePath);
  }

  importSave(saveString) {
    if (!this.Game || !saveString) return false;
    const trimmed = String(saveString).trim();
    if (!trimmed) return false;
    const ok = this.Game.LoadSave(trimmed, true);
    if (ok) {
      this.Game.ClosePrompt();
      // Run one Logic + CalculateGains tick immediately so unlocked buildings & CpS refresh cleanly
      this.Game.CalculateGains();
      this.Game.Logic();
      this.Game.WriteSave();
    }
    return !!ok;
  }

  importSaveFromFile(filePath) {
    const resolved = path.resolve(filePath);
    if (!fs.existsSync(resolved)) {
      throw new Error(`Save file not found: ${resolved}`);
    }
    const raw = fs.readFileSync(resolved, 'utf8').trim();
    return this.importSave(raw);
  }

  importSteamSave() {
    if (!this.paths.steamSavePath) {
      throw new Error('No Steam save.cki file detected.');
    }
    // Strictly read-only read of Steam save.cki; TUI writes only to its own savePath!
    const raw = fs.readFileSync(this.paths.steamSavePath, 'utf8').trim();
    return this.importSave(raw);
  }

  /**
   * Click the Big Cookie using the exact real Cookie Clicker click function.
   */
  clickCookie(termX = 0, termY = 0) {
    this.touchActivity();
    const G = this.Game;
    const before = G.cookieClicks;
    G.mouseX = termX * 10;
    G.mouseY = termY * 20;
    G.ClickCookie();
    if (G.cookieClicks > before) {
      this.lastCookieClickAt = Date.now();
      if (G.prefs.numbers) {
        const amt = this.browser.context.Beautify(G.computedMouseCps, 1);
        this.clickParticles.push({
          text: '+' + amt,
          x: termX + Math.round((Math.random() - 0.5) * 4),
          y: termY - 1,
          vx: (Math.random() - 0.5) * 0.4,
          vy: -0.75 - Math.random() * 0.35,
          createdAt: Date.now(),
        });
        if (this.clickParticles.length > 24) this.clickParticles.shift();
      }
      if (G.prefs.particles) {
        // Spawn tiny falling golden cookie crumbs from the click point!
        for (let i = 0; i < 4; i++) {
          this.crumbParticles.push({
            x: termX + (Math.random() - 0.5) * 4,
            y: termY + (Math.random() - 0.5) * 2,
            vx: (Math.random() - 0.5) * 1.4,
            vy: -0.9 - Math.random() * 0.8,
            ch: i % 2 === 0 ? 'o' : '*',
            createdAt: Date.now(),
          });
        }
        if (this.crumbParticles.length > 48) this.crumbParticles.splice(0, this.crumbParticles.length - 48);
      }
      return true;
    }
    return false;
  }

  getActiveClickParticles() {
    const now = Date.now();
    this.clickParticles = this.clickParticles.filter((p) => now - p.createdAt < 1050);
    return this.clickParticles;
  }

  getActiveCrumbParticles() {
    const now = Date.now();
    this.crumbParticles = this.crumbParticles.filter((p) => now - p.createdAt < 750);
    return this.crumbParticles;
  }

  stepCookieSpring(hover, held, now = Date.now()) {
    // Extra paints from mouse events must not advance the animation.
    const target = hover ? (held ? 0.98 : 1.04) : 1;
    const dt = Math.max(0, now - this.cookiePoseAt);
    this.cookiePoseAt = now;
    this.cookieRestScale += (target - this.cookieRestScale) * (1 - Math.exp(-dt / 55));
    const elapsed = Math.max(0, now - this.lastCookieClickAt);
    const impulse = this.lastCookieClickAt && elapsed < 420
      ? 0.09 * Math.exp(-elapsed / 90) * Math.cos(elapsed / 42) : 0;
    return this.cookieRestScale - impulse;
  }

  /**
   * Hit a specific wrinkler using Cookie Clicker's exact wrinkler damage/pop logic!
   */
  clickWrinkler(wrinkler, ctrlKey = false, termX = null, termY = null) {
    this.touchActivity();
    const G = this.Game;
    if (!wrinkler || wrinkler.phase <= 0) return false;
    this._lastClickTermX = termX;
    this._lastClickTermY = termY;
    const prevKey17 = G.keys[17];
    if (ctrlKey) G.keys[17] = 1;
    for (const w of G.wrinklers) w.selected = 0;
    wrinkler.selected = 1;
    G.CanClick = 1;
    G.Click = 1;
    G.lastClickedEl = this.browser.document.getElementById('backgroundLeftCanvas');
    const savedT = G.T;
    if (G.T % 5 === 0) G.T = savedT + 1;
    try {
      G.UpdateWrinklers();
    } finally {
      G.T = savedT;
      G.keys[17] = prevKey17;
      this._lastClickTermX = null;
      this._lastClickTermY = null;
    }
    return true;
  }

  clickShimmer(shimmer, termX = null, termY = null) {
    this.touchActivity();
    if (!shimmer) return false;
    this._lastClickTermX = termX;
    this._lastClickTermY = termY;
    try {
      shimmer.pop();
    } finally {
      this._lastClickTermX = null;
      this._lastClickTermY = null;
    }
    return true;
  }

  clickTicker() {
    this.touchActivity();
    const tickerEl = this.browser.document.getElementById('commentsText1');
    if (tickerEl) tickerEl.click();
  }

  clickLump() {
    this.touchActivity();
    if (this.Game && typeof this.Game.clickLump === 'function') {
      this.Game.clickLump();
    }
  }

  fireElementClick(id, eventProps) {
    this.touchActivity();
    const el = this.browser.document.getElementById(id);
    if (!el) return false;
    el.click(eventProps);
    return true;
  }

  runCode(jsCode) {
    this.touchActivity();
    return vm.runInContext(jsCode, this.browser.context);
  }

  getElement(id) {
    return this.browser.document.getElementById(id);
  }

  getActivePopups() {
    const now = Date.now();
    this.popups = this.popups.filter((p) => now - p.createdAt < p.ttl);
    return this.popups;
  }

  destroy(alreadySaved = false) {
    if (!alreadySaved && this.Game && this.ready && !this.ephemeral && !this.Game.OnAscend) {
      try {
        this.Game.WriteSave();
      } catch {
        // ignore save error on exit
      }
    }
    if (this.browser) {
      this.browser.destroy();
    }
  }
}

module.exports = { CookieClickerRuntime };
