import * as bled from '../../pkg/bled_wasm.js';
import { normaliseConfig } from './ble.js';
import { log } from './logger.js';

let nextSimulatorId = 0;

const LED_MEMORY = 16 * 1024;
const CHANNEL_COUNT = 4;
const DEFAULT_FRAME_INTERVAL_MS = 100;
const EFFECT_MANIFEST_SECTION_NAME = 'bled.manifest';

// Built alongside the web UI by `just -f effects/Justfile dist` (see the top-level Justfile), which copies
// `effects/dist` to `web/app/effects` and writes a manifest listing the relative paths of every
// file it contains (static hosts like GitHub Pages don't expose directory listings). Resolved
// relative to this module so it keeps working regardless of the site's base path (e.g. when
// served from a GitHub Pages project subpath).
const EFFECTS_BASE_URL = new URL('../../effects/', import.meta.url);
const EFFECTS_MANIFEST_URL = new URL('manifest.json', EFFECTS_BASE_URL);

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder('utf-8', { fatal: false });
const utf8FatalDecoder = new TextDecoder('utf-8', { fatal: true });
const toBytes = (value) => (value instanceof Uint8Array ? value : new Uint8Array(value));

let effectsBundlePromise = null;

/**
 * Downloads the pre-built effects bundle (built alongside the web UI) once per session.
 * Returns a Map<string, Uint8Array> of relative file paths to their bytes.
 */
export function preloadEffectsBundle() {
  if (!effectsBundlePromise) {
    effectsBundlePromise = (async () => {
      try {
        const manifestResp = await fetch(EFFECTS_MANIFEST_URL);
        if (!manifestResp.ok) {
          throw new Error(`HTTP ${manifestResp.status} ${manifestResp.statusText}`);
        }
        const relPaths = await manifestResp.json();

        const entries = new Map();
        await Promise.all(relPaths.map(async (relPath) => {
          const resp = await fetch(new URL(relPath, EFFECTS_BASE_URL));
          if (!resp.ok) {
            throw new Error(`HTTP ${resp.status} ${resp.statusText} fetching "${relPath}"`);
          }
          entries.set(relPath, new Uint8Array(await resp.arrayBuffer()));
        }));

        log(`Loaded ${entries.size} file(s) from effects bundle.`, 'success');
        return entries;
      } catch (err) {
        log(`Could not load effects bundle from ${EFFECTS_BASE_URL}: ${err.message}`, 'error');
        return new Map();
      }
    })();
  }
  return effectsBundlePromise;
}

export const FIXTURE_PRESETS = {
  combo: {
    label: 'Matrix + Ring + Strip (Default)',
    fixtures: [
      {
        name: 'matrix',
        layout: {
          matrix2d: {
            width: 16,
            height: 12,
            origin: 'TopLeft',
            layout: 'RowMajor',
            wiring_order: 'Serpentine',
          },
        },
        spans: [
          { name: 'top-half', channel: 0, start: 0, length: 96 },
          { name: 'bottom-half', channel: 0, start: 96, length: 96 },
        ],
      },
      {
        name: 'ring',
        layout: { circular_array: { degrees: 360.0 } },
        spans: [
          {
            name: 'ring-leds',
            channel: 1,
            start: 0,
            length: 24,
            limit: {
              mode: 'rescale',
              limit: { r: 200, g: 200, b: 255 },
            },
          },
        ],
      },
      {
        name: 'strip',
        layout: { linear_array: {} },
        spans: [
          { name: 'left', channel: 2, start: 0, length: 16 },
          {
            name: 'right',
            channel: 2,
            start: 16,
            length: 16,
            limit: {
              mode: 'clamp',
              limit: { r: 180, g: 180, b: 180 },
            },
          },
        ],
      },
    ],
  },
  badge: {
    label: 'BLED Badge (50×12 Matrix)',
    fixtures: [
      {
        name: 'badge',
        layout: {
          matrix2d: {
            width: 50,
            height: 12,
            origin: 'TopLeft',
            layout: 'RowMajor',
            wiring_order: 'Serpentine',
          },
        },
        spans: [
          { name: 'ch0', channel: 0, start: 0, length: 150 },
          { name: 'ch1', channel: 1, start: 0, length: 150 },
          { name: 'ch2', channel: 2, start: 0, length: 150 },
          { name: 'ch3', channel: 3, start: 0, length: 150 },
        ],
      },
    ],
  },
  matrix16x16: {
    label: '16×16 Matrix',
    fixtures: [
      {
        name: 'panel',
        layout: {
          matrix2d: {
            width: 16,
            height: 16,
            origin: 'TopLeft',
            layout: 'RowMajor',
            wiring_order: 'Serpentine',
          },
        },
        spans: [
          { name: 'pixels', channel: 0, start: 0, length: 256 },
        ],
      },
    ],
  },
  rings: {
    label: 'Concentric Rings + Arc',
    fixtures: [
      {
        name: 'outer-ring',
        layout: { circular_array: { degrees: 360.0 } },
        spans: [{ name: 'outer', channel: 0, start: 0, length: 24 }],
      },
      {
        name: 'inner-ring',
        layout: { circular_array: { degrees: 360.0 } },
        spans: [{ name: 'inner', channel: 1, start: 0, length: 12 }],
      },
      {
        name: 'arch',
        layout: { circular_array: { degrees: 180.0 } },
        spans: [{ name: 'arc', channel: 2, start: 0, length: 16 }],
      },
    ],
  },
  onboard: {
    label: 'Onboard 4-LED Default',
    fixtures: [
      {
        name: 'onboard',
        layout: { linear_array: {} },
        spans: [
          { name: 'led', channel: 0, start: 0, length: 1 },
          { name: 'led', channel: 1, start: 0, length: 1 },
          { name: 'led', channel: 2, start: 0, length: 1 },
          { name: 'led', channel: 3, start: 0, length: 1 },
        ],
      },
    ],
  },
};

