'use strict';

const { CookieClickerRuntime } = require('./engine/runtime');
const { ScreenBuffer, THEME } = require('./tui/screen');
const { SpriteAtlas } = require('./tui/sprites');
const { SoundEngine } = require('./tui/audio');
const { TerminalInput } = require('./tui/input');
const { readFromClipboard } = require('./tui/clipboard');
const { renderLeftPanel } = require('./ui/left-panel');
const { renderMiddlePanel } = require('./ui/middle-panel');
const { renderRightPanel } = require('./ui/right-panel');
const { renderDragGhost } = require('./ui/minigames/pantheon');
const { renderMinigame } = require('./ui/minigames');
const { renderAscensionScreen } = require('./ui/ascension');
const {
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
  syncGiftRedeemValidation,
  triggerGiftSendWrap,
} = require('./ui/overlays');

class CookieClickerTUI {
  constructor(options = {}) {
    this.options = options;
    const audioEnabled = !options.headless && !options.noAudio;
    this.sound = null;
    this.runtime = new CookieClickerRuntime({
      ...options,
      onSound: (url, vol) => {
        if (this.sound) this.sound.playSfx(url, vol);
      },
    });
    this.sprites = new SpriteAtlas(this.runtime.paths.srcDir);
    if (audioEnabled) {
      this.sound = new SoundEngine(this.runtime.paths.srcDir, true);
    }
    this.screen = new ScreenBuffer(options.cols || process.stdout.columns || 120, options.rows || process.stdout.rows || 36);
    this.terminalGraphics = { sixel: options.highRes === true, width: 10, height: 20 };
    this.input = options.headless ? null : new TerminalInput(process.stdin, process.stdout);
    this.renderTimer = null;
    this.running = false;
    this._cleanedUp = false;
    this._musicTick = 0;

    this.state = {
      runtime: this.runtime,
      sprites: this.sprites,
      app: this,
      mouse: { x: -1, y: -1, down: false, dragX: 0, dragY: 0 },
      scroll: {
        upgrades: 0,
        switches: 0,
        tech: 0,
        vault: 0,
        buildings: 0,
        centerBuildings: 0,
        options: 0,
        stats: 0,
        info: 0,
        gardenSeeds: 0,
        market: 0,
        pantheon: 0,
        grimoire: 0,
        ascendList: 0,
        choiceSel: 0,
        jukebox: 0,
        sesame: 0,
      },
      openMinigame: null,
      minigameExpanded: false,
      upgradesExpanded: false,
      switchesExpanded: false,
      vaultExpanded: false,
      compactStore: false,
      statsTab: 'overview',
      statsUpgFilter: 'owned',
      statsAchFilter: 'all',
      selectedStockId: 0,
      marketChartMode: 'bars',
      selectedGodId: -1,
      draggingGodId: -1,
      _dragCandidate: null,
      ascendView: 'map',
      ascendListFilter: 'available',
      ascendCam: { x: 0, y: 0, zoom: 1 },
      promptInput: {
        key: '',
        value: '',
        cursor: 0,
        editable: false,
        scroll: 0,
        error: '',
        field: 0,
        amount: '',
        message: '',
        boxIdx: 0,
      },
      customModal: null,
      showHelp: false,
      showSesame: false,
      sesameTab: 'general',
      jukeboxTrackIdx: 0,
      jukeboxPaused: false,
      _infoCache: null,
    };
  }

  async start() {
    await this.runtime.start();
    this.runtime.browser.document.spriteAtlas = this.sprites;
    this.state.highRes = this.options.highRes ?? (this.runtime.browser.localStorage.getItem('tuiResolution') !== 'low');
    this.updateGraphics();
    if (this.options.importSteam && this.runtime.paths.steamSavePath) {
      this.runtime.importSteamSave();
      await this.runtime.waitForMinigames(1500);
    }
    this.runtime.updateViewport(this.screen.width, this.screen.height);

    if (!this.options.headless && this.input) {
      if (this.sound) this.sound.start();
      this._bindSignals();
      this._bindInput();
      this.input.start();
      this.running = true;
      this._syncMusic(true);
      this.renderFrame();
      this.renderTimer = setInterval(() => {
        if (!this.running) return;
        this._syncMusic();
        this.renderFrame();
      }, 50); // smooth 20 FPS synchronized diff rendering
    }
    return this;
  }

