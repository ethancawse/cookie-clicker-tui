'use strict';

/**
 * Lightweight, non-blocking Cookie Clicker Sound Effects & C418 Music Player.
 * Uses a single persistent background PowerShell PresentationCore MediaPlayer worker on Windows
 * (polyphonic 8-voice pool + dedicated music channel),
 * with automatic silent fallback if unavailable or disabled (--no-audio / headless mode).
 */

const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');

const PS_AUDIO_WORKER = `
Add-Type -AssemblyName PresentationCore
$pool = @()
for ($i = 0; $i -lt 8; $i++) {
  $pool += (New-Object System.Windows.Media.MediaPlayer)
}
$music = New-Object System.Windows.Media.MediaPlayer
$loop = $true
$playing = $false
$idx = 0
# Read asynchronously so a looping track can restart even when no commands arrive.
$reader = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
while ($true) {
  $read = $reader.ReadLineAsync()
  while (!$read.Wait(100)) {
    if ($playing -and $loop -and $music.NaturalDuration.HasTimeSpan -and
        $music.Position -ge $music.NaturalDuration.TimeSpan) {
      $music.Position = [TimeSpan]::Zero
      $music.Play()
    }
  }
  $line = $read.Result
  if ($null -eq $line) { break }
  if ($line -eq 'QUIT') { break }
  $parts = $line -split '\\|', 3
  $cmd = $parts[0]
  if ($cmd -eq 'SFX' -and $parts.Length -ge 3) {
    $vol = [double]$parts[1]
    $file = $parts[2]
    try {
      $p = $pool[$idx]
      $idx = ($idx + 1) % $pool.Length
      $p.Stop()
      $p.Open([Uri]$file)
      $p.Volume = [Math]::Max(0.0, [Math]::Min(1.0, $vol))
      $p.Play()
    } catch {}
  } elseif ($cmd -eq 'MUSIC' -and $parts.Length -ge 3) {
    $vol = [double]$parts[1]
    $file = $parts[2]
    try {
      $music.Stop()
      $music.Open([Uri]$file)
      $music.Volume = [Math]::Max(0.0, [Math]::Min(1.0, $vol))
      $music.Play()
      $playing = $true
    } catch {}
  } elseif ($cmd -eq 'MUSICVOL' -and $parts.Length -ge 2) {
    try { $music.Volume = [Math]::Max(0.0, [Math]::Min(1.0, [double]$parts[1])) } catch {}
  } elseif ($cmd -eq 'LOOP') {
    $loop = $parts[1] -eq '1'
  } elseif ($cmd -eq 'MUSICSTOP') {
    $playing = $false
    try { $music.Stop() } catch {}
  }
}
try { $music.Close() } catch {}
foreach ($p in $pool) { try { $p.Close() } catch {} }
`;

class SoundEngine {
  constructor(srcDir, enabled = true) {
    this.srcDir = srcDir;
    this.enabled = !!enabled;
    this.proc = null;
    this.currentTrack = null;
    this._lastPlayAt = 0;
  }

  start() {
    if (!this.enabled || this.proc) return;
    if (process.platform === 'win32') {
      try {
        this.proc = spawn(
          'powershell.exe',
          ['-NoProfile', '-NonInteractive', '-STA', '-Command', PS_AUDIO_WORKER],
          { stdio: ['pipe', 'ignore', 'ignore'], windowsHide: true }
        );
        const worker = this.proc;
        const reset = () => {
          if (worker !== this.proc) return;
          this.proc = null;
          this.currentTrack = null;
          this.loop = undefined;
        };
        worker.on('error', reset);
        worker.on('exit', reset);
        this.proc.stdin.on('error', () => {});
      } catch {
        this.proc = null;
      }
    }
  }

  playSfx(relUrl, volume01 = 0.75) {
    if (!this.enabled || volume01 <= 0.005) return;
    const now = Date.now();
    if (now - this._lastPlayAt < 18) return; // avoid flooding on rapid ticks
    this._lastPlayAt = now;

    const clean = String(relUrl || '').replace(/^.*?(snd\/)/, 'snd/').split('?')[0];
    const full = path.resolve(this.srcDir, clean);
    if (!fs.existsSync(full)) return;

    if (process.platform === 'win32' && this.proc && this.proc.stdin && !this.proc.stdin.destroyed) {
      try {
        this.proc.stdin.write(`SFX|${Math.min(1, Math.max(0, volume01)).toFixed(3)}|${full}\n`);
      } catch {
        // ignore broken pipe
      }
    } else if (process.platform === 'darwin') {
      try {
        const child = spawn('afplay', ['-v', String(volume01), full], { stdio: 'ignore' });
        child.on('error', () => {});
      } catch {}
    }
  }

  updateMusic(trackName, volume01 = 0.35, loop = true) {
    if (!this.enabled) return;
    if (!trackName || volume01 <= 0.005) {
      if (this.currentTrack && this.proc && this.proc.stdin && !this.proc.stdin.destroyed) {
        try { this.proc.stdin.write('MUSICSTOP\n'); } catch {}
      }
      this.currentTrack = null;
      return;
    }

    const full = path.resolve(this.srcDir, 'music', trackName);
    if (!fs.existsSync(full)) return;

    const pipe = this.proc?.stdin;
    if (!pipe || pipe.destroyed) return;
    if (this.loop !== loop) {
      this.loop = loop;
      pipe.write(`LOOP|${loop ? 1 : 0}\n`);
    }
    if (this.currentTrack === trackName && this.musicVolume === volume01) return;
    this.musicVolume = volume01;
    if (this.currentTrack !== trackName) {
      this.currentTrack = trackName;
      if (this.proc && this.proc.stdin && !this.proc.stdin.destroyed) {
        try {
          this.proc.stdin.write(`MUSIC|${Math.min(1, Math.max(0, volume01)).toFixed(3)}|${full}\n`);
        } catch {}
      }
    } else if (this.proc && this.proc.stdin && !this.proc.stdin.destroyed) {
      try {
        this.proc.stdin.write(`MUSICVOL|${Math.min(1, Math.max(0, volume01)).toFixed(3)}\n`);
      } catch {}
    }
  }

  stop() {
    if (this.proc) {
      try {
        if (this.proc.stdin && !this.proc.stdin.destroyed) {
          this.proc.stdin.write('QUIT\n');
          this.proc.stdin.end();
        }
      } catch {}
      try { this.proc.kill(); } catch {}
      this.proc = null;
    }
    this.currentTrack = null;
    this.loop = undefined;
  }
}

module.exports = { SoundEngine };