const DEFAULT_PLAYLIST = [
  { path: '/effects/matrix_text/matrix_text.wasm', duration: 15000 },
  { path: '/effects/matrix_game_of_life/matrix_game_of_life.wasm', duration: 15000 },
  { path: '/effects/matrix_colour_chase/matrix_colour_chase.wasm', duration: 10000 },
  { path: '/effects/span_colour_chase/fast.json', duration: 10000 },
  { path: '/effects/span_colour_chase/slow.json', duration: 10000 },
];

function normalizePath(path) {
  const raw = String(path ?? '').trim();
  if (!raw) return '/';
  const parts = raw.split('/');
  const resolved = [];
  for (const part of parts) {
    if (!part || part === '.') continue;
    if (part === '..') {
      resolved.pop();
    } else {
      resolved.push(part);
    }
  }
  return `/${resolved.join('/')}`;
}

function resolveRelativePath(baseFilePath, targetPath) {
  const target = String(targetPath ?? '').trim();
  if (!target) throw new Error('Target path cannot be empty');
  if (target.startsWith('/')) {
    return normalizePath(target);
  }
  const base = normalizePath(baseFilePath);
  const lastSlash = base.lastIndexOf('/');
  const dir = lastSlash <= 0 ? '/' : base.slice(0, lastSlash + 1);
  return normalizePath(`${dir}${target}`);
}

function hasExtension(path, ext) {
  const lower = String(path ?? '').toLowerCase();
  return lower.endsWith(`.${ext.toLowerCase()}`);
}

/**
 * Host runtime for a single BLED effect WebAssembly module in the browser.
 */
class SimEffectInstance {
  static async load(wasmBytes, fixturePostcardBytes, files = null) {
    const module = await WebAssembly.compile(toBytes(wasmBytes));
    const sections = WebAssembly.Module.customSections(module, EFFECT_MANIFEST_SECTION_NAME);
    if (sections.length === 0) {
      throw new Error(`Effect has no "${EFFECT_MANIFEST_SECTION_NAME}" custom section.`);
    }
    if (sections.length > 1) {
      throw new Error(`Effect has multiple "${EFFECT_MANIFEST_SECTION_NAME}" custom sections.`);
    }
    const manifestBytes = new Uint8Array(sections[0]);

    let memoryRef = null;
    const configBytes = toBytes(fixturePostcardBytes);
    let fileChunk = new Uint8Array(0);
    const maxPathLen = bled.max_path_len();
    const fileChunkSize = typeof bled.file_chunk_size === 'function' ? bled.file_chunk_size() : 512;

    const imports = {
      bled: {
        bled_fixture_config_size: () => configBytes.length | 0,
        bled_fixture_config_read: (dstPtr) => {
          if (!memoryRef) return -1;
          const start = dstPtr >>> 0;
          const end = start + configBytes.length;
          const mem = new Uint8Array(memoryRef.buffer);
          if (end > mem.length) return -1;
          mem.set(configBytes, start);
          return configBytes.length | 0;
        },
        bled_entropy: () => {
          const arr = new BigInt64Array(1);
          if (globalThis.crypto?.getRandomValues) {
            globalThis.crypto.getRandomValues(arr);
          } else {
            arr[0] = BigInt(Math.floor(Math.random() * Number.MAX_SAFE_INTEGER));
          }
          return arr[0];
        },
        bled_file_load_chunk: (pathPtr, pathLen, offset) => {
          fileChunk = new Uint8Array(0);
          if (!memoryRef) return -1;
          if ((offset | 0) < 0) return -2;
          const len = pathLen | 0;
          if (len <= 0 || len > maxPathLen) return -2;
          const start = pathPtr >>> 0;
          const end = start + len;
          const mem = new Uint8Array(memoryRef.buffer);
          if (end > mem.length) return -2;

          let pathStr;
          try {
            pathStr = utf8FatalDecoder.decode(mem.subarray(start, end));
          } catch (_) {
            return -2;
          }
          const resolved = pathStr.startsWith('/') ? pathStr : `/${pathStr}`;
          if (textEncoder.encode(resolved).length > maxPathLen) {
            return -2;
          }
          const norm = normalizePath(resolved);
          const fileBytes = files?.get(norm);
          if (!fileBytes) return -3;

          const byteOffset = offset >>> 0;
          if (byteOffset >= fileBytes.length) {
            return 0;
          }
          fileChunk = fileBytes.slice(byteOffset, Math.min(fileBytes.length, byteOffset + fileChunkSize));
          return fileChunk.length | 0;
        },
        bled_file_read_chunk: (dstPtr) => {
          if (!memoryRef) return -1;
          const start = dstPtr >>> 0;
          const end = start + fileChunk.length;
          const mem = new Uint8Array(memoryRef.buffer);
          if (end > mem.length) return -2;
          mem.set(fileChunk, start);
          return fileChunk.length | 0;
        },
      },
    };

    const instance = await WebAssembly.instantiate(module, imports);
    const exports = instance.exports;
    if (!(exports.memory instanceof WebAssembly.Memory)) {
      throw new Error('Effect module does not export linear memory.');
    }
    memoryRef = exports.memory;

    const requiredExports = [
      'bled_abi_version',
      'bled_init',
      'bled_next_frame_time',
      'bled_render',
      'bled_frame_ptr',
      'bled_frame_len',
      'bled_command_ptr',
      'bled_command_len',
      'bled_parameter_ptr',
      'bled_parameter_len',
    ];
    for (const fnName of requiredExports) {
      if (typeof exports[fnName] !== 'function') {
        throw new Error(`Effect module is missing required export "${fnName}".`);
      }
    }

    const expectedAbi = bled.abi_version();
    const version = exports.bled_abi_version() | 0;
    if (version !== expectedAbi) {
      throw new Error(`Unsupported effect ABI version: ${version} (expected ${expectedAbi}).`);
    }

    const initResult = exports.bled_init() | 0;
    if (initResult !== 0) {
      const reasons = {
        [-1]: 'OtherError',
        [-2]: 'ConfigParseError',
        [-3]: 'FrameBufferError',
      };
      throw new Error(`Effect initialization failed: ${reasons[initResult] ?? initResult}`);
    }

    return new SimEffectInstance(exports, manifestBytes);
  }