  _syncMusic(force = false) {
    if (!this.sound) return;
    if (!force && ++this._musicTick % 5 !== 0) return;
    const G = this.runtime.Game;
    if (!G || !G.prefs.bgMusic || !G.volumeMusic || this.state.jukeboxPaused) {
      this.sound.updateMusic(null, 0);
      return;
    }
    const tracks = ['click.mp3', 'preclick.mp3', 'grandmapocalypse.mp3', 'ascend.mp3'];
    let track;
    if (G.jukebox && !G.jukebox.trackAuto) {
      track = tracks[this.state.jukeboxTrackIdx % tracks.length] || 'click.mp3';
    } else {
      track = G.OnAscend
        ? 'ascend.mp3'
        : G.elderWrath >= 2
        ? 'grandmapocalypse.mp3'
        : 'click.mp3';
    }
    const vol = Math.pow((G.volumeMusic || 50) / 100, 2) * 0.65;
    this.state.jukeboxTrackIdx = tracks.indexOf(track);
    this.sound.updateMusic(track, vol, G.jukebox?.trackLooped !== false);
  }

  _bindSignals() {
    const exitClean = () => {
      this.stop();
      process.exit(0);
    };
    process.on('SIGINT', exitClean);
    process.on('SIGTERM', exitClean);
    process.on('uncaughtException', (err) => {
      this.stop();
      console.error('Cookie Clicker TUI fatal error:', err);
      process.exit(1);
    });
  }

  updateGraphics() {
    const { sixel, width, height } = this.terminalGraphics;
    if (this.state.highRes && sixel && this.screen.width * this.screen.height * width * height <= 12000000) {
      this.screen.setPixelSize(width, height);
    } else {
      this.screen.setPixelSize();
    }
  }

  toggleResolution() {
    this.state.highRes = !this.state.highRes;
    this.runtime.browser.localStorage.setItem('tuiResolution', this.state.highRes ? 'high' : 'low');
    this.updateGraphics();
  }

  _bindInput() {
    this.input.on('graphics', report => {
      if (this.options.highRes === true) report.sixel = true;
      Object.assign(this.terminalGraphics, report);
      this.updateGraphics();
    });
    this.input.on('resize', ({ cols, rows }) => {
      this.screen.setPixelSize();
      this.screen.resize(cols, rows);
      this.updateGraphics();
      this.runtime.updateViewport(cols, rows);
      this.renderFrame();
    });

    this.input.on('mouse', (ev) => this.handleMouse(ev));
    this.input.on('key', (ev) => this.handleKey(ev));
    this.input.on('paste', (text) => this.handlePaste(text));
  }

  computeLayout() {
    const w = this.screen.width;
    const h = this.screen.height;
    const beamW = w >= 90 ? 2 : 1;
    const leftW = Math.max(24, Math.min(58, Math.floor(w * 0.30)));
    const rightW = Math.max(25, Math.min(54, Math.floor(w * 0.28)));
    const midW = Math.max(24, w - leftW - rightW - beamW * 2);
    return {
      beamW,
      left: { x: 0, y: 0, w: leftW, h },
      beam1X: leftW,
      mid: { x: leftW + beamW, y: 0, w: midW, h },
      beam2X: leftW + beamW + midW,
      right: { x: leftW + beamW * 2 + midW, y: 0, w: Math.max(10, w - (leftW + beamW * 2 + midW)), h },
    };
  }

  /**
   * Render one complete frame to the ScreenBuffer (also callable in headless tests!).
   */
  renderToBuffer() {
    const G = this.runtime.Game;
    const scr = this.screen;
    scr.clear(THEME.bgDeep, THEME.text);
    scr.pixels?.begin();

    if (G.OnAscend || G.AscendTimer > 0) {
      renderAscensionScreen(scr, this.state);
    } else {
      const lay = this.computeLayout();
      renderLeftPanel(scr, this.state, lay.left);
      if (lay.beamW === 2) scr.drawWoodBeamV(lay.beam1X, 0, scr.height);
      else scr.drawVLine(lay.beam1X, 0, scr.height, THEME.borderWood, THEME.bgDeep, '║');
      renderMiddlePanel(scr, this.state, lay.mid, renderMinigame);
      if (lay.beamW === 2) scr.drawWoodBeamV(lay.beam2X, 0, scr.height);
      else scr.drawVLine(lay.beam2X, 0, scr.height, THEME.borderWood, THEME.bgDeep, '║');
      renderRightPanel(scr, this.state, lay.right);
      renderChoiceSelector(scr, this.state);
    }

    renderNotifications(scr, this.state);
    if (!G.OnAscend && G.AscendTimer === 0) {
      // Shimmers float above notifications so a Golden Cookie / Reindeer is never obscured!
      renderShimmers(scr, this.state);
      renderPopups(scr, this.state);
    }
    renderDragGhost(scr, this.state);
    renderSesamePanel(scr, this.state);
    // Full-screen modals own the entire hit map, including wheel and drag.
    if (G.timedout || G.promptOn || this.state.customModal || this.state.showHelp) {
      this.state._dragCandidate = null;
      this.state.slider = null;
      this.state.draggingGodId = -1;
      scr.hits.clear();
      scr.dimBackdrop();
    }
    renderSleepOverlay(scr, this.state);
    renderGamePrompt(scr, this.state);
    if (this.state.customModal) scr.hits.clear();
    renderCustomModal(scr, this.state);
    if (this.state.showHelp) scr.hits.clear();
    renderHelpOverlay(scr, this.state);
    if (this.state.draggingGodId < 0 && !this.state.mouse.panning) renderTooltip(scr, this.state);
    scr.pixels?.end();
  }

