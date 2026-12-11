import * as bled from '../../pkg/bled_wasm.js';
import { FIXTURE_PRESETS } from '../services/simulator.js';
import { escapeHtml } from '../utils/formatters.js';
import { log } from '../services/logger.js';

function applyLimit(r, g, b, brightnessLimit) {
  if (!brightnessLimit) return [r, g, b];
  const mode = brightnessLimit.mode ?? 'clamp';
  const lim = brightnessLimit.limit ?? { r: 255, g: 255, b: 255 };
  if (mode === 'rescale') {
    return [
      Math.floor((r * lim.r) / 255),
      Math.floor((g * lim.g) / 255),
      Math.floor((b * lim.b) / 255),
    ];
  }
  return [
    Math.min(r, lim.r),
    Math.min(g, lim.g),
    Math.min(b, lim.b),
  ];
}

function rgbToHex(r, g, b) {
  return `#${[r, g, b].map((c) => Number(c).toString(16).padStart(2, '0')).join('').toUpperCase()}`;
}

function formatLayoutDetails(fixture) {
  const layout = fixture.layout;
  if (!layout || typeof layout !== 'object') return fixture.layoutName || 'Linear';
  if ('matrix2d' in layout) {
    const m = layout.matrix2d;
    return `Matrix ${m.width}×${m.height} (${m.origin}, ${m.layout}, ${m.wiring_order})`;
  }
  if ('circular_array' in layout) {
    const c = layout.circular_array;
    return `Circular (${c.degrees}°)`;
  }
  return 'Linear Array';
}

/**
 * Visualizes all fixtures on a simulated device and provides playback and quick-load controls.
 */
export class BledLedSimulator extends HTMLElement {
  constructor() {
    super();
    this._device = null;
    this._fixtureMaps = [];
    this._canvases = [];
    this._hoverPixel = null;
    this._onFrame = () => this._drawAllFixtures();
    this._onConfig = () => this._rebuildFixtures();
    this._onState = () => this._updateToolbar();
    this._onFiles = () => this._updateQuickSelects();
  }

  set device(value) {
    if (this._device) {
      this._device.removeEventListener('frame', this._onFrame);
      this._device.removeEventListener('config', this._onConfig);
      this._device.removeEventListener('state', this._onState);
      this._device.removeEventListener('files', this._onFiles);
    }
    this._device = value;
    if (this.isConnected && value) {
      this._attachDeviceListeners();
      this._rebuildFixtures();
      this._updateQuickSelects();
      this._updateToolbar();
    }
  }

  get device() {
    return this._device;
  }