  constructor(exports, manifestBytes) {
    this.exports = exports;
    this.manifestBytes = manifestBytes;
    this.active = true;
  }

  _ensureActive() {
    if (!this.active) {
      throw new Error('Effect instance is inactive.');
    }
  }

  frameSize() {
    this._ensureActive();
    const len = this.exports.bled_frame_len() | 0;
    if (len < 0) {
      this.active = false;
      throw new Error('Invalid frame buffer length.');
    }
    return len;
  }

  readFrameData() {
    return this._readBuffer(this.exports.bled_frame_ptr, this.exports.bled_frame_len);
  }

  commandSize() {
    this._ensureActive();
    const len = this.exports.bled_command_len() | 0;
    if (len < 0) {
      this.active = false;
      throw new Error('Invalid command buffer length.');
    }
    return len;
  }

  readCommandData() {
    return this._readBuffer(this.exports.bled_command_ptr, this.exports.bled_command_len);
  }

  writeCommandData(bytes) {
    this._writeBuffer(this.exports.bled_command_ptr, this.exports.bled_command_len, bytes);
  }

  parameterSize() {
    this._ensureActive();
    const len = this.exports.bled_parameter_len() | 0;
    if (len < 0) {
      this.active = false;
      throw new Error('Invalid parameter buffer length.');
    }
    return len;
  }

  readParameterData() {
    return this._readBuffer(this.exports.bled_parameter_ptr, this.exports.bled_parameter_len);
  }

  writeParameterData(bytes) {
    this._writeBuffer(this.exports.bled_parameter_ptr, this.exports.bled_parameter_len, bytes);
  }

  nextFrameTime() {
    this._ensureActive();
    try {
      const timeMs = this.exports.bled_next_frame_time() | 0;
      if (timeMs < 0) {
        this.active = false;
        throw new Error(`Invalid next_frame_time: ${timeMs}`);
      }
      return timeMs;
    } catch (err) {
      this.active = false;
      throw err;
    }
  }

  render(timeMs) {
    this._ensureActive();
    try {
      const status = this.exports.bled_render(timeMs | 0) | 0;
      if (status !== -1 && status !== 0 && status !== 1) {
        this.active = false;
        throw new Error(`Invalid render result: ${status}`);
      }
      return status;
    } catch (err) {
      this.active = false;
      throw err;
    }
  }

  _readBuffer(ptrFn, lenFn) {
    this._ensureActive();
    const ptr = ptrFn() >>> 0;
    const len = lenFn() | 0;
    if (len < 0) {
      this.active = false;
      throw new Error('Effect returned negative buffer length.');
    }
    const mem = new Uint8Array(this.exports.memory.buffer);
    if (ptr + len > mem.length) {
      this.active = false;
      throw new Error('Effect buffer exceeds guest memory bounds.');
    }
    return mem.slice(ptr, ptr + len);
  }

  _writeBuffer(ptrFn, lenFn, bytes) {
    this._ensureActive();
    const data = toBytes(bytes);
    const ptr = ptrFn() >>> 0;
    const len = lenFn() | 0;
    if (len < 0 || data.length > len) {
      throw new Error(`Buffer write length (${data.length}) exceeds guest buffer size (${len}).`);
    }
    const mem = new Uint8Array(this.exports.memory.buffer);
    if (ptr + len > mem.length) {
      this.active = false;
      throw new Error('Effect buffer exceeds guest memory bounds.');
    }
    mem.set(data, ptr);
  }
}

/**
 * In-browser simulated BLED device.
 * Implements the same device API as BleDevice and SerialDevice.
 */
export class SimulatedDevice extends EventTarget {
  static get isSupported() {
    return true;
  }