  renderFrame() {
    if (!this.options.headless && process.stdout.writableNeedDrain) return;
    this.renderToBuffer();
    const diff = this.screen.renderDiff();
    if (diff && !this.options.headless) {
      process.stdout.write(diff);
    }
  }

  handleMouse(ev) {
    this.runtime.touchActivity();
    const m = this.state.mouse;
    m.x = ev.x;
    m.y = ev.y;

    const G = this.runtime.Game;

    if (ev.type === 'wheelup' || ev.type === 'wheeldown') {
      const dir = ev.type === 'wheelup' ? -1 : 1;
      const target = this.screen.hits.hitTest(ev.x, ev.y, (r) => typeof r.onWheel === 'function');
      if (target) {
        target.onWheel(dir, ev);
        this.renderFrame();
      }
      return;
    }

    if (ev.type === 'down') {
      this.state.slider = null;
      G.mouseX = (ev.x + 0.5) * 10;
      G.mouseY = (ev.y + 0.5) * 20;
      this.state._dragCandidate = null;
      m.panning = m.panReady = false;
      m.pendingNode = null;
      m.down = true;
      m.dragX = ev.x;
      m.dragY = ev.y;
      if (ev.button === 0) {
        const dragSrc = this.screen.hits.hitTest(ev.x, ev.y, (r) => typeof r.onDragStart === 'function');
        const top = this.screen.hits.hitTest(ev.x, ev.y, r => r.onClick || r.onDragStart || r.id === 'ascendCanvasPan');
        m.panReady = top && (top.id === 'ascendCanvasPan' || top.id?.startsWith('heavenlyNode-'));
        if (dragSrc && dragSrc === top) {
          this.state._dragCandidate = {
            hit: dragSrc,
            down: ev,
            startX: ev.x,
            startY: ev.y,
            active: false,
          };
        }
        const hit = this.screen.hits.hitTest(ev.x, ev.y, (r) => typeof r.onClick === 'function');
        if (this.state._dragCandidate) return;
        if (m.panReady && hit) { m.pendingNode = hit; return; }
        if (hit) {
          if (hit.onSlide) this.state.slider = hit.id;
          hit.onClick(ev);
          this.renderFrame();
        }
      } else if (ev.button === 2) {
        const hit = this.screen.hits.hitTest(ev.x, ev.y, (r) => typeof r.onRightClick === 'function');
        if (hit) {
          hit.onRightClick(ev);
          this.renderFrame();
        }
      }
      return;
    }

    if (ev.type === 'drag') {
      if (this.state.slider) {
        const target = this.screen.hits.regions.find(h => h.id === this.state.slider && h.onSlide);
        if (target) target.onSlide(ev);
        else this.state.slider = null;
        this.renderFrame();
        return;
      }
      if (this.state._dragCandidate) {
        const dc = this.state._dragCandidate;
        if (!dc.active && (Math.abs(ev.x - dc.startX) >= 1 || Math.abs(ev.y - dc.startY) >= 1)) {
          dc.active = true;
          dc.hit.onDragStart(ev);
        }
        if (dc.active) {
          this.renderFrame();
          return;
        }
      }
      if (m.down && m.panReady && G.OnAscend && this.state.ascendView !== 'list' && !G.promptOn) {
        m.panning = true;
        m.pendingNode = null;
        const dx = ev.x - m.dragX;
        const dy = ev.y - m.dragY;
        const z = this.state.ascendCam.zoom || 1;
        this.state.ascendCam.x -= dx / (0.085 * z);
        this.state.ascendCam.y -= dy / (0.044 * z);
        m.dragX = ev.x;
        m.dragY = ev.y;
        this.renderFrame();
      }
      return;
    }

    if (ev.type === 'up') {
      m.down = false;
      this.state.slider = null;
      const pending = m.pendingNode;
      m.panReady = m.panning = false;
      m.pendingNode = null;
      if (pending && this.screen.hits.hitTest(ev.x, ev.y, r => !!r.onClick)?.id === pending.id) {
        pending.onClick(ev);
        this.renderFrame();
      }
      if (this.state._dragCandidate) {
        const dc = this.state._dragCandidate;
        this.state._dragCandidate = null;
        if (!dc.active && this.screen.hits.hitTest(ev.x, ev.y, r => !!r.onClick)?.id === dc.hit.id) {
          dc.hit.onClick?.(dc.down);
          this.renderFrame();
        }
        if (dc.active) {
          const dropTarget = this.screen.hits.hitTest(ev.x, ev.y, (r) => typeof r.onDrop === 'function');
          if (dropTarget) {
            dropTarget.onDrop(ev);
          } else if (typeof dc.hit.onDragCancel === 'function') {
            dc.hit.onDragCancel(ev);
          }
          this.state.draggingGodId = -1;
          this.renderFrame();
          return;
        }
      }
      this.state.draggingGodId = -1;
      return;
    }

    // Hover move: re-render tooltips & hover swell cleanly
    if (ev.type === 'move' && !this.running) {
      // The interactive loop coalesces pointer motion at 20 Hz.
      this.renderFrame();
    }
  }

