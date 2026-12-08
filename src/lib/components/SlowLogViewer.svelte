<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";
  import { onMount } from "svelte";

  interface Props {
    connectionId: string;
  }
  let { connectionId }: Props = $props();

  interface SlowLogEntry {
    id: number;
    timestamp: number;
    duration_micros: number;
    command: string;
    client_address: string;
    client_name: string;
  }

  let logs = $state<SlowLogEntry[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);

  async function fetchLogs() {
    loading = true;
    error = null;
    try {
      logs = await invoke<SlowLogEntry[]>("get_slow_logs", { connectionId });
    } catch (e) {
      error = String(e);
      toasts.add("Failed to fetch slow logs: " + error, "error");
    } finally {
      loading = false;
    }
  }

  async function resetLogs() {
    try {
      await invoke("reset_slow_logs", { connectionId });
      toasts.add("Slow logs reset successfully", "success");
      await fetchLogs();
    } catch (e) {
      toasts.add("Failed to reset logs: " + String(e), "error");
    }
  }

  onMount(() => {
    fetchLogs();
  });

  function formatTime(ts: number) {
    return new Date(ts * 1000).toLocaleString();
  }

  function formatDuration(micros: number) {
    if (micros < 1000) return `${micros}µs`;
    return `${(micros / 1000).toFixed(2)}ms`;
  }
</script>

<div class="slowlog-container">
  <div class="header-section">
    <div class="title-group">
      <h2>Slow Log Profiler</h2>
      <p class="subtitle">Monitor queries that exceed the `slowlog-log-slower-than` configuration.</p>
    </div>
    <div class="controls">
      <button class="btn btn-secondary" onclick={resetLogs} disabled={loading}>
        Reset Logs
      </button>
      <button class="btn btn-primary" onclick={fetchLogs} disabled={loading}>
        {loading ? "Refreshing..." : "Refresh"}
      </button>
    </div>
  </div>

  {#if error}
    <div class="error-banner">{error}</div>
  {/if}

  <div class="table-container">
    <table class="data-table">
      <thead>
        <tr>
          <th style="width: 80px;">ID</th>
          <th style="width: 200px;">Timestamp</th>
          <th style="width: 100px; text-align: right;">Duration</th>
          <th>Command</th>
          <th style="width: 200px;">Client Info</th>
        </tr>
      </thead>
      <tbody>
        {#if loading && logs.length === 0}
          <tr>
            <td colspan="5" class="empty-cell">
              <div class="spinner-container">
                <div class="spinner"></div>
                <span>Fetching slow logs...</span>
              </div>
            </td>
          </tr>
        {:else if logs.length === 0}
          <tr>
            <td colspan="5" class="empty-cell">No slow logs found. Your Redis is running fast.</td>
          </tr>
        {:else}
          {#each logs as log (log.id)}
            <tr>
              <td class="col-id">#{log.id}</td>
              <td class="col-time">{formatTime(log.timestamp)}</td>
              <td class="col-duration" style:color={log.duration_micros > 50000 ? 'var(--color-error)' : 'inherit'}>
                {formatDuration(log.duration_micros)}
              </td>
              <td class="col-command">
                <code>{log.command}</code>
              </td>
              <td class="col-client">
                {#if log.client_address}
                  <div class="client-addr">{log.client_address}</div>
                {/if}
                {#if log.client_name}
                  <div class="client-name">{log.client_name}</div>
                {/if}
              </td>
            </tr>
          {/each}
        {/if}
      </tbody>
    </table>
  </div>
</div>

<style>
  .slowlog-container {
    padding: 1.5rem 2rem;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    background: var(--md-surface-container-lowest);
    color: var(--md-on-surface);
  }

  .header-section {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
    padding-bottom: 1.25rem;
    border-bottom: 1px solid var(--md-outline-variant);
  }

  .title-group h2 {
    margin: 0;
    font-size: 1.5rem;
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .subtitle {
    margin: 0.375rem 0 0 0;
    font-size: var(--md-type-body-md);
    color: var(--md-on-surface-variant);
  }

  .controls {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  .error-banner {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    padding: 0.875rem 1.25rem;
    border-radius: var(--md-shape-md);
    font-size: var(--md-type-body-md);
  }

  .table-container {
    flex: 1;
    overflow-y: auto;
    background: var(--md-surface-container-low);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
  }

  .empty-cell {
    text-align: center;
    padding: 3rem !important;
    color: var(--md-on-surface-variant);
  }

  .spinner-container {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1rem;
  }

  .spinner {
    width: 28px;
    height: 28px;
    border: 3px solid var(--md-outline-variant);
    border-top-color: var(--md-primary);
    border-radius: var(--md-shape-full);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .col-id {
    color: var(--md-on-surface-variant);
    font-variant-numeric: tabular-nums;
  }

  .col-time {
    color: var(--md-on-surface-variant);
    font-size: 0.8em;
  }

  .col-duration {
    text-align: right;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .col-command code {
    font-family: var(--font-mono);
    font-size: 0.875em;
    background: var(--md-surface-container-highest);
    padding: 0.25rem 0.5rem;
    border-radius: var(--md-shape-sm);
    word-break: break-all;
    display: inline-block;
  }

  .col-client {
    font-size: 0.8em;
    color: var(--md-on-surface-variant);
  }

  .client-addr {
    font-family: var(--font-mono);
  }

  .client-name {
    margin-top: 0.125rem;
    font-style: italic;
  }
</style>