  constructor(name = null) {
    super();
    const num = ++nextSimulatorId;
    this.simId = `simulator:${num}`;
    this.isSimulator = true;
    this.connected = false;
    this.deviceName = name || (num === 1 ? 'bled-sim' : `bled-sim-${num}`);

    this.files = new Map();
    this.config = null;
    this.configError = null;
    this._fixturesPostcard = new Uint8Array(0);

    this.ledBuffer = new Uint8Array(LED_MEMORY);
    this.ledBufferSize = 0;

    this._activeEffectPath = '';
    this._effectInstance = null;

    this._activePlaylist = null; // { path, entries, position, entryStartedAtMs }

    this.running = true;
    this.speed = 1.0;
    this.applyBrightnessLimits = true;
    this._virtualTimeMs = 0;
    this._lastWallTimeMs = null;
    this._nextEffectFrameMs = 0;
    this._effectFailure = null;
    this._lastEffectDelayMs = 0;
    this._rafId = null;
    this._createdAtMs = performance.now();
    this.frameCount = 0;
  }

  get id() {
    return this.simId;
  }

  get isConnected() {
    return this.connected;
  }

  get displayName() {
    return this.deviceName || this.config?.name || 'Simulator';
  }

  get virtualTimeMs() {
    return Math.floor(this._virtualTimeMs);
  }

  get activeEffectPath() {
    return this._activeEffectPath;
  }

  get activePlaylistInfo() {
    if (!this._activePlaylist) return null;
    return {
      path: this._activePlaylist.path,
      position: this._activePlaylist.position,
    };
  }

  _log(message, level = 'info') {
    log(`[${this.displayName}] ${message}`, level);
  }

  async connect() {
    this._initDefaultFilesystem();
    await this._loadBundledEffects();
    this.connected = true;
    await this.loadConfig(true);

    // Load default effect if bundled, otherwise leave idle
    const defaultEffect = '/effects/matrix_text/matrix_text.wasm';
    if (this.files.has(defaultEffect)) {
      try {
        await this.writeActiveEffect(defaultEffect);
      } catch (_) {
        // Ignore if default effect cannot load
      }
    }

    this._startLoop();
    this._log('Simulated device started.', 'success');
    this.dispatchEvent(new CustomEvent('ready'));
  }

  disconnect() {
    if (!this.connected) return;
    this._stopLoop();
    this.connected = false;
    this._effectInstance = null;
    this._activeEffectPath = '';
    this._activePlaylist = null;
    this._log('Simulator stopped.');
    this.dispatchEvent(new CustomEvent('disconnected'));
  }

  _initDefaultFilesystem() {
    this._setFileText('/device-name.txt', `${this.deviceName}\n`);
    this._setFileText('/ble-passkey.txt', '123456\n');
    this._setFileText(
      '/fixtures.json',
      `${JSON.stringify(FIXTURE_PRESETS.combo.fixtures, null, 2)}\n`,
    );
    this._setFileText(
      '/playlist.json',
      `${JSON.stringify(DEFAULT_PLAYLIST, null, 2)}\n`,
    );
  }

  _setFileText(path, text) {
    this.files.set(normalizePath(path), textEncoder.encode(text));
  }

  async _loadBundledEffects() {
    const entries = await preloadEffectsBundle();
    for (const [relPath, buf] of entries.entries()) {
      const targetPath = normalizePath(`/effects/${relPath}`);
      this.files.set(targetPath, buf.slice());
    }
  }

  // --- Simulation Playback Controls ---

  setRunning(running) {
    const next = Boolean(running);
    if (this.running === next) return;
    this.running = next;
    this._lastWallTimeMs = performance.now();
    this.dispatchEvent(new CustomEvent('state'));
  }

  toggleRunning() {
    this.setRunning(!this.running);
  }

  setSpeed(multiplier) {
    const val = Number(multiplier);
    if (Number.isFinite(val) && val > 0) {
      this.speed = val;
      this.dispatchEvent(new CustomEvent('state'));
    }
  }

  setBrightnessLimiting(enabled) {
    this.applyBrightnessLimits = Boolean(enabled);
    this.dispatchEvent(new CustomEvent('frame'));
    this.dispatchEvent(new CustomEvent('state'));
  }

  async stepFrame(stepMs = null) {
    this.setRunning(false);
    if (this._effectInstance) {
      let targetMs = this._virtualTimeMs;
      try {
        const desired = this._effectInstance.nextFrameTime();
        if (stepMs != null) {
          targetMs = Math.floor(this._virtualTimeMs + stepMs);
        } else if (desired > this._virtualTimeMs) {
          targetMs = desired;
        } else {
          targetMs = Math.floor(this._virtualTimeMs + 16);
        }
      } catch (_) {
        targetMs = Math.floor(this._virtualTimeMs + (stepMs ?? 16));
      }
      this._virtualTimeMs = targetMs;
      this._renderEffectAt(Math.floor(this._virtualTimeMs), true);
    } else {
      this._virtualTimeMs += stepMs ?? DEFAULT_FRAME_INTERVAL_MS;
      this.dispatchEvent(new CustomEvent('state'));
    }
  }

  async resetSimulation() {
    this._virtualTimeMs = 0;
    this._nextEffectFrameMs = 0;
    this._lastWallTimeMs = performance.now();
    this.frameCount = 0;
    this.ledBuffer.fill(0);
    if (this._activePlaylist) {
      const playlistPath = this._activePlaylist.path;
      await this.writeActivePlaylist(playlistPath);
    } else if (this._activeEffectPath) {
      const effectPath = this._activeEffectPath;
      await this.writeActiveEffect(effectPath);
    } else {
      this.dispatchEvent(new CustomEvent('frame'));
      this.dispatchEvent(new CustomEvent('state'));
    }
  }