  connectedCallback() {
    const presetOptions = Object.entries(FIXTURE_PRESETS)
      .map(([key, p]) => `<option value="${escapeHtml(key)}">${escapeHtml(p.label)}</option>`)
      .join('');

    this.innerHTML = `
      <section class="card full-width sim-card">
        <div class="card-header">
          <div>
            <span class="card-title">LED Simulator</span>
            <span class="card-subtitle" data-role="sim-status" style="display:block;">Ready</span>
          </div>
          <div class="form-row sim-playback-controls">
            <button type="button" class="btn btn-primary btn-sm" data-action="toggle-play">⏸ Pause</button>
            <button type="button" class="btn btn-secondary btn-sm" data-action="step" title="Advance one frame">⏭ Step</button>
            <button type="button" class="btn btn-secondary btn-sm" data-action="reset" title="Reset simulation time and effect">↺ Reset</button>
            <select class="sim-speed-select" data-role="speed" aria-label="Simulation speed">
              <option value="0.25">0.25×</option>
              <option value="0.5">0.5×</option>
              <option value="1" selected>1×</option>
              <option value="2">2×</option>
              <option value="4">4×</option>
            </select>
            <label class="sim-limit-toggle" title="Apply per-span brightness limits (clamp/rescale) vs raw effect buffer colours">
              <input type="checkbox" data-role="brightness-limit" checked>
              <span>Apply Limits</span>
            </label>
          </div>
        </div>

        <div class="sim-quickbar">
          <div class="form-group sim-quick-group">
            <label for="simFixturePreset">Fixture Template</label>
            <div class="form-row">
              <select id="simFixturePreset" data-role="fixture-preset">
                <option value="">Select template…</option>
                ${presetOptions}
              </select>
              <input type="file" data-role="upload-fixtures-input" accept=".json" style="display:none;">
              <button type="button" class="btn btn-secondary btn-sm" data-action="upload-fixtures" title="Upload fixtures.json from disk">Upload JSON</button>
            </div>
          </div>

          <div class="form-group sim-quick-group">
            <label for="simEffectSelect">Effect / Preset</label>
            <div class="form-row">
              <select id="simEffectSelect" data-role="effect-select">
                <option value="">— None —</option>
              </select>
              <input type="file" data-role="upload-effect-input" accept=".wasm,.json" style="display:none;">
              <button type="button" class="btn btn-secondary btn-sm" data-action="upload-effect" title="Upload .wasm effect or .json preset from disk">Upload</button>
            </div>
          </div>

          <div class="form-group sim-quick-group">
            <label for="simPlaylistSelect">Playlist</label>
            <div class="form-row">
              <select id="simPlaylistSelect" data-role="playlist-select">
                <option value="">— None —</option>
              </select>
              <button type="button" class="btn btn-secondary btn-sm" data-action="next-playlist" title="Next playlist entry" disabled>Next ▶</button>
              <input type="file" data-role="upload-playlist-input" accept=".json" style="display:none;">
              <button type="button" class="btn btn-secondary btn-sm" data-action="upload-playlist" title="Upload playlist .json from disk">Upload</button>
            </div>
          </div>
        </div>

        <div class="sim-stage" data-role="stage"></div>

        <div class="sim-footer">
          <span data-role="hover-info">Hover over any LED to inspect its fixture, span, channel, and RGB value.</span>
          <span data-role="metrics" class="sim-metrics">t = 0 ms | Frame 0</span>
        </div>
      </section>
    `;

    this.statusLabel = this.querySelector('[data-role="sim-status"]');
    this.btnTogglePlay = this.querySelector('[data-action="toggle-play"]');
    this.speedSelect = this.querySelector('[data-role="speed"]');
    this.limitCheckbox = this.querySelector('[data-role="brightness-limit"]');
    this.fixturePresetSelect = this.querySelector('[data-role="fixture-preset"]');
    this.effectSelect = this.querySelector('[data-role="effect-select"]');
    this.playlistSelect = this.querySelector('[data-role="playlist-select"]');
    this.btnNextPlaylist = this.querySelector('[data-action="next-playlist"]');
    this.stage = this.querySelector('[data-role="stage"]');
    this.hoverInfo = this.querySelector('[data-role="hover-info"]');
    this.metricsLabel = this.querySelector('[data-role="metrics"]');

    this.uploadFixturesInput = this.querySelector('[data-role="upload-fixtures-input"]');
    this.uploadEffectInput = this.querySelector('[data-role="upload-effect-input"]');
    this.uploadPlaylistInput = this.querySelector('[data-role="upload-playlist-input"]');

    this.addEventListener('click', (e) => {
      const action = e.target.closest('[data-action]')?.dataset.action;
      if (!action || !this._device) return;
      if (action === 'toggle-play') {
        this._device.toggleRunning();
      } else if (action === 'step') {
        this._device.stepFrame();
      } else if (action === 'reset') {
        this._device.resetSimulation();
      } else if (action === 'upload-fixtures') {
        this.uploadFixturesInput.click();
      } else if (action === 'upload-effect') {
        this.uploadEffectInput.click();
      } else if (action === 'upload-playlist') {
        this.uploadPlaylistInput.click();
      } else if (action === 'next-playlist') {
        this._device.skipPlaylistEntry(1);
      }
    });

    this.speedSelect.addEventListener('change', () => {
      this._device?.setSpeed(Number(this.speedSelect.value));
    });

    this.limitCheckbox.addEventListener('change', () => {
      this._device?.setBrightnessLimiting(this.limitCheckbox.checked);
    });

    this.fixturePresetSelect.addEventListener('change', async () => {
      const val = this.fixturePresetSelect.value;
      if (!val || !this._device) return;
      try {
        await this._device.applyFixturePreset(val);
      } catch (err) {
        log(`Failed to apply fixture template: ${err.message}`, 'error');
      }
    });

    this.effectSelect.addEventListener('change', async () => {
      if (!this._device) return;
      const path = this.effectSelect.value;
      try {
        await this._device.writeActiveEffect(path);
      } catch (err) {
        log(`Failed to load effect "${path}": ${err.message}`, 'error');
      }
    });

    this.playlistSelect.addEventListener('change', async () => {
      if (!this._device) return;
      const path = this.playlistSelect.value;
      try {
        await this._device.writeActivePlaylist(path);
      } catch (err) {
        log(`Failed to load playlist "${path}": ${err.message}`, 'error');
      }
    });

    this.uploadFixturesInput.addEventListener('change', async (e) => {
      const file = e.target.files?.[0];
      this.uploadFixturesInput.value = '';
      if (!file || !this._device) return;
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        await this._device.writeFile('/fixtures.json', bytes);
        await this._device.loadConfig(true);
        this.fixturePresetSelect.value = '';
      } catch (err) {
        log(`Failed to load fixtures file "${file.name}": ${err.message}`, 'error');
      }
    });

