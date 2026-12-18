import * as bled from '../../pkg/bled_wasm.js';
import { escapeHtml } from '../utils/formatters.js';
import { log } from '../services/logger.js';

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder('utf-8', { fatal: false });

const bytesToHex = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join(' ');

function parseHex(text) {
  const normalized = text.trim().replace(/0x/gi, '').replace(/[\s,:_-]+/g, '');
  if (!normalized) return new Uint8Array(0);
  if (!/^[0-9a-f]+$/i.test(normalized) || normalized.length % 2 !== 0) {
    throw new Error('Enter hexadecimal bytes, for example: 01 02 ff.');
  }
  return Uint8Array.from(normalized.match(/.{2}/g), (byte) => Number.parseInt(byte, 16));
}

function rgbToHex(r, g, b) {
  return `#${[r, g, b].map((c) => Number(c).toString(16).padStart(2, '0')).join('')}`;
}

function parseRgbHex(text, label = 'Colour') {
  const cleaned = text.trim().replace(/^#/, '');
  if (!/^[0-9a-f]{6}$/i.test(cleaned)) {
    throw new Error(`${label}: enter a 6-digit hex colour such as #ff6400.`);
  }
  return [
    Number.parseInt(cleaned.slice(0, 2), 16),
    Number.parseInt(cleaned.slice(2, 4), 16),
    Number.parseInt(cleaned.slice(4, 6), 16),
  ];
}

const INT_FIELD_SPECS = {
  U8: {
    bytes: 1,
    min: 0,
    max: 255,
    read: (view, offset) => view.getUint8(offset),
    write: (view, offset, value) => view.setUint8(offset, value),
  },
  I8: {
    bytes: 1,
    min: -128,
    max: 127,
    read: (view, offset) => view.getInt8(offset),
    write: (view, offset, value) => view.setInt8(offset, value),
  },
  U16: {
    bytes: 2,
    min: 0,
    max: 65535,
    read: (view, offset) => view.getUint16(offset, true),
    write: (view, offset, value) => view.setUint16(offset, value, true),
  },
  I16: {
    bytes: 2,
    min: -32768,
    max: 32767,
    read: (view, offset) => view.getInt16(offset, true),
    write: (view, offset, value) => view.setInt16(offset, value, true),
  },
  U32: {
    bytes: 4,
    min: 0,
    max: 4294967295,
    read: (view, offset) => view.getUint32(offset, true),
    write: (view, offset, value) => view.setUint32(offset, value, true),
  },
  I32: {
    bytes: 4,
    min: -2147483648,
    max: 2147483647,
    read: (view, offset) => view.getInt32(offset, true),
    write: (view, offset, value) => view.setInt32(offset, value, true),
  },
};

function fieldLabel(field, index) {
  return field.name || `Field ${index + 1}`;
}

function getAlignedByteOffset(buffer, field, byteLength, label) {
  const bitOffset = Number(field.bit_offset ?? 0);
  if (bitOffset % 8 !== 0) {
    throw new Error(`${label}: bit offset ${bitOffset} is not byte-aligned.`);
  }
  const byteOffset = bitOffset / 8;
  if (byteOffset < 0 || byteOffset + byteLength > buffer.length) {
    throw new Error(`${label}: field at byte ${byteOffset} (${byteLength} B) exceeds buffer length (${buffer.length} B).`);
  }
  return byteOffset;
}

function readFieldFromBuffer(buffer, field, index = 0) {
  const label = fieldLabel(field, index);
  const ty = field.ty;

  if (ty === 'Bool') {
    const bitOffset = Number(field.bit_offset ?? 0);
    const byteIndex = Math.floor(bitOffset / 8);
    const bitIndex = bitOffset % 8;
    if (byteIndex < 0 || byteIndex >= buffer.length) {
      throw new Error(`${label}: bit ${bitOffset} exceeds buffer length (${buffer.length} B).`);
    }
    return (buffer[byteIndex] & (1 << bitIndex)) !== 0;
  }

  if (typeof ty === 'string' && ty in INT_FIELD_SPECS) {
    const spec = INT_FIELD_SPECS[ty];
    const byteOffset = getAlignedByteOffset(buffer, field, spec.bytes, label);
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    return spec.read(view, byteOffset);
  }

  if (ty === 'F32') {
    const byteOffset = getAlignedByteOffset(buffer, field, 4, label);
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    const raw = view.getFloat32(byteOffset, true);
    return Number.isFinite(raw) ? Number(raw.toPrecision(7)) : raw;
  }

  if (ty === 'Rgb8') {
    const byteOffset = getAlignedByteOffset(buffer, field, 3, label);
    return rgbToHex(buffer[byteOffset], buffer[byteOffset + 1], buffer[byteOffset + 2]);
  }

  if (ty?.Utf8) {
    const maxBytes = Number(ty.Utf8.max_bytes ?? 0);
    const byteOffset = getAlignedByteOffset(buffer, field, maxBytes, label);
    const slice = buffer.subarray(byteOffset, byteOffset + maxBytes);
    const nulIndex = slice.indexOf(0);
    const content = nulIndex === -1 ? slice : slice.subarray(0, nulIndex);
    return textDecoder.decode(content);
  }

  if (ty?.Bytes) {
    const len = Number(ty.Bytes.len ?? 0);
    const byteOffset = getAlignedByteOffset(buffer, field, len, label);
    return bytesToHex(buffer.subarray(byteOffset, byteOffset + len));
  }

  if (ty?.Enum) {
    const byteOffset = getAlignedByteOffset(buffer, field, 1, label);
    return buffer[byteOffset];
  }

  throw new Error(`${label}: unsupported field type.`);
}

function writeFieldToBuffer(buffer, field, rawValue, index = 0) {
  const label = fieldLabel(field, index);
  const ty = field.ty;

  if (ty === 'Bool') {
    const bitOffset = Number(field.bit_offset ?? 0);
    const byteIndex = Math.floor(bitOffset / 8);
    const bitIndex = bitOffset % 8;
    if (byteIndex < 0 || byteIndex >= buffer.length) {
      throw new Error(`${label}: bit ${bitOffset} exceeds buffer length (${buffer.length} B).`);
    }
    if (rawValue) {
      buffer[byteIndex] |= 1 << bitIndex;
    } else {
      buffer[byteIndex] &= ~(1 << bitIndex);
    }
    return;
  }

  if (typeof ty === 'string' && ty in INT_FIELD_SPECS) {
    const spec = INT_FIELD_SPECS[ty];
    const byteOffset = getAlignedByteOffset(buffer, field, spec.bytes, label);
    const text = String(rawValue ?? '').trim();
    if (!text || !/^[+-]?\d+$/.test(text)) {
      throw new Error(`${label}: enter a whole number between ${spec.min} and ${spec.max}.`);
    }
    const parsed = Number(text);
    if (!Number.isSafeInteger(parsed) || parsed < spec.min || parsed > spec.max) {
      throw new Error(`${label}: value must be between ${spec.min} and ${spec.max}.`);
    }
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    spec.write(view, byteOffset, parsed);
    return;
  }

  if (ty === 'F32') {
    const byteOffset = getAlignedByteOffset(buffer, field, 4, label);
    const text = String(rawValue ?? '').trim();
    const parsed = Number(text);
    if (!text || !Number.isFinite(parsed)) {
      throw new Error(`${label}: enter a valid floating-point number.`);
    }
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    view.setFloat32(byteOffset, parsed, true);
    return;
  }

  if (ty === 'Rgb8') {
    const byteOffset = getAlignedByteOffset(buffer, field, 3, label);
    const [r, g, b] = parseRgbHex(String(rawValue ?? ''), label);
    buffer[byteOffset] = r;
    buffer[byteOffset + 1] = g;
    buffer[byteOffset + 2] = b;
    return;
  }

  if (ty?.Utf8) {
    const maxBytes = Number(ty.Utf8.max_bytes ?? 0);
    const byteOffset = getAlignedByteOffset(buffer, field, maxBytes, label);
    const encoded = textEncoder.encode(String(rawValue ?? ''));
    if (encoded.length > maxBytes) {
      throw new Error(`${label}: text is ${encoded.length} UTF-8 bytes, maximum is ${maxBytes} bytes.`);
    }
    const slot = buffer.subarray(byteOffset, byteOffset + maxBytes);
    slot.fill(0);
    slot.set(encoded);
    return;
  }

  if (ty?.Bytes) {
    const len = Number(ty.Bytes.len ?? 0);
    const byteOffset = getAlignedByteOffset(buffer, field, len, label);
    let parsed;
    try {
      parsed = parseHex(String(rawValue ?? ''));
    } catch (error) {
      throw new Error(`${label}: ${error.message}`);
    }
    if (parsed.length !== len) {
      throw new Error(`${label}: expected exactly ${len} byte(s), got ${parsed.length}.`);
    }
    buffer.set(parsed, byteOffset);
    return;
  }

  if (ty?.Enum) {
    const byteOffset = getAlignedByteOffset(buffer, field, 1, label);
    const parsed = Number.parseInt(String(rawValue ?? ''), 10);
    if (!Number.isInteger(parsed) || parsed < 0 || parsed > 255) {
      throw new Error(`${label}: invalid enum value.`);
    }
    buffer[byteOffset] = parsed;
    return;
  }

  throw new Error(`${label}: unsupported field type.`);
}

function joinPath(dir, name) {
  return `${dir.replace(/\/+$/, '')}/${name.replace(/^\/+/, '')}` || `/${name}`;
}

function parentDir(path) {
  const normalized = String(path ?? '').replace(/\/+$/, '');
  const lastSlash = normalized.lastIndexOf('/');
  if (lastSlash <= 0) return '/';
  return normalized.slice(0, lastSlash);
}

function baseName(path) {
  const normalized = String(path ?? '').replace(/\/+$/, '');
  const lastSlash = normalized.lastIndexOf('/');
  return lastSlash === -1 ? normalized : normalized.slice(lastSlash + 1);
}

function resolveRelativePath(baseFilePath, targetPath) {
  const target = String(targetPath ?? '').trim();
  if (target.startsWith('/')) return target;
  const lastSlash = String(baseFilePath ?? '').lastIndexOf('/');
  const prefix = lastSlash === -1 ? '' : String(baseFilePath).slice(0, lastSlash + 1);
  return `${prefix}${target}`;
}

function slugifyPresetName(name) {
  return Array.from(String(name ?? '').trim().toLowerCase(), (ch) =>
    /^[a-z0-9_-]$/.test(ch) ? ch : '-'
  ).join('');
}

function formatFieldType(ty) {
  if (typeof ty === 'string') {
    const names = {
      Bool: 'Bool (1 bit)',
      U8: 'u8',
      I8: 'i8',
      U16: 'u16',
      I16: 'i16',
      U32: 'u32',
      I32: 'i32',
      F32: 'f32',
      Rgb8: 'RGB8 (3 bytes)',
    };
    return names[ty] ?? ty;
  }
  if (ty?.Utf8) return `UTF-8 (${ty.Utf8.max_bytes} B max)`;
  if (ty?.Bytes) return `Bytes (${ty.Bytes.len} B)`;
  if (ty?.Enum) return 'Enum (u8)';
  return 'Unknown';
}

function formatFieldOffset(field) {
  const bitOffset = Number(field.bit_offset ?? 0);
  const byteOffset = Math.floor(bitOffset / 8);
  const bitInByte = bitOffset % 8;
  if (field.ty === 'Bool' || bitInByte !== 0) {
    return `Byte ${byteOffset}, bit ${bitInByte}`;
  }
  return `Byte ${byteOffset}`;
}

function formatFieldDescription(field) {
  const parts = [];
  if (field.description) {
    parts.push(escapeHtml(field.description));
  }
  if (field.ty?.Enum?.variants?.length) {
    const variants = field.ty.Enum.variants
      .map((variant) => {
        const desc = variant.description ? ` — ${escapeHtml(variant.description)}` : '';
        return `<code>${escapeHtml(String(variant.value))}</code>: ${escapeHtml(variant.name)}${desc}`;
      })
      .join('<br>');
    parts.push(`<div>${variants}</div>`);
  }
  return parts.length ? parts.join('') : '—';
}

function renderFieldControl(kind, field, index) {
  const label = fieldLabel(field, index);
  const ty = field.ty;
  const attrs = `data-buffer-kind="${escapeHtml(kind)}" data-field-index="${index}" aria-label="${escapeHtml(label)}"`;

  if (ty === 'Bool') {
    return `<label class="effect-bool-control"><input type="checkbox" class="effect-field-checkbox" ${attrs}></label>`;
  }

  if (typeof ty === 'string' && ty in INT_FIELD_SPECS) {
    const spec = INT_FIELD_SPECS[ty];
    return `<input type="number" class="effect-field-input effect-number-input" ${attrs} min="${spec.min}" max="${spec.max}" step="1">`;
  }

  if (ty === 'F32') {
    return `<input type="number" class="effect-field-input effect-number-input" ${attrs} step="any">`;
  }

  if (ty === 'Rgb8') {
    return `<div class="effect-rgb-control">
      <input type="color" class="effect-color-picker" ${attrs} data-rgb-role="picker" value="#000000" aria-label="${escapeHtml(label)} colour picker">
      <input type="text" class="effect-field-input effect-rgb-hex" ${attrs} data-rgb-role="hex" maxlength="7" spellcheck="false" value="#000000" placeholder="#rrggbb" aria-label="${escapeHtml(label)} hex colour">
    </div>`;
  }

  if (ty?.Utf8) {
    const maxBytes = Number(ty.Utf8.max_bytes ?? 0);
    return `<div class="effect-utf8-control">
      <input type="text" class="effect-field-input effect-text-input" ${attrs} spellcheck="false" placeholder="Up to ${maxBytes} B">
      <span class="effect-byte-count" data-utf8-count="${escapeHtml(kind)}:${index}">0/${maxBytes} B</span>
    </div>`;
  }

  if (ty?.Bytes) {
    const len = Number(ty.Bytes.len ?? 0);
    return `<input type="text" class="effect-field-input effect-bytes-input" ${attrs} spellcheck="false" placeholder="${len} hex byte(s)">`;
  }

  if (ty?.Enum) {
    const variants = ty.Enum.variants ?? [];
    const options = variants
      .map((variant) => `<option value="${escapeHtml(String(variant.value))}">${escapeHtml(variant.name)} (${escapeHtml(String(variant.value))})</option>`)
      .join('');
    return `<select class="effect-field-input effect-select-input" ${attrs}>${options}</select>`;
  }

  return '—';
}

/** Selects a Wasm effect module and edits its ABI command and parameter buffers. */
export class BledEffect extends HTMLElement {
  constructor() {
    super();
    this._manifest = null;
    this._lastEffectPath = null;
    this._activeModulePath = '';
    this._presetPathCustomized = false;
    this._buffers = {
      command: new Uint8Array(0),
      parameters: new Uint8Array(0),
    };
    this._expectedLengths = {
      command: null,
      parameters: null,
    };
    this._fieldErrors = {
      command: new Map(),
      parameters: new Map(),
    };
  }

  set device(value) {
    if (this._device && this._onDeviceState) {
      this._device.removeEventListener('state', this._onDeviceState);
    }
    this._device = value;
    if (this._device) {
      this._onDeviceState = () => {
        if (this.device.activeEffectPath !== undefined && this.device.activeEffectPath !== this._lastEffectPath) {
          this.refresh();
        }
      };
      this._device.addEventListener('state', this._onDeviceState);
    }
    if (this.isConnected && value) this.refresh();
  }

  get device() {
    return this._device;
  }

  connectedCallback() {
    this.innerHTML = `
      <section class="card full-width">
        <div class="card-header">
          <div>
            <span class="card-title">Effects</span>
            <span class="card-subtitle" style="display:block;">Load a Wasm effect module from the device SD card and exchange its ABI buffers.</span>
          </div>
          <button class="btn btn-secondary btn-sm" data-action="refresh">Refresh</button>
        </div>

        <div class="form-row">
          <div class="form-group" style="flex:1; min-width:220px;">
            <label for="effectPath">Effect module or preset path</label>
            <input id="effectPath" type="text" maxlength="64" placeholder="/effects/demo/demo.wasm">
          </div>
          <button class="btn btn-primary btn-sm" data-action="load">Load effect</button>
          <button class="btn btn-secondary btn-sm" data-action="unload">Unload</button>
        </div>
        <div class="form-row">
          <div class="form-group" style="flex:1; min-width:180px;">
            <label for="effectDirectory">Browse directory</label>
            <input id="effectDirectory" type="text" value="/" maxlength="64">
          </div>
          <button class="btn btn-secondary btn-sm" data-action="browse">List effects &amp; presets</button>
          <span class="card-subtitle" data-role="active">No active effect loaded.</span>
        </div>
        <div class="dir-table-wrap" data-role="module-list">
          <div class="dir-empty">Browse a directory to find Wasm effect modules and JSON presets.</div>
        </div>

        <div class="effect-buffers">
          <div class="form-group">
            <label for="effectCommand">Command buffer (<span data-role="command-length">—</span> bytes)</label>
            <div id="effectCommandDescription" class="card-subtitle" data-role="command-description">No command buffer description available.</div>
            <details class="effect-raw-buffer" data-role="command-raw-details">
              <summary>Raw hex buffer</summary>
              <textarea id="effectCommand" class="code-editor" spellcheck="false" aria-describedby="effectCommandDescription" placeholder="Hex bytes, e.g. 01 02 ff"></textarea>
            </details>
            <div class="form-row">
              <button class="btn btn-secondary btn-sm" data-action="read-command">Read command buffer</button>
              <button class="btn btn-primary btn-sm" data-action="write-command">Write command buffer</button>
            </div>
          </div>
          <div class="form-group">
            <label for="effectParameters">Parameter buffer (<span data-role="parameter-length">—</span> bytes)</label>
            <div id="effectParameterDescription" class="card-subtitle" data-role="parameter-description">No parameter buffer description available.</div>
            <details class="effect-raw-buffer" data-role="parameter-raw-details">
              <summary>Raw hex buffer</summary>
              <textarea id="effectParameters" class="code-editor" spellcheck="false" aria-describedby="effectParameterDescription" placeholder="Hex bytes, e.g. 01 02 ff"></textarea>
            </details>
            <div class="form-row">
              <button class="btn btn-secondary btn-sm" data-action="read-parameters">Read parameter buffer</button>
              <button class="btn btn-primary btn-sm" data-action="write-parameters">Write parameter buffer</button>
            </div>
          </div>
        </div>

        <div class="effect-preset-save">
          <div>
            <span class="card-title" style="font-size:0.95rem;">Save as preset</span>
            <span class="card-subtitle" style="display:block;">Save the current command and parameter buffer values as a preset JSON file on the SD card or copy its JSON to the clipboard.</span>
          </div>
          <div class="form-row" style="margin-top:0.5rem;">
            <div class="form-group" style="flex:1; min-width:160px;">
              <label for="presetName">Preset name (max 16 B)</label>
              <input id="presetName" type="text" maxlength="16" placeholder="My Preset">
            </div>
            <div class="form-group" style="flex:2; min-width:220px;">
              <label for="presetPath">Preset file path on SD card</label>
              <input id="presetPath" type="text" maxlength="64" placeholder="/effects/demo/my-preset.json">
            </div>
            <button type="button" class="btn btn-primary btn-sm" data-action="save-preset" disabled>Save preset to SD card</button>
            <button type="button" class="btn btn-secondary btn-sm" data-action="copy-preset" disabled>Copy preset JSON</button>
          </div>
        </div>
      </section>`;

    this.pathInput = this.querySelector('#effectPath');
    this.directoryInput = this.querySelector('#effectDirectory');
    this.commandInput = this.querySelector('#effectCommand');
    this.parametersInput = this.querySelector('#effectParameters');
    this.commandRawDetails = this.querySelector('[data-role="command-raw-details"]');
    this.parameterRawDetails = this.querySelector('[data-role="parameter-raw-details"]');
    this.activeLabel = this.querySelector('[data-role="active"]');
    this.moduleList = this.querySelector('[data-role="module-list"]');
    this.commandLength = this.querySelector('[data-role="command-length"]');
    this.parameterLength = this.querySelector('[data-role="parameter-length"]');
    this.commandDescription = this.querySelector('[data-role="command-description"]');
    this.parameterDescription = this.querySelector('[data-role="parameter-description"]');
    this.presetNameInput = this.querySelector('#presetName');
    this.presetPathInput = this.querySelector('#presetPath');
    this.savePresetButton = this.querySelector('[data-action="save-preset"]');
    this.copyPresetButton = this.querySelector('[data-action="copy-preset"]');

    this.addEventListener('click', (event) => {
      const action = event.target.closest('[data-action]')?.dataset.action;
      if (!action || !this.device) return;
      const operations = {
        refresh: () => this.refresh(),
        load: () => this.loadEffect(),
        unload: () => this.unloadEffect(),
        browse: () => this.browseModules(),
        'read-command': () => this.readBuffer('command'),
        'write-command': () => this.writeBuffer('command'),
        'read-parameters': () => this.readBuffer('parameters'),
        'write-parameters': () => this.writeBuffer('parameters'),
        'save-preset': () => this.savePresetToSd(),
        'copy-preset': () => this.copyPresetJson(),
      };
      operations[action]?.();
    });

    const handleFieldEvent = (event) => {
      const target = event.target;
      if (target.dataset?.bufferKind && target.dataset?.fieldIndex != null) {
        this._onFieldInput(target);
      }
    };
    this.addEventListener('input', handleFieldEvent);
    this.addEventListener('change', handleFieldEvent);

    this.commandInput.addEventListener('input', () => this._onRawHexInput('command'));
    this.parametersInput.addEventListener('input', () => this._onRawHexInput('parameters'));
    this.presetNameInput.addEventListener('input', () => this._onPresetNameInput());
    this.presetPathInput.addEventListener('input', () => {
      this._presetPathCustomized = Boolean(this.presetPathInput.value.trim());
    });

    if (this.device) this.refresh();
  }

  _descriptorsFor(kind) {
    if (!this._manifest) return null;
    return kind === 'command'
      ? this._manifest.command_descriptors
      : this._manifest.parameter_descriptors;
  }

  _descriptionContainerFor(kind) {
    return kind === 'command' ? this.commandDescription : this.parameterDescription;
  }

  _rawInputFor(kind) {
    return kind === 'command' ? this.commandInput : this.parametersInput;
  }

  _rawDetailsFor(kind) {
    return kind === 'command' ? this.commandRawDetails : this.parameterRawDetails;
  }

  _setBufferState(kind, bytes, expectedLength = bytes.length) {
    this._buffers[kind] = new Uint8Array(bytes);
    this._expectedLengths[kind] = expectedLength;
    const lengthLabel = kind === 'command' ? this.commandLength : this.parameterLength;
    lengthLabel.textContent = String(expectedLength);
    const rawInput = this._rawInputFor(kind);
    rawInput.value = bytesToHex(this._buffers[kind]);
    rawInput.classList.remove('is-invalid');
    this._syncFieldsFromBuffer(kind);
  }

  _updateRawDetailsOpenState(effectChanged) {
    for (const kind of ['command', 'parameters']) {
      const descriptors = this._descriptorsFor(kind);
      const hasDescriptors = Boolean(descriptors?.length);
      const expected = this._expectedLengths[kind] ?? 0;
      const details = this._rawDetailsFor(kind);
      if (!details) continue;
      if (!this._manifest && expected > 0) {
        details.open = true;
      } else if (effectChanged) {
        details.open = !hasDescriptors && expected > 0;
      }
    }
  }

  _syncFieldsFromBuffer(kind) {
    const descriptors = this._descriptorsFor(kind);
    const container = this._descriptionContainerFor(kind);
    this._fieldErrors[kind].clear();
    if (!descriptors?.length || !container) return;

    const buffer = this._buffers[kind];
    descriptors.forEach((field, index) => {
      let value;
      try {
        value = readFieldFromBuffer(buffer, field, index);
      } catch (_) {
        return;
      }

      const controls = container.querySelectorAll(`[data-buffer-kind="${kind}"][data-field-index="${index}"]`);
      controls.forEach((control) => {
        control.classList.remove('is-invalid');
        control.setCustomValidity?.('');
      });

      if (field.ty === 'Bool') {
        const checkbox = controls[0];
        if (checkbox) checkbox.checked = Boolean(value);
      } else if (field.ty === 'Rgb8') {
        const picker = container.querySelector(`[data-buffer-kind="${kind}"][data-field-index="${index}"][data-rgb-role="picker"]`);
        const hexInput = container.querySelector(`[data-buffer-kind="${kind}"][data-field-index="${index}"][data-rgb-role="hex"]`);
        if (picker) picker.value = value;
        if (hexInput) hexInput.value = value.toUpperCase();
      } else if (field.ty?.Utf8) {
        const input = controls[0];
        if (input) input.value = value;
        const badge = container.querySelector(`[data-utf8-count="${kind}:${index}"]`);
        if (badge) {
          const byteLen = textEncoder.encode(value).length;
          badge.textContent = `${byteLen}/${field.ty.Utf8.max_bytes} B`;
          badge.classList.remove('is-invalid');
        }
      } else if (field.ty?.Enum) {
        const select = controls[0];
        if (select) {
          select.querySelectorAll('option[data-unknown="true"]').forEach((opt) => opt.remove());
          const strVal = String(value);
          const hasVariant = Array.from(select.options).some((opt) => opt.value === strVal);
          if (!hasVariant) {
            const unknownOption = document.createElement('option');
            unknownOption.value = strVal;
            unknownOption.dataset.unknown = 'true';
            unknownOption.textContent = `Unknown (${strVal})`;
            select.prepend(unknownOption);
          }
          select.value = strVal;
        }
      } else {
        const input = controls[0];
        if (input) input.value = String(value);
      }
    });
  }

  _onFieldInput(target) {
    const kind = target.dataset.bufferKind;
    const index = Number(target.dataset.fieldIndex);
    const descriptors = this._descriptorsFor(kind);
    const field = descriptors?.[index];
    if (!field) return;

    const container = this._descriptionContainerFor(kind);
    const buffer = this._buffers[kind];
    let rawValue;

    if (field.ty === 'Bool') {
      rawValue = target.checked;
    } else if (field.ty === 'Rgb8') {
      const picker = container.querySelector(`[data-buffer-kind="${kind}"][data-field-index="${index}"][data-rgb-role="picker"]`);
      const hexInput = container.querySelector(`[data-buffer-kind="${kind}"][data-field-index="${index}"][data-rgb-role="hex"]`);
      if (target.dataset.rgbRole === 'picker') {
        rawValue = target.value;
        if (hexInput) {
          hexInput.value = target.value.toUpperCase();
          hexInput.classList.remove('is-invalid');
          hexInput.setCustomValidity?.('');
        }
      } else {
        rawValue = target.value;
        const cleaned = rawValue.trim().replace(/^#/, '');
        if (/^[0-9a-f]{6}$/i.test(cleaned) && picker) {
          picker.value = `#${cleaned.toLowerCase()}`;
        }
      }
    } else if (field.ty?.Utf8) {
      rawValue = target.value;
      const badge = container.querySelector(`[data-utf8-count="${kind}:${index}"]`);
      if (badge) {
        const byteLen = textEncoder.encode(rawValue).length;
        const maxBytes = Number(field.ty.Utf8.max_bytes ?? 0);
        badge.textContent = `${byteLen}/${maxBytes} B`;
        badge.classList.toggle('is-invalid', byteLen > maxBytes);
      }
    } else {
      rawValue = target.value;
    }

    try {
      writeFieldToBuffer(buffer, field, rawValue, index);
      this._fieldErrors[kind].delete(index);
      target.classList.remove('is-invalid');
      target.setCustomValidity?.('');
      const rawInput = this._rawInputFor(kind);
      rawInput.value = bytesToHex(buffer);
      rawInput.classList.remove('is-invalid');
    } catch (error) {
      this._fieldErrors[kind].set(index, error.message);
      target.classList.add('is-invalid');
      target.setCustomValidity?.(error.message);
    }
  }

  _onRawHexInput(kind) {
    const rawInput = this._rawInputFor(kind);
    const expected = this._expectedLengths[kind];
    try {
      const bytes = parseHex(rawInput.value);
      if (expected != null && bytes.length !== expected) {
        rawInput.classList.add('is-invalid');
        return;
      }
      rawInput.classList.remove('is-invalid');
      this._buffers[kind] = bytes;
      this._syncFieldsFromBuffer(kind);
    } catch (_) {
      rawInput.classList.add('is-invalid');
    }
  }

  renderManifest(manifest = null) {
    this._manifest = manifest;
    const renderDescriptors = (element, descriptors, kind, label) => {
      this._fieldErrors[kind].clear();
      if (!descriptors?.length) {
        element.textContent = manifest
          ? `This effect declares no ${label} fields.`
          : `No ${label} buffer description available.`;
        return;
      }
      element.innerHTML = `
        <div class="dir-table-wrap effect-fields-table-wrap">
          <table class="dir-table effect-fields-table">
            <thead>
              <tr>
                <th scope="col">Field</th>
                <th scope="col">Value</th>
                <th scope="col">Type</th>
                <th scope="col">Offset</th>
                <th scope="col">Description</th>
              </tr>
            </thead>
            <tbody>${descriptors.map((field, index) => `<tr>
              <td>${escapeHtml(field.name ?? '(unnamed)')}</td>
              <td class="effect-field-value-cell">${renderFieldControl(kind, field, index)}</td>
              <td>${escapeHtml(formatFieldType(field.ty))}</td>
              <td>${escapeHtml(formatFieldOffset(field))}</td>
              <td>${formatFieldDescription(field)}</td>
            </tr>`).join('')}</tbody>
          </table>
        </div>`;
      this._syncFieldsFromBuffer(kind);
    };
    renderDescriptors(this.commandDescription, manifest?.command_descriptors, 'command', 'command');
    renderDescriptors(this.parameterDescription, manifest?.parameter_descriptors, 'parameters', 'parameter');
  }

  async refresh() {
    if (!this.device) return;
    this.renderManifest();
    try {
      const path = await this.device.readActiveEffect();
      const effectChanged = path !== this._lastEffectPath;
      this._lastEffectPath = path;
      this.pathInput.value = path;
      this.activeLabel.textContent = path ? `Active: ${path}` : 'No active effect loaded.';
      if (!path) {
        this._activeModulePath = '';
        this._buffers.command = new Uint8Array(0);
        this._buffers.parameters = new Uint8Array(0);
        this._expectedLengths.command = null;
        this._expectedLengths.parameters = null;
        this.commandLength.textContent = '—';
        this.parameterLength.textContent = '—';
        this.commandInput.value = '';
        this.parametersInput.value = '';
        this.commandInput.classList.remove('is-invalid');
        this.parametersInput.classList.remove('is-invalid');
        this.commandRawDetails.open = false;
        this.parameterRawDetails.open = false;
        this._updatePresetControls(false);
        return;
      }

      if (effectChanged) {
        this._activeModulePath = await this._resolveActiveModulePath(path);
        if (!this._presetPathCustomized) {
          this._syncSuggestedPresetPath();
        }
      } else if (!this._activeModulePath) {
        this._activeModulePath = await this._resolveActiveModulePath(path);
      }
      this._updatePresetControls(true);

      const commandLength = await this.device.readEffectCommandLength();
      const command = await this.device.readEffectCommand();
      const parameterLength = await this.device.readEffectParameterLength();
      const parameters = await this.device.readEffectParameters();
      this._setBufferState('command', command, commandLength);
      this._setBufferState('parameters', parameters, parameterLength);

      // A missing or malformed manifest must not prevent raw buffer editing.
      try {
        const manifest = await this.device.readEffectManifest();
        this.renderManifest(manifest);
        this.activeLabel.textContent = `${manifest.name} — Active: ${path}`;
      } catch (error) {
        log(`Could not read effect manifest: ${error.message}`, 'error');
      }
      this._updateRawDetailsOpenState(effectChanged);
    } catch (error) {
      log(`Could not refresh effect state: ${error.message}`, 'error');
    }
  }

  async loadEffect() {
    const path = this.pathInput.value.trim();
    if (!path) {
      log('Enter a Wasm module path before loading an effect.', 'error');
      return;
    }
    try {
      await this.device.writeActiveEffect(path);
      await this.refresh();
    } catch (error) {
      log(`Failed to load effect "${path}": ${error.message}`, 'error');
    }
  }

  async unloadEffect() {
    try {
      await this.device.writeActiveEffect('');
      await this.refresh();
    } catch (error) {
      log(`Failed to unload effect: ${error.message}`, 'error');
    }
  }

  async browseModules() {
    const directory = this.directoryInput.value.trim() || '/';
    this.moduleList.innerHTML = '<div class="dir-empty">Searching…</div>';
    try {
      const entries = await this.device.listDirectory(directory);
      const modules = entries.filter((entry) => {
        if (entry.kind === 'Directory') return false;
        const lower = entry.name.toLowerCase();
        if (lower.endsWith('.wasm')) return true;
        if (lower.endsWith('.json')) {
          const full = joinPath(directory, entry.name).toLowerCase();
          return full !== '/fixtures.json' && full !== '/fixtures-old.json' && full !== '/playlist.json';
        }
        return false;
      });
      if (modules.length === 0) {
        this.moduleList.innerHTML = '<div class="dir-empty">No Wasm modules or JSON presets found in this directory.</div>';
        return;
      }
      this.moduleList.innerHTML = `<ul class="effect-module-list">${modules.map((entry) => {
        const path = joinPath(directory, entry.name);
        return `<li><button type="button" class="btn btn-secondary btn-sm" data-module="${escapeHtml(path)}">${escapeHtml(path)}</button></li>`;
      }).join('')}</ul>`;
      this.moduleList.querySelectorAll('[data-module]').forEach((button) => {
        button.addEventListener('click', () => { this.pathInput.value = button.dataset.module; });
      });
    } catch (error) {
      this.moduleList.innerHTML = `<div class="dir-empty">${escapeHtml(error.message)}</div>`;
      log(`Failed to list effects in "${directory}": ${error.message}`, 'error');
    }
  }

  async readBuffer(kind) {
    try {
      if (kind === 'command') {
        const length = await this.device.readEffectCommandLength();
        const bytes = await this.device.readEffectCommand();
        this._setBufferState('command', bytes, length);
        log(`Read ${bytes.length} command byte(s).`, 'success');
      } else {
        const length = await this.device.readEffectParameterLength();
        const bytes = await this.device.readEffectParameters();
        this._setBufferState('parameters', bytes, length);
        log(`Read ${bytes.length} parameter byte(s).`, 'success');
      }
    } catch (error) {
      log(`Could not read effect ${kind}: ${error.message}`, 'error');
    }
  }

  async writeBuffer(kind) {
    const input = this._rawInputFor(kind);
    const expected = this._expectedLengths[kind] ?? Number((kind === 'command' ? this.commandLength : this.parameterLength).textContent);
    try {
      if (this._fieldErrors[kind]?.size > 0) {
        const firstError = this._fieldErrors[kind].values().next().value;
        throw new Error(firstError);
      }
      const bytes = parseHex(input.value);
      if (!Number.isInteger(expected) || bytes.length !== expected) {
        throw new Error(`This effect requires exactly ${expected} byte(s).`);
      }
      if (kind === 'command') await this.device.writeEffectCommand(bytes);
      else await this.device.writeEffectParameters(bytes);
      log(`Wrote ${bytes.length} ${kind} byte(s).`, 'success');
      await this.refresh();
    } catch (error) {
      log(`Could not write effect ${kind}: ${error.message}`, 'error');
    }
  }

  _updatePresetControls(hasActiveEffect) {
    if (this.savePresetButton) this.savePresetButton.disabled = !hasActiveEffect;
    if (this.copyPresetButton) this.copyPresetButton.disabled = !hasActiveEffect;
  }

  _onPresetNameInput() {
    if (!this._presetPathCustomized) {
      this._syncSuggestedPresetPath();
    }
  }

  _syncSuggestedPresetPath() {
    if (!this.presetPathInput) return;
    const slug = slugifyPresetName(this.presetNameInput?.value ?? '');
    if (!slug) {
      this.presetPathInput.value = '';
      return;
    }
    const basePath = this._activeModulePath || this._lastEffectPath || '';
    const dir = basePath ? parentDir(basePath) : '/effects';
    this.presetPathInput.value = joinPath(dir, `${slug}.json`);
  }

  async _resolveActiveModulePath(activePath) {
    if (!activePath) return '';
    if (activePath.toLowerCase().endsWith('.wasm')) {
      return activePath;
    }
    if (activePath.toLowerCase().endsWith('.json')) {
      try {
        const presetBytes = await this.device.readFile(activePath);
        const preset = bled.decode_effect_preset(presetBytes);
        if (!this.presetNameInput.value.trim() && preset?.name) {
          this.presetNameInput.value = preset.name;
        }
        if (preset?.module) {
          return resolveRelativePath(activePath, preset.module);
        }
      } catch (error) {
        log(`Could not resolve preset module for "${activePath}": ${error.message}`, 'error');
      }
    }
    return activePath;
  }

  _readValidatedBufferForPreset(kind) {
    if (this._fieldErrors[kind]?.size > 0) {
      const firstError = this._fieldErrors[kind].values().next().value;
      throw new Error(firstError);
    }
    const input = this._rawInputFor(kind);
    const bytes = parseHex(input.value);
    const expected = this._expectedLengths[kind];
    if (expected != null && bytes.length !== expected) {
      throw new Error(`The ${kind} buffer requires exactly ${expected} byte(s), got ${bytes.length}.`);
    }
    return bytes;
  }

  async _buildPresetBytes(targetPresetPath = null) {
    if (!this._lastEffectPath) {
      throw new Error('Load an effect before saving a preset.');
    }
    const name = this.presetNameInput.value.trim();
    if (!name) {
      throw new Error('Enter a preset name (1 to 16 bytes).');
    }
    const maxNameLen = bled.max_name_len();
    if (textEncoder.encode(name).length > maxNameLen) {
      throw new Error(`Preset name exceeds ${maxNameLen} UTF-8 bytes.`);
    }

    const moduleFullPath = this._activeModulePath || (await this._resolveActiveModulePath(this._lastEffectPath));
    if (!moduleFullPath || !moduleFullPath.toLowerCase().endsWith('.wasm')) {
      throw new Error('Could not determine the underlying .wasm module path for this effect.');
    }

    let moduleField = moduleFullPath;
    if (targetPresetPath) {
      if (parentDir(targetPresetPath) === parentDir(moduleFullPath)) {
        moduleField = baseName(moduleFullPath);
      }
    } else {
      moduleField = baseName(moduleFullPath);
    }

    const command = this._readValidatedBufferForPreset('command');
    const parameters = this._readValidatedBufferForPreset('parameters');

    return bled.encode_effect_preset(name, moduleField, command, parameters);
  }

  async savePresetToSd() {
    try {
      let presetPath = this.presetPathInput.value.trim();
      if (!presetPath) {
        this._syncSuggestedPresetPath();
        presetPath = this.presetPathInput.value.trim();
      }
      if (!presetPath) {
        throw new Error('Enter a preset file path on the SD card.');
      }
      if (!presetPath.startsWith('/')) {
        presetPath = `/${presetPath}`;
        this.presetPathInput.value = presetPath;
      }
      if (!presetPath.toLowerCase().endsWith('.json')) {
        throw new Error('Preset file path must end with ".json".');
      }
      const maxPathLen = bled.max_path_len();
      if (textEncoder.encode(presetPath).length > maxPathLen) {
        throw new Error(`Preset file path exceeds ${maxPathLen} UTF-8 bytes.`);
      }

      const jsonBytes = await this._buildPresetBytes(presetPath);
      await this.device.writeFile(presetPath, jsonBytes);
      log(`Saved preset "${this.presetNameInput.value.trim()}" to "${presetPath}".`, 'success');
    } catch (error) {
      log(`Failed to save preset: ${error.message}`, 'error');
    }
  }

  async copyPresetJson() {
    try {
      const targetPath = this.presetPathInput.value.trim() || null;
      const jsonBytes = await this._buildPresetBytes(targetPath);
      const jsonText = textDecoder.decode(jsonBytes);
      if (!globalThis.navigator?.clipboard?.writeText) {
        throw new Error('Clipboard API is not available in this browser context.');
      }
      await globalThis.navigator.clipboard.writeText(jsonText);
      log(`Copied preset JSON (${jsonBytes.length} B) to clipboard.`, 'success');
    } catch (error) {
      log(`Failed to copy preset JSON: ${error.message}`, 'error');
    }
  }
}

customElements.define('bled-effect', BledEffect);