  _startLoop() {
    this._stopLoop();
    this._lastWallTimeMs = performance.now();
    const tick = (now) => {
      if (!this.connected) return;
      const dt = Math.max(0, now - (this._lastWallTimeMs ?? now));
      this._lastWallTimeMs = now;

      if (this.running) {
        this._virtualTimeMs += dt * this.speed;
        this._tickSimulation(Math.floor(this._virtualTimeMs));
      }

      this._rafId = requestAnimationFrame(tick);
    };
    this._rafId = requestAnimationFrame(tick);
  }

  _stopLoop() {
    if (this._rafId !== null) {
      cancelAnimationFrame(this._rafId);
      this._rafId = null;
    }
  }

  _tickSimulation(nowMs) {
    // Check playlist duration
    if (this._activePlaylist && this._activePlaylist.position != null) {
      const entry = this._activePlaylist.entries[this._activePlaylist.position];
      if (entry && entry.duration != null) {
        const elapsed = nowMs - this._activePlaylist.entryStartedAtMs;
        if (elapsed >= Number(entry.duration)) {
          this._advancePlaylist();
          return;
        }
      }
    }

    if (!this._effectInstance) return;

    if (nowMs >= this._nextEffectFrameMs) {
      this._renderEffectAt(nowMs, false);
    }
  }

  _renderEffectAt(nowMs, forceRender = false) {
    if (!this._effectInstance) return;

    let failureMode = 'NextFrameTime';
    try {
      const nextTime = this._effectInstance.nextFrameTime();
      if (!forceRender && nowMs < nextTime) {
        this._nextEffectFrameMs = nextTime;
        return;
      }

      const targetMs = Math.max(nowMs, nextTime);
      failureMode = 'Render';
      const result = this._effectInstance.render(targetMs);
      if (result === 1) {
        // RenderResult::Changed
        failureMode = 'FrameBuffer';
        const frameSize = this._effectInstance.frameSize();
        if (frameSize !== this.ledBufferSize) {
          throw new Error(
            `Effect frame size (${frameSize} B) does not match configured LED buffer size (${this.ledBufferSize} B).`,
          );
        }
        const frameData = this._effectInstance.readFrameData();
        this.ledBuffer.set(frameData.subarray(0, this.ledBufferSize), 0);
        this.frameCount++;
        this.dispatchEvent(new CustomEvent('frame'));
      } else if (result === -1) {
        throw new Error('Effect returned RenderResult::Error.');
      }

      failureMode = 'NextFrameTime';
      const upcoming = this._effectInstance.nextFrameTime();
      this._nextEffectFrameMs = Math.max(targetMs + 1, upcoming);
      this._lastEffectDelayMs = Math.max(0, this._nextEffectFrameMs - nowMs);
      this.dispatchEvent(new CustomEvent('state'));
    } catch (err) {
      this._effectFailure = failureMode;
      this._log(`Active effect failed: ${err.message}`, 'error');
      this._effectInstance = null;
      this._activeEffectPath = '';
      this.dispatchEvent(new CustomEvent('state'));
      if (this._activePlaylist) {
        this._handlePlaylistEntryFailure();
      }
    }
  }

  // --- Device Info & Configuration ---

  async readDeviceInfo() {
    const nameBytes = this.files.get('/device-name.txt');
    if (nameBytes) {
      const parsedName = textDecoder.decode(nameBytes).trim();
      if (parsedName && parsedName.length <= bled.max_name_len()) {
        this.deviceName = parsedName;
      }
    }
    const info = {
      name: this.deviceName,
      git_revision: `${bled.git_revision()} (sim)`,
      api_version: bled.api_version(),
      effect_abi_version: bled.abi_version(),
      boot_reason: 'Simulator',
      uptime_ms: Math.floor(performance.now() - this._createdAtMs),
      led_buffer_capacity: LED_MEMORY,
      channel_count: CHANNEL_COUNT,
    };
    return info;
  }

  async rebootDevice() {
    this._log('Rebooting simulated device...');
    await this.loadConfig(true);
    if (this.files.has('/playlist.json')) {
      try {
        const playlist = bled.decode_playlist(this.files.get('/playlist.json'));
        if (Array.isArray(playlist) && playlist.length > 0) {
          await this.writeActivePlaylist('/playlist.json');
        }
      } catch (_) {
        // Ignore invalid default playlist on reboot
      }
    }
    this._log('Simulated device rebooted.', 'success');
  }

  async loadConfig(reloadOnDevice = false) {
    this.configError = null;
    try {
      if (reloadOnDevice) {
        await this.reloadFixtures();
      }
      const bytes = await this.readFixtures();
      this.config = normaliseConfig(bled.decode_fixtures(bytes), this.deviceName);
      this._log(`Loaded ${this.config.fixtures.length} fixture(s) for "${this.displayName}".`, 'success');
    } catch (error) {
      this.config = null;
      this.configError = error?.message ?? String(error);
      this._log(`Could not load fixtures: ${this.configError}`, 'error');
    }
    this.dispatchEvent(new CustomEvent('config'));
    this.dispatchEvent(new CustomEvent('frame'));
  }