    this.uploadEffectInput.addEventListener('change', async (e) => {
      const file = e.target.files?.[0];
      this.uploadEffectInput.value = '';
      if (!file || !this._device) return;
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        const targetPath = `/effects/uploaded/${file.name}`;
        await this._device.writeFile(targetPath, bytes);
        await this._device.writeActiveEffect(targetPath);
        this._updateQuickSelects();
      } catch (err) {
        log(`Failed to load uploaded effect "${file.name}": ${err.message}`, 'error');
      }
    });

    this.uploadPlaylistInput.addEventListener('change', async (e) => {
      const file = e.target.files?.[0];
      this.uploadPlaylistInput.value = '';
      if (!file || !this._device) return;
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        const targetPath = `/playlists/${file.name}`;
        await this._device.writeFile(targetPath, bytes);
        await this._device.writeActivePlaylist(targetPath);
        this._updateQuickSelects();
      } catch (err) {
        log(`Failed to load uploaded playlist "${file.name}": ${err.message}`, 'error');
      }
    });

    if (this._device) {
      this._attachDeviceListeners();
      this._rebuildFixtures();
      this._updateQuickSelects();
      this._updateToolbar();
    }
  }

  disconnectedCallback() {
    if (this._device) {
      this._device.removeEventListener('frame', this._onFrame);
      this._device.removeEventListener('config', this._onConfig);
      this._device.removeEventListener('state', this._onState);
      this._device.removeEventListener('files', this._onFiles);
    }
  }

  _attachDeviceListeners() {
    this._device.addEventListener('frame', this._onFrame);
    this._device.addEventListener('config', this._onConfig);
    this._device.addEventListener('state', this._onState);
    this._device.addEventListener('files', this._onFiles);
  }

  _updateQuickSelects() {
    if (!this._device || !this.effectSelect) return;

    const effectPaths = [];
    const playlistPaths = [];

    for (const path of this._device.files.keys()) {
      const lower = path.toLowerCase();
      if (lower.endsWith('.wasm')) {
        effectPaths.push({ path, label: `${path} (WASM)` });
      } else if (lower.endsWith('.json')) {
        if (lower === '/fixtures.json' || lower === '/fixtures-old.json') continue;
        if (lower.includes('/presets/')) {
          effectPaths.push({ path, label: `${path} (Preset)` });
        } else if (lower === '/playlist.json' || lower.startsWith('/playlists/')) {
          playlistPaths.push(path);
        } else {
          // Could be either a preset or a playlist
          effectPaths.push({ path, label: path });
          playlistPaths.push(path);
        }
      }
    }

    effectPaths.sort((a, b) => a.path.localeCompare(b.path));
    playlistPaths.sort((a, b) => a.localeCompare(b));

    const currentEffect = this._device.activeEffectPath || '';
    this.effectSelect.innerHTML = [
      '<option value="">— None —</option>',
      ...effectPaths.map(
        (item) =>
          `<option value="${escapeHtml(item.path)}" ${item.path === currentEffect ? 'selected' : ''}>${escapeHtml(item.label)}</option>`,
      ),
    ].join('');

    const currentPlaylist = this._device.activePlaylistInfo?.path || '';
    this.playlistSelect.innerHTML = [
      '<option value="">— None —</option>',
      ...playlistPaths.map(
        (p) =>
          `<option value="${escapeHtml(p)}" ${p === currentPlaylist ? 'selected' : ''}>${escapeHtml(p)}</option>`,
      ),
    ].join('');
  }

  _updateToolbar() {
    if (!this._device || !this.btnTogglePlay) return;
    this.btnTogglePlay.textContent = this._device.running ? '⏸ Pause' : '▶ Play';
    this.speedSelect.value = String(this._device.speed);
    this.limitCheckbox.checked = Boolean(this._device.applyBrightnessLimits);

    const activeEffect = this._device.activeEffectPath;
    const playlistInfo = this._device.activePlaylistInfo;

    if (playlistInfo) {
      const posStr = playlistInfo.position != null ? `#${playlistInfo.position}` : 'empty';
      this.statusLabel.textContent = `Playlist: ${playlistInfo.path} (${posStr}) → ${activeEffect || 'Idle'}`;
      this.btnNextPlaylist.disabled = false;
    } else if (activeEffect) {
      this.statusLabel.textContent = `Effect: ${activeEffect}`;
      this.btnNextPlaylist.disabled = true;
    } else {
      this.statusLabel.textContent = 'Idle (no active effect or playlist)';
      this.btnNextPlaylist.disabled = true;
    }

    if (this.effectSelect && this.effectSelect.value !== (activeEffect || '')) {
      this.effectSelect.value = activeEffect || '';
    }
    if (this.playlistSelect && this.playlistSelect.value !== (playlistInfo?.path || '')) {
      this.playlistSelect.value = playlistInfo?.path || '';
    }

    if (this.metricsLabel) {
      this.metricsLabel.textContent = `t = ${this._device.virtualTimeMs.toLocaleString()} ms | Frame ${this._device.frameCount.toLocaleString()}`;
    }
  }

  _buildFixturePixelLookup(fixture) {
    // Maps local fixture pixel index (0 .. totalPixels - 1) to { span, channel, channelPixel, byteOffset, brightnessLimit }
    const lookup = new Array(fixture.totalPixels);
    let idx = 0;
    for (const span of fixture.spans) {
      for (let i = 0; i < span.length; i++) {
        lookup[idx++] = {
          spanName: span.name,
          spanIndex: span.index,
          channel: span.channel,
          channelPixel: span.start + i,
          byteOffset: span.byteOffset + i * 3,
          brightnessLimit: span.brightnessLimit,
        };
      }
    }
    return lookup;
  }

  _computeFixtureGeometry(fixture, lookup) {
    const layout = fixture.layout;
    const points = []; // Each entry: { x, y, radius, localIndex, meta }

    if (layout && typeof layout === 'object' && 'matrix2d' in layout) {
      const m = layout.matrix2d;
      const width = Math.max(1, Number(m.width) || 1);
      const height = Math.max(1, Number(m.height) || 1);

      // Sensible cell pitch based on matrix dimensions
      const maxDim = Math.max(width, height);
      const pitch = maxDim > 32 ? 12 : maxDim > 16 ? 16 : 22;
      const pad = 16;
      const canvasWidth = width * pitch + pad * 2;
      const canvasHeight = height * pitch + pad * 2;
      const radius = Math.max(3.5, pitch * 0.36);

      for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
          let localIdx = null;
          try {
            localIdx = bled.matrix_pixel_index(m, x, y);
          } catch (_) {
            localIdx = y * width + x;
          }
          const cx = pad + x * pitch + pitch / 2;
          const cy = pad + y * pitch + pitch / 2;
          points.push({
            x: cx,
            y: cy,
            gridX: x,
            gridY: y,
            radius,
            localIndex: localIdx,
            meta: localIdx != null ? lookup[localIdx] ?? null : null,
          });
        }
      }

      return {
        kind: 'matrix2d',
        canvasWidth,
        canvasHeight,
        points,
      };
    }

    if (layout && typeof layout === 'object' && 'circular_array' in layout) {
      const deg = Math.max(1, Math.min(360, Number(layout.circular_array?.degrees) || 360));
      const count = Math.max(1, fixture.totalPixels);
      const ledSpacing = 22;
      const arcFraction = deg / 360;
      const minRadius = 42;
      const ringRadius = Math.max(minRadius, Math.min(130, (count * ledSpacing) / (2 * Math.PI * arcFraction)));
      const pad = 26;
      const size = Math.round((ringRadius + pad) * 2);
      const cx = size / 2;
      const cy = size / 2;
      const ledRadius = Math.max(4, Math.min(7.5, (2 * Math.PI * ringRadius * arcFraction) / Math.max(count * 2.6, 1)));

      const startAngle = -Math.PI / 2 - ((deg < 360 ? (deg * Math.PI) / 180 / 2 : 0));
      const totalRad = (deg * Math.PI) / 180;
      const denominator = deg >= 360 ? count : Math.max(1, count - 1);

      for (let i = 0; i < count; i++) {
        const angle = startAngle + (i / denominator) * totalRad;
        points.push({
          x: cx + ringRadius * Math.cos(angle),
          y: cy + ringRadius * Math.sin(angle),
          radius: ledRadius,
          localIndex: i,
          meta: lookup[i] ?? null,
        });
      }

      return {
        kind: 'circular_array',
        canvasWidth: size,
        canvasHeight: size,
        ringCenter: { x: cx, y: cy, r: ringRadius, startAngle, endAngle: startAngle + totalRad },
        points,
      };
    }

    // Default: linear_array
    const count = Math.max(1, fixture.totalPixels);
    const maxCols = 32;
    const cols = Math.min(count, maxCols);
    const rows = Math.ceil(count / maxCols);
    const pitch = cols > 20 ? 18 : 24;
    const padX = 18;
    const padY = 20;
    const canvasWidth = Math.max(140, cols * pitch + padX * 2);
    const canvasHeight = rows * (pitch + 8) + padY * 2 - 8;
    const radius = Math.max(4.5, pitch * 0.34);

    for (let i = 0; i < fixture.totalPixels; i++) {
      const row = Math.floor(i / maxCols);
      const col = i % maxCols;
      const cx = padX + col * pitch + pitch / 2;
      const cy = padY + row * (pitch + 8) + pitch / 2;
      points.push({
        x: cx,
        y: cy,
        radius,
        localIndex: i,
        meta: lookup[i] ?? null,
      });
    }

    return {
      kind: 'linear_array',
      canvasWidth,
      canvasHeight,
      points,
    };
  }

  _rebuildFixtures() {
    if (!this.stage) return;
    const fixtures = this._device?.config?.fixtures ?? [];
    this._fixtureMaps = [];
    this._canvases = [];

    if (fixtures.length === 0) {
      this.stage.innerHTML = `<div class="dir-empty">No fixtures configured. Select a fixture template above or edit <code>/fixtures.json</code> in the SD card view.</div>`;
      return;
    }

    this.stage.innerHTML = fixtures
      .map((fixture, idx) => {
        const spansSummary = fixture.spans
          .map((s) => `${escapeHtml(s.name)} (Ch ${s.channel}: ${s.start}..${s.start + s.length - 1})`)
          .join(', ');
        return `
          <div class="sim-fixture-card" data-fixture-index="${idx}">
            <div class="sim-fixture-header">
              <div>
                <span class="sim-fixture-name">${escapeHtml(fixture.name)}</span>
                <span class="sim-fixture-badge">${escapeHtml(formatLayoutDetails(fixture))}</span>
              </div>
              <span class="sim-fixture-meta">${fixture.totalPixels} px</span>
            </div>
            <div class="sim-canvas-wrap">
              <canvas data-canvas-index="${idx}"></canvas>
            </div>
            <div class="sim-fixture-spans" title="${escapeHtml(spansSummary)}">${spansSummary || 'No spans'}</div>
          </div>
        `;
      })
      .join('');

    fixtures.forEach((fixture, idx) => {
      const lookup = this._buildFixturePixelLookup(fixture);
      const geom = this._computeFixtureGeometry(fixture, lookup);
      this._fixtureMaps[idx] = { fixture, lookup, geom };

      const canvas = this.stage.querySelector(`canvas[data-canvas-index="${idx}"]`);
      if (!canvas) return;
      const dpr = globalThis.devicePixelRatio || 1;
      canvas.width = Math.round(geom.canvasWidth * dpr);
      canvas.height = Math.round(geom.canvasHeight * dpr);
      canvas.style.width = `${geom.canvasWidth}px`;
      canvas.style.height = `${geom.canvasHeight}px`;

      canvas.addEventListener('mousemove', (e) => this._onCanvasHover(idx, canvas, e));
      canvas.addEventListener('mouseleave', () => {
        this._hoverPixel = null;
        if (this.hoverInfo) {
          this.hoverInfo.textContent =
            'Hover over any LED to inspect its fixture, span, channel, and RGB value.';
        }
      });

      this._canvases[idx] = canvas;
    });

    this._drawAllFixtures();
  }

  _onCanvasHover(fixtureIdx, canvas, event) {
    const entry = this._fixtureMaps[fixtureIdx];
    if (!entry || !this._device) return;
    const rect = canvas.getBoundingClientRect();
    const scaleX = entry.geom.canvasWidth / rect.width;
    const scaleY = entry.geom.canvasHeight / rect.height;
    const mx = (event.clientX - rect.left) * scaleX;
    const my = (event.clientY - rect.top) * scaleY;

    let closest = null;
    let bestDistSq = Infinity;
    for (const pt of entry.geom.points) {
      const dx = mx - pt.x;
      const dy = my - pt.y;
      const distSq = dx * dx + dy * dy;
      const hitRadius = Math.max(pt.radius * 1.8, 10);
      if (distSq <= hitRadius * hitRadius && distSq < bestDistSq) {
        bestDistSq = distSq;
        closest = pt;
      }
    }

    if (!closest) {
      this._hoverPixel = null;
      this.hoverInfo.textContent =
        'Hover over any LED to inspect its fixture, span, channel, and RGB value.';
      return;
    }

    this._hoverPixel = { fixtureIdx, localIndex: closest.localIndex };
    const [r, g, b, rawR, rawG, rawB] = this._readPointColour(closest);
    const hex = rgbToHex(r, g, b);
    const rawHex = rgbToHex(rawR, rawG, rawB);
    const coordStr =
      closest.gridX != null ? ` (${closest.gridX}, ${closest.gridY})` : '';
    const meta = closest.meta;
    if (meta) {
      const limitNote =
        hex !== rawHex ? ` [raw ${rawHex}]` : '';
      this.hoverInfo.textContent = `${entry.fixture.name}${coordStr} • Pixel #${closest.localIndex} • Span "${meta.spanName}" (Ch ${meta.channel}, idx ${meta.channelPixel}) • ${hex} (R:${r} G:${g} B:${b})${limitNote}`;
    } else {
      this.hoverInfo.textContent = `${entry.fixture.name}${coordStr} • Unmapped pixel`;
    }
  }

  _readPointColour(pt) {
    const buf = this._device?.ledBuffer;
    const meta = pt.meta;
    if (!buf || !meta || meta.byteOffset + 2 >= buf.length) {
      return [0, 0, 0, 0, 0, 0];
    }
    const rawR = buf[meta.byteOffset];
    const rawG = buf[meta.byteOffset + 1];
    const rawB = buf[meta.byteOffset + 2];
    if (this._device.applyBrightnessLimits) {
      const [r, g, b] = applyLimit(rawR, rawG, rawB, meta.brightnessLimit);
      return [r, g, b, rawR, rawG, rawB];
    }
    return [rawR, rawG, rawB, rawR, rawG, rawB];
  }

  _drawAllFixtures() {
    if (!this._device) return;
    const dpr = globalThis.devicePixelRatio || 1;

    for (let idx = 0; idx < this._fixtureMaps.length; idx++) {
      const entry = this._fixtureMaps[idx];
      const canvas = this._canvases[idx];
      if (!entry || !canvas) continue;

      const ctx = canvas.getContext('2d');
      const { geom } = entry;
      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, geom.canvasWidth, geom.canvasHeight);

      // Subtle guide track for circular arrays or linear strips
      if (geom.kind === 'circular_array' && geom.ringCenter) {
        const { x, y, r, startAngle, endAngle } = geom.ringCenter;
        ctx.beginPath();
        ctx.arc(x, y, r, startAngle, endAngle);
        ctx.strokeStyle = 'rgba(148, 163, 184, 0.16)';
        ctx.lineWidth = 2;
        ctx.stroke();
      } else if (geom.kind === 'linear_array' && geom.points.length > 1) {
        ctx.beginPath();
        let prevRowY = null;
        for (const pt of geom.points) {
          if (pt.y !== prevRowY) {
            ctx.moveTo(pt.x, pt.y);
            prevRowY = pt.y;
          } else {
            ctx.lineTo(pt.x, pt.y);
          }
        }
        ctx.strokeStyle = 'rgba(148, 163, 184, 0.14)';
        ctx.lineWidth = 3;
        ctx.stroke();
      }

      for (const pt of geom.points) {
        const [r, g, b] = this._readPointColour(pt);
        const maxChannel = Math.max(r, g, b);
        const intensity = maxChannel / 255;

        // Outer glow when illuminated
        if (intensity > 0.04) {
          const glowRadius = pt.radius * (1.6 + intensity * 1.1);
          const grad = ctx.createRadialGradient(pt.x, pt.y, pt.radius * 0.2, pt.x, pt.y, glowRadius);
          grad.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${(0.45 * intensity).toFixed(3)})`);
          grad.addColorStop(1, `rgba(${r}, ${g}, ${b}, 0)`);
          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.arc(pt.x, pt.y, glowRadius, 0, Math.PI * 2);
          ctx.fill();
        }

        // LED body
        ctx.beginPath();
        ctx.arc(pt.x, pt.y, pt.radius, 0, Math.PI * 2);
        if (maxChannel === 0) {
          ctx.fillStyle = '#1e293b';
        } else {
          // Slightly lift dark non-zero values so dim LEDs (like 0x0F brightness) are clearly visible on screen
          const displayR = r > 0 ? Math.min(255, Math.round(32 + (r * 223) / 255)) : 18;
          const displayG = g > 0 ? Math.min(255, Math.round(32 + (g * 223) / 255)) : 22;
          const displayB = b > 0 ? Math.min(255, Math.round(32 + (b * 223) / 255)) : 30;
          ctx.fillStyle = `rgb(${displayR}, ${displayG}, ${displayB})`;
        }
        ctx.fill();

        ctx.lineWidth = 1;
        ctx.strokeStyle =
          maxChannel > 0 ? `rgba(255, 255, 255, ${(0.18 + intensity * 0.35).toFixed(2)})` : 'rgba(148, 163, 184, 0.22)';
        ctx.stroke();
      }

      ctx.restore();
    }

    if (this.metricsLabel) {
      this.metricsLabel.textContent = `t = ${this._device.virtualTimeMs.toLocaleString()} ms | Frame ${this._device.frameCount.toLocaleString()}`;
    }
  }
}

customElements.define('bled-led-simulator', BledLedSimulator);
