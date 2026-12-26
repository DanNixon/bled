import { log } from '../services/logger.js';
import { formatBytes, formatUptime } from '../utils/formatters.js';

/** Version information for a device. Set `.device` before attaching. */
export class BledDeviceInfo extends HTMLElement {
  connectedCallback() {
    this.innerHTML = `
      <div class="card">
        <div class="card-header">
          <div>
            <span class="card-title">Device</span>
            <span id="deviceName" class="card-subtitle" style="margin-left: 0.5rem;"></span>
          </div>
          <div class="form-row">
            <button id="btnRefreshInfo" class="btn btn-secondary btn-sm">Refresh Info</button>
            <button id="btnReloadConfig" class="btn btn-secondary btn-sm">Reload Fixtures</button>
            <button id="btnResetDevice" class="btn btn-danger btn-sm">Reboot Device</button>
          </div>
        </div>
        <div id="configWarning" class="alert" style="display:none; margin-bottom: 1rem;"></div>
        <div class="info-list">
          <div class="info-box">
            <div class="info-box-label">Git Revision</div>
            <div id="infoGitRev" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">API Version</div>
            <div id="infoApiVersion" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">Effect ABI Version</div>
            <div id="infoEffectAbiVersion" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">Boot Reason</div>
            <div id="infoBootReason" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">Uptime</div>
            <div id="infoUptime" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">Output Channels</div>
            <div id="infoChannelCount" class="info-box-value">—</div>
          </div>
          <div class="info-box">
            <div class="info-box-label">Buffer Capacity</div>
            <div id="infoBufferCapacity" class="info-box-value">—</div>
          </div>
        </div>
      </div>
    `;

    this.deviceName = this.querySelector('#deviceName');
    this.configWarning = this.querySelector('#configWarning');
    this.infoGitRev = this.querySelector('#infoGitRev');
    this.infoApiVersion = this.querySelector('#infoApiVersion');
    this.infoEffectAbiVersion = this.querySelector('#infoEffectAbiVersion');
    this.infoBootReason = this.querySelector('#infoBootReason');
    this.infoUptime = this.querySelector('#infoUptime');
    this.infoChannelCount = this.querySelector('#infoChannelCount');
    this.infoBufferCapacity = this.querySelector('#infoBufferCapacity');

    this.querySelector('#btnRefreshInfo').onclick = () => this.refresh();
    this.querySelector('#btnReloadConfig').onclick = () => this.device.loadConfig(true);
    this.querySelector('#btnResetDevice').onclick = () => this.resetDevice();

    this._onConfig = () => this._renderConfigState();
    this.device.addEventListener('config', this._onConfig);
    this._renderConfigState();
    this.refresh();
  }

  disconnectedCallback() {
    this.device?.removeEventListener('config', this._onConfig);
  }

  _renderConfigState() {
    const { device } = this;
    this.deviceName.textContent = `(${device.displayName})`;
    if (device.configError) {
      this.configWarning.style.display = 'block';
      this.configWarning.textContent =
        `Could not read active fixtures: ${device.configError}. No fixtures are available until they can be read.`;
    } else {
      this.configWarning.style.display = 'none';
    }
  }

  async refresh() {
    try {
      const info = await this.device.readDeviceInfo();
      this.deviceName.textContent = `(${this.device.displayName})`;
      this.infoGitRev.textContent = info.git_revision;
      this.infoApiVersion.textContent = info.api_version != null ? String(info.api_version) : '—';
      this.infoEffectAbiVersion.textContent = info.effect_abi_version != null ? String(info.effect_abi_version) : '—';
      this.infoBootReason.textContent = info.boot_reason;
      this.infoUptime.textContent = formatUptime(info.uptime_ms);
      this.infoChannelCount.textContent = info.channel_count != null ? String(info.channel_count) : '—';
      this.infoBufferCapacity.textContent = info.led_buffer_capacity != null ? formatBytes(info.led_buffer_capacity) : '—';
    } catch (err) {
      log(`Failed reading Device Info: ${err.message}`, 'error');
    }
  }

  async resetDevice() {
    if (!confirm(`Are you sure you want to reboot "${this.device.displayName}"?`)) return;
    try {
      await this.device.rebootDevice();
    } catch (err) {
      log(`Reset failed: ${err.message}`, 'error');
    }
  }
}

customElements.define('bled-device-info', BledDeviceInfo);