  async statFixtures() {
    return { size: this._fixturesPostcard.length };
  }

  async readFixtures(onProgress = null) {
    if (onProgress) onProgress(100);
    return this._fixturesPostcard.slice();
  }

  async reloadFixtures() {
    const rawBytes = this.files.get('/fixtures.json');
    if (!rawBytes) {
      throw new Error('"/fixtures.json" not found in simulated SD card.');
    }
    const postcardBytes = bled.validate_and_encode_fixtures(rawBytes);
    this._fixturesPostcard = toBytes(postcardBytes).slice();

    const decoded = normaliseConfig(bled.decode_fixtures(this._fixturesPostcard), this.deviceName);
    const totalChannelPixels = decoded.channelLengths.reduce((sum, len) => sum + len, 0);
    this.ledBufferSize = totalChannelPixels * 3;
    this.ledBuffer.fill(0);
    this.config = decoded;

    // Reload active effect against the updated fixtures configuration
    if (this._activeEffectPath) {
      const currentPath = this._activeEffectPath;
      try {
        await this._activateEffectDirect(currentPath);
      } catch (err) {
        this._log(`Failed to reload effect "${currentPath}" after fixture update: ${err.message}`, 'error');
        if (this._activePlaylist) {
          await this._handlePlaylistEntryFailure();
        }
      }
    }
  }

  async applyFixturePreset(presetKey) {
    const preset = FIXTURE_PRESETS[presetKey];
    if (!preset) throw new Error(`Unknown fixture preset "${presetKey}"`);
    const json = `${JSON.stringify(preset.fixtures, null, 2)}\n`;
    await this.writeFile('/fixtures.json', textEncoder.encode(json));
    await this.loadConfig(true);
  }

  // --- Virtual SD Card File Operations ---

  async statFile(path) {
    const norm = normalizePath(path);
    const data = this.files.get(norm);
    if (!data) {
      throw new Error(`File not found: "${norm}"`);
    }
    return { size: data.length };
  }

  async readFile(path, onProgress = null) {
    const norm = normalizePath(path);
    const data = this.files.get(norm);
    if (!data) {
      throw new Error(`File not found: "${norm}"`);
    }
    if (onProgress) onProgress(100);
    return data.slice();
  }

  async writeFile(path, data, onProgress = null) {
    const norm = normalizePath(path);
    if (norm === '/' || norm.endsWith('/')) {
      throw new Error(`Invalid file path: "${path}"`);
    }
    const bytes = toBytes(data).slice();
    this.files.set(norm, bytes);
    if (onProgress) onProgress(100);
    this._log(`Wrote ${bytes.length} bytes to "${norm}".`, 'success');
    this.dispatchEvent(new CustomEvent('files'));
  }

  async deleteFile(path) {
    const norm = normalizePath(path);
    if (!this.files.delete(norm)) {
      throw new Error(`File not found: "${norm}"`);
    }
    this._log(`Deleted "${norm}".`, 'success');
    this.dispatchEvent(new CustomEvent('files'));
  }

  async deleteDirectory(path) {
    const norm = normalizePath(path);
    const prefix = norm === '/' ? '/' : `${norm}/`;
    let deleted = false;
    for (const filePath of [...this.files.keys()]) {
      if (filePath === norm || filePath.startsWith(prefix)) {
        this.files.delete(filePath);
        deleted = true;
      }
    }
    if (!deleted) {
      throw new Error(`Directory not found: "${norm}"`);
    }
    this._log(`Deleted "${norm}".`, 'success');
    this.dispatchEvent(new CustomEvent('files'));
  }

  async listDirectory(path = '/', onProgress = null) {
    const dir = normalizePath(path || '/');
    const prefix = dir === '/' ? '/' : `${dir}/`;
    const entriesMap = new Map();

    for (const [filePath, bytes] of this.files.entries()) {
      if (!filePath.startsWith(prefix)) continue;
      const remainder = filePath.slice(prefix.length);
      if (!remainder) continue;
      const slashIdx = remainder.indexOf('/');
      if (slashIdx === -1) {
        entriesMap.set(remainder, {
          name: remainder,
          kind: { File: { size: bytes.length } },
        });
      } else {
        const dirName = remainder.slice(0, slashIdx);
        if (!entriesMap.has(dirName)) {
          entriesMap.set(dirName, {
            name: dirName,
            kind: 'Directory',
          });
        }
      }
    }

    const entries = [...entriesMap.values()];
    if (onProgress) onProgress(entries.length);
    return entries;
  }

  // --- Effects & Buffers ---

  async readActiveEffect() {
    return this._activeEffectPath || '';
  }

  async readEffectStatus() {
    return {
      running: Boolean(this._effectInstance),
      failure: this._effectFailure,
      last_delay_ms: this._lastEffectDelayMs,
    };
  }

  async writeActiveEffect(path) {
    this._activePlaylist = null;
    await this._activateEffectDirect(path);
    this.dispatchEvent(new CustomEvent('state'));
  }

