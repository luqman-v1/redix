<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";
  import { onMount, onDestroy } from "svelte";

  interface Props {
    connectionId: string;
    onselect: (key: string) => void;
  }
  let { connectionId, onselect }: Props = $props();

  interface MemoryKeyInfo {
    key: string;
    bytes: number;
    key_type: string;
  }

  interface MemoryAnalysisResult {
    total_keys_scanned: number;
    top_keys: MemoryKeyInfo[];
  }

  let analyzing = $state(false);
  let sampleSize = $state(10000);
  let results = $state<MemoryAnalysisResult | null>(null);
  let totalTopKeysMemory = $derived(results ? results.top_keys.reduce((acc, k) => acc + k.bytes, 0) : 0);
  let error = $state<string | null>(null);

  async function startAnalysis() {
    analyzing = true;
    error = null;
    try {
      results = await invoke<MemoryAnalysisResult>("analyze_memory", {
        connectionId,
        sampleSize: Number(sampleSize)
      });
    } catch (e) {
      error = String(e);
      toasts.add("Failed to analyze memory: " + error, "error");
    } finally {
      analyzing = false;
    }
  }

  function formatBytes(bytes: number): string {
    if (bytes === 0) return "0 B";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB", "TB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + " " + sizes[i];
  }

  function getTypeColor(type: string) {
    switch (type) {
      case "string": return "var(--color-accent)";
      case "hash": return "#eab308";
      case "list": return "#10b981";
      case "set": return "#8b5cf6";
      case "zset": return "#f43f5e";
      default: return "var(--color-muted)";
    }
  }
</script>