  _getActiveTextInput() {
    if (this.state.customModal) {
      return {
        kind: 'custom',
        get: () => this.state.customModal.input || '',
        set: (v) => { this.state.customModal.input = v; this.state.customModal.error = ''; },
        getCursor: () => this.state.customModal.cursor || 0,
        setCursor: (c) => { this.state.customModal.cursor = c; },
        onEnter: () => executeCustomModal(this.state),
        onEscape: () => { this.state.customModal = null; },
      };
    }
    const G = this.runtime.Game;
    if (G.promptOn && this.runtime.activePrompt && this.state.promptInput.editable) {
      const pi = this.state.promptInput;
      const pr = this.runtime.activePrompt;

      if (pr.id === 'GiftSend') {
        const isMsg = pi.field === 1;
        return {
          kind: 'giftSend',
          get: () => (isMsg ? pi.message : pi.amount) || '',
          set: (v) => {
            if (isMsg) {
              pi.message = String(v || '').slice(0, 100);
            } else {
              pi.amount = String(v || '').replace(/[^\d]/g, '').slice(0, 4);
            }
            pi.error = '';
          },
          getCursor: () => pi.cursor || 0,
          setCursor: (c) => { pi.cursor = c; },
          onTab: () => {
            pi.field = pi.field === 0 ? 1 : 0;
            const nextVal = pi.field === 1 ? pi.message : pi.amount;
            pi.cursor = (nextVal || '').length;
          },
          onEnter: () => triggerGiftSendWrap(this.state),
          onEscape: () => G.ClosePrompt(),
        };
      }

      return {
        kind: 'prompt',
        get: () => pi.value || '',
        set: (v) => {
          pi.value = v;
          const field = pr.id === 'NameBakery' ? 'bakeryNameInput' : 'textareaPrompt';
          const el = this.runtime.getElement(field);
          if (el) el.value = v;
          pi.error = '';
          if (pr.id === 'GiftRedeem') {
            syncGiftRedeemValidation(this.runtime, pi);
          }
        },
        getCursor: () => pi.cursor || 0,
        setCursor: (c) => { pi.cursor = c; },
        onEnter: () => {
          if (pr.id === 'NameBakery') {
            if (pi.value && pi.value.length > 0) {
              G.bakeryNameSet(pi.value);
              G.Win("What's in a name");
            }
            G.ClosePrompt();
          } else if (pr.id === 'ImportSave') {
            const ok = this.runtime.importSave(pi.value);
            if (ok) {
              this.runtime.waitForMinigames(1000);
              G.Notify('Save Loaded!', `Welcome back, ${G.bakeryName}!`, [16, 5], 4);
            } else {
              pi.error = 'Invalid Cookie Clicker save code!';
            }
          } else if (pr.id === 'GiftRedeem') {
            syncGiftRedeemValidation(this.runtime, pi);
            if (!this.runtime.fireElementClick('promptOption0')) {
              pi.error = pi.error || 'Enter a valid gift code first.';
            }
          } else {
            const ta = this.runtime.getElement('textareaPrompt');
            if (ta) ta.value = pi.value;
            const gc = this.runtime.getElement('giftCode');
            if (gc) gc.value = pi.value;
            if (!this.runtime.fireElementClick('promptOption0')) G.ClosePrompt();
          }
        },
        onEscape: () => G.ClosePrompt(),
      };
    }
    return null;
  }