  async _activateEffectDirect(path) {
    this._effectInstance = null;
    this._activeEffectPath = '';

    const trimmed = String(path ?? '').trim();
    if (!trimmed) {
      this._log('Unloaded active effect.', 'success');
      return;
    }

    this._effectFailure = null;
    this._lastEffectDelayMs = 0;
    let norm;
    let instance;
    try {
      norm = normalizePath(trimmed);
      if (hasExtension(norm, 'wasm')) {
        instance = await this._loadEffectWasm(norm);
      } else if (hasExtension(norm, 'json')) {
        instance = await this._loadEffectPreset(norm);
      } else {
        throw new Error(`Unsupported effect file extension for "${norm}" (expected .wasm or .json).`);
      }
    } catch (error) {
      this._effectFailure = 'Load';
      throw error;
    }

    this._effectInstance = instance;
    this._activeEffectPath = norm;
    this._nextEffectFrameMs = 0;
    this._log(`Loaded effect "${norm}".`, 'success');

    // Render initial frame right away so the LED display updates immediately
    this._renderEffectAt(Math.floor(this._virtualTimeMs), true);
  }

  async _loadEffectWasm(modulePath) {
    const wasmBytes = this.files.get(modulePath);
    if (!wasmBytes) {
      throw new Error(`Effect WASM module "${modulePath}" not found.`);
    }
    return SimEffectInstance.load(wasmBytes, this._fixturesPostcard, this.files);
  }

  async _loadEffectPreset(presetPath) {
    const presetBytes = this.files.get(presetPath);
    if (!presetBytes) {
      throw new Error(`Effect preset "${presetPath}" not found.`);
    }
    const preset = bled.decode_effect_preset(presetBytes);
    const modulePath = resolveRelativePath(presetPath, preset.module);
    const instance = await this._loadEffectWasm(modulePath);
    if (preset.command?.length) {
      instance.writeCommandData(new Uint8Array(preset.command));
    }
    if (preset.parameters?.length) {
      instance.writeParameterData(new Uint8Array(preset.parameters));
    }
    return instance;
  }

  async readEffectManifest() {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    return bled.decode_effect_manifest(this._effectInstance.manifestBytes);
  }

  async readEffectCommandLength() {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    return this._effectInstance.commandSize();
  }

  async readEffectCommand() {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    return this._effectInstance.readCommandData();
  }

  async writeEffectCommand(bytes) {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    this._effectInstance.writeCommandData(bytes);
    if (!this.running) {
      this._renderEffectAt(Math.floor(this._virtualTimeMs), true);
    } else {
      this._nextEffectFrameMs = 0;
    }
    this.dispatchEvent(new CustomEvent('state'));
  }

  async readEffectParameterLength() {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    return this._effectInstance.parameterSize();
  }

  async readEffectParameters() {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    return this._effectInstance.readParameterData();
  }

  async writeEffectParameters(bytes) {
    if (!this._effectInstance) {
      throw new Error('No active effect loaded.');
    }
    this._effectInstance.writeParameterData(bytes);
    if (!this.running) {
      this._renderEffectAt(Math.floor(this._virtualTimeMs), true);
    } else {
      this._nextEffectFrameMs = 0;
    }
    this.dispatchEvent(new CustomEvent('state'));
  }

  // --- Playlists ---

  async readActivePlaylist() {
    if (!this._activePlaylist) return null;
    return {
      path: this._activePlaylist.path,
      position: this._activePlaylist.position,
    };
  }

  async writeActivePlaylist(path) {
    const trimmed = String(path ?? '').trim();
    if (!trimmed) {
      this._activePlaylist = null;
      await this._activateEffectDirect('');
      this._log('Unloaded active playlist.', 'success');
      this.dispatchEvent(new CustomEvent('state'));
      return;
    }

    const norm = normalizePath(trimmed);
    const rawBytes = this.files.get(norm);
    if (!rawBytes) {
      throw new Error(`Playlist file "${norm}" not found.`);
    }
    const decoded = bled.decode_playlist(rawBytes);
    const entries = Array.isArray(decoded) ? decoded.map((e) => ({ ...e })) : [];

    this._activePlaylist = {
      path: norm,
      entries,
      position: null,
      entryStartedAtMs: Math.floor(this._virtualTimeMs),
    };
    await this._activateEffectDirect('');
    if (entries.length > 0) {
      await this._loadPlaylistEntryAt(0);
    }
    this._log(`Loaded playlist "${norm}" (${entries.length} entries).`, 'success');
    this.dispatchEvent(new CustomEvent('state'));
  }

  async readPlaylist() {
    if (!this._activePlaylist) {
      throw new Error('No active playlist loaded.');
    }
    return this._activePlaylist.entries.map((entry) => ({ ...entry }));
  }

  async skipPlaylistEntry(offset = 1) {
    if (!this._activePlaylist || this._activePlaylist.entries.length === 0) return;
    const len = this._activePlaylist.entries.length;
    const current = this._activePlaylist.position ?? 0;
    const next = (((current + offset) % len) + len) % len;
    await this._loadPlaylistEntryAt(next);
    this.dispatchEvent(new CustomEvent('state'));
  }

  async _loadPlaylistEntryAt(targetIndex) {
    let idx = targetIndex;
    while (this._activePlaylist && this._activePlaylist.entries.length > 0) {
      const len = this._activePlaylist.entries.length;
      const index = ((idx % len) + len) % len;
      const entry = this._activePlaylist.entries[index];
      const playlistPath = this._activePlaylist.path;

      try {
        const resolved = resolveRelativePath(playlistPath, entry.path);
        await this._activateEffectDirect(resolved);
        if (this._activePlaylist) {
          this._activePlaylist.position = index;
          this._activePlaylist.entryStartedAtMs = Math.floor(this._virtualTimeMs);
        }
        this.dispatchEvent(new CustomEvent('state'));
        return;
      } catch (err) {
        this._log(
          `Failed to load playlist entry ${index} ("${entry.path}"): ${err.message}. Removing from active playlist.`,
          'error',
        );
        const nextIdx = this._removeFailedPlaylistEntry(index);
        if (nextIdx == null) {
          await this._activateEffectDirect('');
          this.dispatchEvent(new CustomEvent('state'));
          return;
        }
        idx = nextIdx;
      }
    }
  }

