<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, onDestroy } from "svelte";
  import { disconnectFromServer, activeConnection } from "$lib/stores/connections";

  let { connectionId, name }: { connectionId: string; name: string } = $props();

  let info = $state<Record<string, string> | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  const INFO_POLL_MS = 30_000;

  let timer: ReturnType<typeof setInterval>;

  async function loadInfo() {
    try {
      info = await invoke("get_server_info", { connectionId });
      error = null;
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function handleDisconnect() {
    await disconnectFromServer(connectionId);
    activeConnection.set(null);
  }

  onMount(() => {
    loadInfo();
    // Skip INFO polling when the tab is hidden. 30s keeps the load on shared
    // servers at 2 INFO/min per open dashboard instead of 12.
    timer = setInterval(() => {
      if (!document.hidden) loadInfo();
    }, INFO_POLL_MS);
  });

  function formatBytes(bytesStr: string | undefined) {
    if (!bytesStr) return "0 B";
    const bytes = parseInt(bytesStr, 10);
    if (isNaN(bytes)) return bytesStr;
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    if (bytes === 0) return '0 B';
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
  }

  function parseKeyspace(ks: string | undefined) {
    if (!ks) return "0";
    // keys=123,expires=10,avg_ttl=100
    const keysMatch = ks.match(/keys=(\d+)/);
    return keysMatch ? keysMatch[1] : "0";
  }

  let totalKeys = $derived(
    info ? Object.keys(info)
      .filter(k => k.startsWith("db"))
      .reduce((acc, k) => acc + parseInt(parseKeyspace(info![k])), 0)
    : 0
  );

  function formatUptime(secondsStr: string | undefined) {
    if (!secondsStr) return "0s";
    const totalSeconds = parseInt(secondsStr, 10);
    if (isNaN(totalSeconds)) return secondsStr;
    
    const d = Math.floor(totalSeconds / 86400);
    const h = Math.floor((totalSeconds % 86400) / 3600);
    const m = Math.floor((totalSeconds % 3600) / 60);
    const s = totalSeconds % 60;
    
    const parts = [];
    if (d > 0) parts.push(`${d}d`);
    if (h > 0) parts.push(`${h}h`);
    if (m > 0) parts.push(`${m}m`);
    parts.push(`${s}s`);
    
    return parts.join(' ');
  }
</script>

<div class="dashboard">
  <div class="header">
    <div style="display:flex; align-items:center; gap:1rem;">
      <h2 class="title">Dashboard - {name}</h2>
      {#if loading && !info}
        <span class="loading">Loading...</span>
      {/if}
    </div>
    <button class="disconnect-btn" onclick={handleDisconnect} title="Disconnect from this server">
      Disconnect
    </button>
  </div>

  {#if error}
    <div class="error">
      Failed to load server info: {error}
    </div>
  {/if}

  {#if info}
    <div class="metrics-grid">
      <div class="metric-card">
        <span class="metric-label">Memory Usage</span>
        <span class="metric-value highlight">{formatBytes(info.used_memory)}</span>
        <span class="metric-sub">Peak: {formatBytes(info.used_memory_peak)}</span>
      </div>
      
      <div class="metric-card">
        <span class="metric-label">Total Keys</span>
        <span class="metric-value">{totalKeys.toLocaleString()}</span>
        <span class="metric-sub">Across all databases</span>
      </div>

      <div class="metric-card">
        <span class="metric-label">Connected Clients</span>
        <span class="metric-value">{info.connected_clients || '0'}</span>
        <span class="metric-sub">Blocked: {info.blocked_clients || '0'}</span>
      </div>

      <div class="metric-card">
        <span class="metric-label">Uptime</span>
        <span class="metric-value">{formatUptime(info.uptime_in_seconds)}</span>
        <span class="metric-sub">Up since start</span>
      </div>
    </div>

    <div class="info-section">
      <h3 class="section-title">Server Details</h3>
      <table class="info-table">
        <tbody>
          <tr><td>Version</td><td>{info.redis_version || 'N/A'}</td></tr>
          <tr><td>OS</td><td>{info.os || 'N/A'}</td></tr>
          <tr><td>Mode</td><td>{info.redis_mode || (info.cluster_enabled === '1' ? 'cluster' : 'standalone')}</td></tr>
          <tr><td>Role</td><td>{info.role || 'master'}</td></tr>
          <tr><td>TCP Port</td><td>{info.tcp_port || '6379'}</td></tr>
          <tr><td>Executable</td><td>{info.executable || 'N/A'}</td></tr>
          <tr><td>Config File</td><td>{info.config_file || 'N/A'}</td></tr>
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .dashboard {
    padding: 2rem;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    color: var(--md-on-surface);
    overflow-y: auto;
    height: 100%;
    background: transparent;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .disconnect-btn {
    background: var(--md-error-container);
    border: 1px solid transparent;
    color: var(--md-on-error-container);
    padding: 0.5625rem 1.25rem;
    border-radius: var(--md-shape-full);
    font-size: var(--md-type-label-lg);
    font-weight: 500;
    cursor: pointer;
    transition: box-shadow var(--md-motion-standard), background-color var(--md-motion-standard);
  }

  .disconnect-btn:hover {
    background: color-mix(in srgb, var(--md-error-container) 88%, var(--md-on-error-container));
    box-shadow: var(--md-elev-1);
  }

  .title {
    margin: 0;
    font-size: 1.5rem;
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .loading {
    font-size: var(--md-type-body-md);
    color: var(--md-on-surface-variant);
  }

  .error {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    padding: 1rem 1.25rem;
    border-radius: var(--md-shape-md);
    font-size: var(--md-type-body-md);
  }

  .metrics-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 1rem;
  }

  .metric-card {
    background: var(--md-surface-container);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-lg);
    padding: 1.25rem 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    transition: box-shadow var(--md-motion-standard), background-color var(--md-motion-standard), transform var(--md-motion-standard);
  }

  .metric-card:hover {
    transform: translateY(-2px);
    background: var(--md-surface-container-high);
    box-shadow: var(--md-elev-1);
  }

  .metric-label {
    font-size: var(--md-type-label-md);
    color: var(--md-on-surface-variant);
    font-weight: 500;
  }

  .metric-value {
    font-size: 1.75rem;
    font-weight: 500;
    line-height: 1.2;
    color: var(--md-on-surface);
  }

  .metric-value.highlight {
    color: var(--md-primary);
  }

  .metric-sub {
    font-size: var(--md-type-body-sm);
    color: var(--md-on-surface-variant);
  }

  .info-section {
    background: var(--md-surface-container);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-lg);
    padding: 1.25rem 1.5rem;
  }

  .section-title {
    margin: 0 0 0.75rem 0;
    font-size: var(--md-type-title-md);
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .info-table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--md-type-body-md);
  }

  .info-table td {
    padding: 0.625rem 0;
    border-bottom: 1px solid var(--md-outline-variant);
  }

  .info-table tr:last-child td {
    border-bottom: none;
  }

  .info-table td:first-child {
    color: var(--md-on-surface-variant);
    width: 200px;
  }

  .info-table td:last-child {
    font-family: var(--font-mono);
    color: var(--md-on-surface);
  }
</style>