<div class="analyzer-container">
  <div class="header-section">
    <div class="title-group">
      <h2>Memory Analyzer</h2>
      <p class="subtitle">Identify memory-hungry keys in your database.</p>
    </div>
    
    <div class="controls">
      <div class="input-group">
        <label for="sample-size">Sample Size (keys)</label>
        <select id="sample-size" bind:value={sampleSize} class="select-input" disabled={analyzing}>
          <option value={1000}>1,000</option>
          <option value={10000}>10,000</option>
          <option value={50000}>50,000</option>
          <option value={100000}>100,000</option>
        </select>
      </div>
      <button class="btn btn-primary" onclick={startAnalysis} disabled={analyzing}>
        {analyzing ? "Analyzing..." : (results ? "Re-Analyze" : "Start Analysis")}
      </button>
    </div>
  </div>

  {#if error}
    <div class="error-banner">{error}</div>
  {/if}

  {#if analyzing}
    <div class="loading-state">
      <div class="spinner"></div>
      <p>Scanning keys and calculating memory usage...</p>
      <p style="font-size: 0.75rem; color: var(--color-muted); margin-top: 0.5rem;">This may take a while depending on the sample size.</p>
    </div>
  {:else if results}
    <div class="results-section">
      <div class="stats-cards">
        <div class="stat-card">
          <span class="stat-label">Keys Scanned</span>
          <span class="stat-value">{results.total_keys_scanned.toLocaleString()}</span>
        </div>
        <div class="stat-card">
          <span class="stat-label">Top Keys Found</span>
          <span class="stat-value">{results.top_keys.length}</span>
        </div>
        <div class="stat-card">
          <span class="stat-label">Total Memory (Top Keys)</span>
          <span class="stat-value">{formatBytes(totalTopKeysMemory)}</span>
        </div>
      </div>

      <div class="table-container">
        <table class="data-table">
          <thead>
            <tr>
              <th style="width: 50px;">#</th>
              <th>Key Name</th>
              <th style="width: 100px;">Type</th>
              <th style="width: 120px; text-align: right;">Size</th>
              <th style="width: 60px;"></th>
            </tr>
          </thead>
          <tbody>
            {#each results.top_keys as key, i (key.key)}
              <tr onclick={() => onselect(key.key)}>
                <td class="col-index">{i + 1}</td>
                <td class="col-key"><code>{key.key}</code></td>
                <td>
                  <span class="type-badge" style:border-color={getTypeColor(key.key_type)} style:color={getTypeColor(key.key_type)}>
                    {key.key_type.toUpperCase()}
                  </span>
                </td>
                <td class="col-size" style="text-align: right; font-weight: 600;">{formatBytes(key.bytes)}</td>
                <td class="col-actions">
                  <button class="icon-btn" onclick={(e) => { e.stopPropagation(); onselect(key.key); }} title="Open in Tab">
                    &#8594;
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>
  {:else}
    <div class="empty-state">
      <svg viewBox="0 0 24 24" width="48" height="48" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" style="opacity: 0.5; margin-bottom: 1rem;">
        <rect x="2" y="2" width="20" height="8" rx="2" ry="2"></rect>
        <rect x="2" y="14" width="20" height="8" rx="2" ry="2"></rect>
        <line x1="6" y1="6" x2="6.01" y2="6"></line>
        <line x1="6" y1="18" x2="6.01" y2="18"></line>
      </svg>
      <p>Click "Start Analysis" to find out which keys are consuming the most memory.</p>
    </div>
  {/if}
</div>

<style>
  .analyzer-container {
    padding: 1.5rem 2rem;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    overflow-y: auto;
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
    gap: 0.75rem;
    align-items: flex-end;
  }

  .input-group {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }

  .input-group label {
    font-size: var(--md-type-label-md);
    font-weight: 500;
    color: var(--md-on-surface-variant);
  }

  .error-banner {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    padding: 0.875rem 1.25rem;
    border-radius: var(--md-shape-md);
    font-size: var(--md-type-body-md);
  }

  .loading-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface);
    text-align: center;
  }

  .spinner {
    width: 40px;
    height: 40px;
    border: 3px solid var(--md-outline-variant);
    border-top-color: var(--md-primary);
    border-radius: var(--md-shape-full);
    animation: spin 0.8s linear infinite;
    margin-bottom: 1.25rem;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .empty-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-md);
    text-align: center;
    padding: 2rem;
  }

  .results-section {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    flex: 1;
    min-height: 0;
  }

  .stats-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 1rem;
  }

  .stat-card {
    background: var(--md-surface-container);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-lg);
    padding: 1.125rem 1.375rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    transition: background-color var(--md-motion-standard), box-shadow var(--md-motion-standard), transform var(--md-motion-standard);
  }

  .stat-card:hover {
    background: var(--md-surface-container-high);
    box-shadow: var(--md-elev-1);
    transform: translateY(-2px);
  }

  .stat-label {
    font-size: var(--md-type-label-md);
    color: var(--md-on-surface-variant);
    font-weight: 500;
  }

  .stat-value {
    font-size: 1.625rem;
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .table-container {
    flex: 1;
    overflow-y: auto;
    background: var(--md-surface-container-low);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
  }

  .col-index {
    color: var(--md-on-surface-variant);
    font-variant-numeric: tabular-nums;
  }

  .col-key code {
    font-family: var(--font-mono);
    font-size: 0.875em;
    background: var(--md-surface-container-highest);
    padding: 0.1875rem 0.4375rem;
    border-radius: var(--md-shape-sm);
    word-break: break-all;
  }

  .type-badge {
    display: inline-flex;
    align-items: center;
    font-size: var(--md-type-label-sm);
    font-weight: 600;
    letter-spacing: 0.03em;
    padding: 0.25rem 0.5625rem;
    border: 1px solid currentColor;
    border-radius: var(--md-shape-sm);
    background: transparent;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    background: transparent;
    border: none;
    color: var(--md-on-surface-variant);
    cursor: pointer;
    font-size: 1rem;
    padding: 0;
    border-radius: var(--md-shape-full);
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard);
  }

  .icon-btn:hover {
    background: color-mix(in srgb, var(--md-primary) 10%, transparent);
    color: var(--md-primary);
  }
</style>