  _removeFailedPlaylistEntry(index) {
    if (!this._activePlaylist || index < 0 || index >= this._activePlaylist.entries.length) {
      return null;
    }
    const [removed] = this._activePlaylist.entries.splice(index, 1);
    const remainingLen = this._activePlaylist.entries.length;
    if (remainingLen === 0) {
      this._activePlaylist = null;
      return null;
    }
    const after = removed?.after;
    if (after === 'random') {
      return Math.floor(Math.random() * remainingLen);
    }
    const shift = typeof after === 'object' && after !== null && 'shift' in after
      ? Number(after.shift)
      : 1;
    const adjusted = shift > 0 ? shift - 1 : shift;
    return (((index + adjusted) % remainingLen) + remainingLen) % remainingLen;
  }

  async _handlePlaylistEntryFailure() {
    if (!this._activePlaylist || this._activePlaylist.position == null) return;
    const index = this._activePlaylist.position;
    const nextIdx = this._removeFailedPlaylistEntry(index);
    if (nextIdx != null) {
      await this._loadPlaylistEntryAt(nextIdx);
    } else {
      await this._activateEffectDirect('');
      this.dispatchEvent(new CustomEvent('state'));
    }
  }

  async _advancePlaylist() {
    if (!this._activePlaylist || this._activePlaylist.position == null) return;
    const entries = this._activePlaylist.entries;
    const len = entries.length;
    if (len === 0) return;

    const current = this._activePlaylist.position;
    const entry = entries[current];
    const after = entry?.after;
    let nextIndex;
    if (after === 'random') {
      nextIndex = Math.floor(Math.random() * len);
    } else {
      const shift = typeof after === 'object' && after !== null && 'shift' in after
        ? Number(after.shift)
        : 1;
      nextIndex = (((current + shift) % len) + len) % len;
    }
    await this._loadPlaylistEntryAt(nextIndex);
  }

  // --- Direct LED Buffer & Pixel Operations ---

  async setSpanPixels(channel, start, count, r, g, b, autoCommit = true) {
    await this._writeSpanPixels(channel, start, count, r, g, b);
    if (autoCommit) await this.commit();
  }

  async _writeSpanPixels(channel, start, count, r, g, b) {
    const channelOffset = this.config?.channelOffsets?.[channel] ?? 0;
    const byteOffset = channelOffset + start * 3;
    const rawData = new Uint8Array(count * 3);
    for (let i = 0; i < count; i++) {
      const index = i * 3;
      rawData[index] = r;
      rawData[index + 1] = g;
      rawData[index + 2] = b;
    }
    await this.writeBuffer(byteOffset, rawData);
    this._log(`Updated LED buffer for Ch ${channel}.`, 'success');
  }

  async setFixturePixels(fixtureIndex, start, count, r, g, b, autoCommit = true) {
    const fixture = this.config?.fixtures?.[fixtureIndex];
    if (!fixture) throw new Error(`Fixture index ${fixtureIndex} not found in config`);

    let remainingStart = start;
    let remainingCount = count;
    for (const span of fixture.spans) {
      if (remainingCount <= 0) break;
      if (remainingStart >= span.length) {
        remainingStart -= span.length;
        continue;
      }
      const spanStart = span.start + remainingStart;
      const spanCount = Math.min(remainingCount, span.length - remainingStart);
      remainingStart = 0;
      remainingCount -= spanCount;
      await this._writeSpanPixels(span.channel, spanStart, spanCount, r, g, b);
    }
    if (autoCommit) await this.commit();
  }

  async setChannelPixels(channel, start, count, r, g, b, autoCommit = true) {
    await this._writeSpanPixels(channel, start, count, r, g, b);
    if (autoCommit) await this.commit();
  }

  async commit() {
    this.frameCount++;
    this.dispatchEvent(new CustomEvent('frame'));
  }

  async commitChannels(_channels = []) {
    await this.commit();
  }

  async readBufferInfo() {
    return {
      capacity: LED_MEMORY,
      size: this.ledBufferSize,
    };
  }

  async readBuffer(size, onProgress = null) {
    return this.readBufferRange(0, size, onProgress);
  }

  async readBufferRange(offset, size, onProgress = null) {
    const start = Math.max(0, Number(offset) || 0);
    const end = Math.min(this.ledBufferSize, start + (Number(size) || 0));
    if (onProgress) onProgress(100);
    return this.ledBuffer.slice(start, end);
  }

  async writeBuffer(offset, rawData, onProgress = null) {
    const bytes = toBytes(rawData);
    const start = Math.max(0, Number(offset) || 0);
    if (start + bytes.length > LED_MEMORY) {
      throw new Error('Buffer write exceeds LED buffer capacity.');
    }
    this.ledBuffer.set(bytes, start);
    if (onProgress) onProgress(100);
  }
}