  handlePaste(text) {
    this.runtime.touchActivity();
    const cleaned = String(text || '').replace(/[\r\n]+/g, '').trim();
    const ti = this._getActiveTextInput();
    if (ti && cleaned) {
      const val = ti.get();
      const cur = ti.getCursor();
      const next = val.slice(0, cur) + cleaned + val.slice(cur);
      ti.set(next);
      ti.setCursor(Math.min(ti.get().length, cur + cleaned.length));
      this.renderFrame();
    }
  }

  _scrollActivePanel(delta) {
    const G = this.runtime.Game;
    if (G.promptOn) {
      this.state.promptInput.scroll = Math.max(0, (this.state.promptInput.scroll || 0) + delta);
      return;
    }
    if (G.choiceSelectorOn != null && G.choiceSelectorOn !== -1) {
      const upg = G.UpgradesById[G.choiceSelectorOn];
      const key = upg && upg.name === 'Jukebox' ? 'jukebox' : 'choiceSel';
      this.state.scroll[key] = Math.max(0, (this.state.scroll[key] || 0) + delta);
      return;
    }
    if (G.OnAscend && this.state.ascendView === 'list') {
      this.state.scroll.ascendList = Math.max(0, (this.state.scroll.ascendList || 0) + delta);
      return;
    }
    if (G.onMenu === 'prefs') {
      this.state.scroll.options = Math.max(0, (this.state.scroll.options || 0) + delta);
    } else if (G.onMenu === 'stats') {
      this.state.scroll.stats = Math.max(0, (this.state.scroll.stats || 0) + delta);
    } else if (G.onMenu === 'log') {
      this.state.scroll.info = Math.max(0, (this.state.scroll.info || 0) + delta);
    } else if (this.state.openMinigame === 'Bank') {
      this.state.scroll.market = Math.max(0, (this.state.scroll.market || 0) + delta);
    } else if (this.state.openMinigame === 'Farm') {
      this.state.scroll.gardenSeeds = Math.max(0, (this.state.scroll.gardenSeeds || 0) + delta);
    } else if (this.state.openMinigame === 'Temple') {
      this.state.scroll.pantheon = Math.max(0, (this.state.scroll.pantheon || 0) + delta);
    } else if (this.state.openMinigame === 'Wizard tower') {
      this.state.scroll.grimoire = Math.max(0, (this.state.scroll.grimoire || 0) + delta);
    } else {
      // Scroll center buildings if mouse is over center, otherwise store buildings!
      const lay = this.computeLayout();
      if (this.state.mouse.x >= lay.mid.x && this.state.mouse.x < lay.mid.x + lay.mid.w) {
        this.state.scroll.centerBuildings = Math.max(0, (this.state.scroll.centerBuildings || 0) + delta);
      } else {
        this.state.scroll.buildings = Math.max(0, (this.state.scroll.buildings || 0) + delta);
      }
    }
  }

  _toggleMinigameByIndex(idx) {
    const G = this.runtime.Game;
    const names = ['Farm', 'Bank', 'Temple', 'Wizard tower'];
    const labels = ['Garden', 'Stock Market', 'Pantheon', 'Grimoire'];
    const b = G.Objects[names[idx]];
    if (!b) return;
    if (G.ascensionMode === 1) {
      G.Notify('Minigame Disabled', 'Minigames are disabled in Born Again challenge mode.', [16, 5], 3);
      return;
    }
    if (!G.isMinigameReady(b)) {
      G.Notify(
        `${labels[idx]} Locked`,
        `Upgrade ${b.dname || b.name} to Level 1 with a Sugar Lump to unlock ${labels[idx]}.`,
        [29, 14],
        3
      );
      return;
    }
    if (G.onMenu) G.ShowMenu('');
    if (this.state.openMinigame === b.name) {
      this.state.openMinigame = null;
      b.switchMinigame(0);
    } else {
      this.state.openMinigame = b.name;
      for (const other of G.ObjectsById) {
        if (other !== b && other.onMinigame) other.switchMinigame(0);
      }
      b.switchMinigame(1);
    }
  }

