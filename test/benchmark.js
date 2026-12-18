'use strict';

// Windows Terminal/PTY write latency is outside this render-only benchmark.
const { CookieClickerTUI } = require('../src/app');
const { setTimeout: wait } = require('node:timers/promises');
const { performance } = require('node:perf_hooks');

async function benchmark() {
  const app = new CookieClickerTUI({ headless: true, ephemeral: true, importSteam: true, highRes: true, cols: 144, rows: 44 });
  try {
    await app.start();
    const G = app.runtime.Game;
    G.CloseNotes();
    for (const mode of ['sixel', 'blocks']) {
      await wait(500);
      app.renderFrame();
      global.gc?.();
      const memory = process.memoryUsage(), tick = G.T, cpu = process.cpuUsage(), start = performance.now();
      let frames = 0, bytes = 0, renderTime = 0;
      while (performance.now() - start < (Number(process.argv[2]) || 5) * 1000) {
        const now = performance.now();
        app.renderToBuffer();
        bytes += Buffer.byteLength(app.screen.renderDiff());
        renderTime += performance.now() - now;
        frames++;
        await wait(Math.max(1, 50 - (performance.now() - now)));
      }
      const elapsed = (performance.now() - start) / 1000;
      const used = process.cpuUsage(cpu);
      global.gc?.();
      const last = process.memoryUsage();
      console.log(mode, {
        seconds: +elapsed.toFixed(1), frames, ticksPerSec: +((G.T - tick) / elapsed).toFixed(1),
        averageMs: +(renderTime / frames).toFixed(2), KiBPerFrame: Math.round(bytes / frames / 1024),
        cpuPercentOfCore: Math.round((used.user + used.system) / elapsed / 1e4),
        heapDeltaKiB: Math.round((last.heapUsed - memory.heapUsed) / 1024),
        arrayBufferDeltaKiB: Math.round((last.arrayBuffers - memory.arrayBuffers) / 1024),
        errors: app.runtime.errors.length,
      });
      app.toggleResolution();
    }
    if (app.runtime.errors.length) throw app.runtime.errors[0].err;
  } finally {
    app.stop();
  }
}
benchmark().catch(err => { console.error(err); process.exitCode = 1; });