  handleKey(ev) {
    this.runtime.touchActivity();
    const G = this.runtime.Game;
    const name = String(ev.name || '').toLowerCase();

    // Ctrl+C always saves & exits cleanly
    if (ev.ctrl && name === 'c') {
      this.stop();
      process.exit(0);
    }

    // Recover from missed terminal output, including while a menu is open.
    if ((ev.ctrl && name === 'l') || name === 'f6') {
      if (name === 'f6') this.toggleResolution();
      this.screen.forceFullRedraw = true;
      this.renderFrame();
      return;
    }

    // Sleep Mode Resume (1:1 with Game.Timeout / Game.Resume)
    if (G.timedout) {
      if (name === 'enter' || name === 'space' || name === 'escape') {
        G.Resume();
        this.renderFrame();
      }
      return;
    }

    // Skip Ascension shatter animation on Escape (1:1 with main.js:4887!)
    if (G.AscendTimer > 0 && !G.OnAscend && name === 'escape') {
      G.AscendTimer = G.AscendDuration;
      this.renderFrame();
      return;
    }

    if (this.state.showHelp) {
      const deltas = { up:-1, down:1, pageup:-8, pagedown:8, home:-Infinity, end:Infinity };
      if (['escape','space','enter','h','f1'].includes(name) || ev.char === '?') this.state.showHelp = false;
      else if (Object.hasOwn(deltas,name)) this.state.scroll.help = Math.max(0,(this.state.scroll.help || 0)+deltas[name]);
      this.renderFrame();
      return;
    }

    // Route typing to active text input modal if present
    const ti = this._getActiveTextInput();
    if (ti) {
      const val = ti.get();
      const cur = ti.getCursor();
      if (name === 'escape') {
        ti.onEscape();
      } else if (name === 'tab' && typeof ti.onTab === 'function') {
        ti.onTab();
      } else if (name === 'enter') {
        ti.onEnter();
      } else if (name === 'backspace') {
        if (cur > 0) {
          ti.set(val.slice(0, cur - 1) + val.slice(cur));
          ti.setCursor(cur - 1);
        }
      } else if (name === 'delete') {
        if (cur < val.length) {
          ti.set(val.slice(0, cur) + val.slice(cur + 1));
        }
      } else if (name === 'left') {
        ti.setCursor(Math.max(0, cur - 1));
      } else if (name === 'right') {
        ti.setCursor(Math.min(val.length, cur + 1));
      } else if (name === 'home' || (ev.ctrl && name === 'a')) {
        ti.setCursor(0);
      } else if (name === 'end' || (ev.ctrl && name === 'e')) {
        ti.setCursor(val.length);
      } else if (ev.ctrl && name === 'u') {
        ti.set('');
        ti.setCursor(0);
      } else if (ev.ctrl && name === 'v') {
        const clip = readFromClipboard();
        if (clip) {
          const c = clip.replace(/[\r\n]+/g, '');
          ti.set(val.slice(0, cur) + c + val.slice(cur));
          ti.setCursor(Math.min(ti.get().length, cur + c.length));
        }
      } else if (!ev.ctrl && !ev.alt && ev.char && ev.char.length > 0 && name !== 'tab') {
        ti.set(val.slice(0, cur) + ev.char + val.slice(cur));
        ti.setCursor(Math.min(ti.get().length, cur + ev.char.length));
      }
      this.renderFrame();
      return;
    }

    if (this.state.tooltipRect && ['[', ']'].includes(ev.char)) {
      this.state.tipScroll = Math.max(0, (this.state.tipScroll || 0) + (ev.char === '[' ? -3 : 3));
      this.renderFrame();
      return;
    }

    // Non-editable Game.Prompt keyboard navigation (1:1 Tab / Shift+Tab / Enter / Esc / Scroll!)
    if (G.promptOn) {
      const pr = this.runtime.activePrompt;
      if (name === 'escape') {
        if (!pr || !pr.noClose) G.ClosePrompt();
        this.renderFrame();
        return;
      }
      if (name === 'tab') {
        const btns = this.screen.hits.regions.filter((r) => r.id && r.id.startsWith('promptBtn-'));
        const count = Math.max(1, btns.length);
        const cur = typeof G.promptOptionFocus === 'number' ? G.promptOptionFocus : 0;
        G.promptOptionFocus = ev.shift ? (cur - 1 + count) % count : (cur + 1) % count;
        this.renderFrame();
        return;
      }
      if (name === 'enter' || name === 'space') {
        const focusIdx = typeof G.promptOptionFocus === 'number' ? G.promptOptionFocus : 0;
        const btn = this.screen.hits.regions.find((r) => r.id === `promptBtn-${focusIdx}`);
        if (btn && typeof btn.onClick === 'function') {
          btn.onClick({ shift: !!ev.shift, ctrl: !!ev.ctrl, alt: !!ev.alt });
        } else if (pr && pr.id === 'Ascend') {
          G.ClosePrompt();
          G.Ascend(1);
        } else if (!pr?.noClose && !this.runtime.fireElementClick(`promptOption${focusIdx}`)) {
          if (!this.runtime.fireElementClick('promptOption0')) G.ClosePrompt();
        }
        this.renderFrame();
        return;
      }
      if (name === 'up') { this._scrollActivePanel(-1); this.renderFrame(); return; }
      if (name === 'down') { this._scrollActivePanel(1); this.renderFrame(); return; }
      if (name === 'pageup') { this._scrollActivePanel(-6); this.renderFrame(); return; }
      if (name === 'pagedown') { this._scrollActivePanel(6); this.renderFrame(); return; }
      return;
    }

    // Global Escape cascade
    if (name === 'escape') {
      if (this.state._dragCandidate) {
        this.state._dragCandidate = null;
        this.state.draggingGodId = this.state.selectedGodId = -1;
      } else if (this.state.showHelp) this.state.showHelp = false;
      else if (this.state.customModal) this.state.customModal = null;
      else if (G.choiceSelectorOn != null && G.choiceSelectorOn !== -1) {
        const u = G.UpgradesById[G.choiceSelectorOn];
        if (u) u.buy();
        else G.choiceSelectorOn = -1;
      } else if (this.state.showSesame) this.state.showSesame = false;
      else if (G.specialTab) G.ToggleSpecialMenu(0);
      else if (G.onMenu) G.ShowMenu('');
      else if (this.state.selectedGodId >= 0) this.state.selectedGodId = -1;
      else if (G.Objects['Farm'] && G.Objects['Farm'].minigame && G.Objects['Farm'].minigame.seedSelected >= 0) {
        G.Objects['Farm'].minigame.seedSelected = -1;
      }
      this.renderFrame();
      return;
    }

    // Original Cookie Clicker Ctrl shortcuts: Ctrl+S (Save), Ctrl+O (Import Save), Ctrl+E (Export Save)
    if (ev.ctrl && name === 's') {
      if (this.runtime.saveNow()) G.Notify('Game saved', `Saved to ${this.runtime.savePath}`, [16, 5], 3);
      this.renderFrame();
      return;
    }
    if (ev.ctrl && name === 'o') {
      G.ImportSave();
      this.renderFrame();
      return;
    }
    if (ev.ctrl && name === 'e') {
      G.ExportSave();
      this.renderFrame();
      return;
    }

    // Quit shortcut (Q / Ctrl+Q)
    if (name === 'q') {
      if (G.prefs.warn) {
        G.Prompt('<id TuiQuit><h3>Save and quit?</h3>Save your bakery and close the terminal game?', ['Cancel','Save and quit']);
        G.promptOptionFocus = 0;
        this.renderFrame();
      } else this.saveAndQuit();
      return;
    }

    // Help toggle (? or F1)
    if (ev.char === '?' || name === 'f1') {
      this.state.showHelp = !this.state.showHelp;
      this.renderFrame();
      return;
    }

    // Windows Terminal may consume modified clicks for text selection.
    if (!ev.ctrl && !ev.alt && ['x', 'v', 'z'].includes(name) && !G.OnAscend) {
      const { x, y } = this.state.mouse;
      const hit = this.screen.hits.hitTest(x, y, r => !!r.onClick);
      if (!/^(product-|upgrade-|wrinkler-|gardenTile-|gardenSeedBtn-|gardenToolBtn-2$|mktHide-)/.test(hit?.id)) return;
      const click = { x, y, button: 0, shift: name !== 'v', ctrl: name !== 'x' };
      this.handleMouse({ ...click, type: 'down' });
      this.handleMouse({ ...click, type: 'up' });
      return;
    }

    // Ascension screen navigation keys (1:1 Arrow keys + WASD + +/- zoom + R refocus + Tab view + A Reincarnate)
    if (G.OnAscend) {
      if (name === 'tab') {
        this.state.ascendView = this.state.ascendView === 'list' ? 'map' : 'list';
      } else if (name === 'a' && this.state.ascendView === 'list') {
        G.Reincarnate();
      } else if (this.state.ascendView === 'list') {
        if (name === 'up') this._scrollActivePanel(-1);
        else if (name === 'down') this._scrollActivePanel(1);
        else if (name === 'pageup') this._scrollActivePanel(-8);
        else if (name === 'pagedown') this._scrollActivePanel(8);
        else if (name === 'home') this.state.scroll.ascendList = 0;
        else if (name === 'r') G.Reincarnate();
      } else {
        const step = 120 / (this.state.ascendCam.zoom || 1);
        if (name === 'left' || name === 'a') this.state.ascendCam.x -= step;
        else if (name === 'right' || name === 'd') this.state.ascendCam.x += step;
        else if (name === 'up' || name === 'w') this.state.ascendCam.y -= step;
        else if (name === 'down' || name === 's') this.state.ascendCam.y += step;
        else if (ev.char === '+' || ev.char === '=') this.state.ascendCam.zoom = Math.min(2.5, this.state.ascendCam.zoom * 1.2);
        else if (ev.char === '-') this.state.ascendCam.zoom = Math.max(0.35, this.state.ascendCam.zoom * 0.8);
        else if (name === 'r') { this.state.ascendCam = { x: 0, y: 0, zoom: 1 }; }
      }
      this.renderFrame();
      return;
    }

    // Scroll navigation keys for active panel/menu/minigame/store
    if (name === 'up') { this._scrollActivePanel(-1); this.renderFrame(); return; }
    if (name === 'down') { this._scrollActivePanel(1); this.renderFrame(); return; }
    if (name === 'pageup') { this._scrollActivePanel(-6); this.renderFrame(); return; }
    if (name === 'pagedown') { this._scrollActivePanel(6); this.renderFrame(); return; }
    if (name === 'home') { this._scrollActivePanel(-Number.MAX_SAFE_INTEGER); this.renderFrame(); return; }
    if (name === 'end') { this._scrollActivePanel(Number.MAX_SAFE_INTEGER); this.renderFrame(); return; }

    if (name === 'tab' && G.onMenu === 'prefs') {
      const buttons = this.screen.hits.regions.filter(h=>h.id?.startsWith('optionsSection-'));
      const idx = buttons.findIndex(b=>b.id==='optionsSection-'+this.state.optionsJump);
      if (buttons.length) buttons[(idx+(ev.shift?-1:1)+buttons.length)%buttons.length].onClick();
      this.renderFrame();
      return;
    }
    if (name === 'tab' && G.onMenu === 'stats') {
      const order = ['overview', 'upgrades', 'achievs'];
      const idx = order.indexOf(this.state.statsTab || 'overview');
      this.state.statsTab = order[(idx + (ev.shift ? -1 : 1) + order.length) % order.length];
      this.state.scroll.stats = 0;
      this.renderFrame();
      return;
    }

    // Core Gameplay Hotkeys
    if (name === 'space' || name === 'enter') {
      const lay = this.computeLayout();
      this.runtime.clickCookie(Math.floor(lay.left.w / 2), Math.floor(lay.left.h / 2));
    } else if (name === 's') {
      if (this.runtime.saveNow()) G.Notify('Game saved', `Saved to ${this.runtime.savePath}`, [16, 5], 3);
    } else if (name === 'e') {
      G.ExportSave();
    } else if (name === 'o') {
      G.ShowMenu('prefs');
    } else if (name === 't') {
      G.ShowMenu('stats');
    } else if (name === 'i') {
      G.ShowMenu('log');
    } else if (name === 'a') {
      G.Ascend();
    } else if (name === 'n') {
      G.bakeryNamePrompt();
    } else if (name === 'g') {
      const shimmers = G.shimmers || [];
      if (shimmers.length > 0) {
        const lay = this.computeLayout();
        this.runtime.clickShimmer(shimmers[0], Math.floor(this.screen.width / 2), Math.floor(lay.mid.h * 0.4));
      } else {
        G.Notify('No Golden Cookies', 'No Golden Cookie, Wrath Cookie, or Reindeer is currently on screen.', [10, 14], 2);
      }
    } else if (name === 'u') {
      if (G.canLumps()) this.runtime.clickLump();
    } else if (name === 'b') {
      G.storeBulkButton(G.buyMode === 1 ? 1 : 0);
    } else if (name === 'c') {
      this.state.compactStore = !this.state.compactStore;
    } else if (name === 'm') {
      if (G.volume > 0) {
        this.state._prevVol = G.volume;
        G.setVolume(0);
      } else {
        G.setVolume(this.state._prevVol || 75);
      }
    } else if (name === 'h') {
      this.state.showHelp = !this.state.showHelp;
    } else if (ev.char === '1' || ev.char === '2' || ev.char === '3' || ev.char === '4') {
      this._toggleMinigameByIndex(parseInt(ev.char, 10) - 1);
    }
    this.renderFrame();
  }

  saveAndQuit() {
    if (!this.runtime.Game.OnAscend && !this.runtime.saveNow()) {
      this.renderFrame();
      return;
    }
    this.stop(true);
    if (!this.options.headless) process.exit(0);
  }

  stop(alreadySaved = false) {
    if (this._cleanedUp) return;
    this._cleanedUp = true;
    this.running = false;
    if (this.renderTimer) {
      clearInterval(this.renderTimer);
      this.renderTimer = null;
    }
    if (this.sound) {
      this.sound.stop();
    }
    if (this.input) {
      this.input.stop();
    }
    this.runtime.destroy(alreadySaved);
  }
}

module.exports = { CookieClickerTUI };
