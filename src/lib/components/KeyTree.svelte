<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack, onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { buildTree } from "$lib/utils/tree-builder";
  import type { TreeNode } from "$lib/utils/tree-builder";
  import TreeNodeComponent from "./TreeNode.svelte";

  interface Props {
    connectionId: string;
    separator: string;
    refreshTrigger?: number;
    onselect: (key: string) => void;
  }

  let { connectionId, separator, refreshTrigger = 0, onselect }: Props = $props();

  const PAGE_SIZE = 500;
  // SCAN COUNT is per command; a smaller one keeps each command cheap, so a
  // sparse pattern needs more rounds to cover the same ground.
  const SCAN_COUNT = 200;
  const MAX_SCAN_PAGES = 50;
  // Pause between rounds so a long scan reaches the server as a trickle, not a burst.
  const SCAN_ROUND_DELAY_MS = 50;
  const MAX_KEYS = 10000;
  // The tree is not virtualized, so "Load All" stops here instead of letting
  // a huge database freeze the sidebar.
  const LOAD_ALL_MAX_KEYS = 50000;
  // Past this many keys in the database, Load All asks before it starts.
  const CONFIRM_LOAD_ALL_ABOVE = 100000;
  const HISTORY_KEY = "redix_search_history";

  // Visible leaves are collected for this long, then their TTLs go out as one pipeline.
  const TTL_BATCH_DELAY_MS = 100;
  const TTL_BATCH_MAX = 100;

  type ScanPage = { cursor: number; keys: string[] };

  let pattern = $state("*");
  let loading = $state(false);
  let loadingAll = $state(false);
  let stopping = $state(false);
  let stopped = $state(false);
  let confirmingLoadAll = $state(false);
  let checkingSize = $state(false);
  let dbSize = $state(0);
  let tree = $state.raw<TreeNode[]>([]);
  let expandedPaths = $state<Set<string>>(new Set());
  let keyCount = $state(0);
  let error = $state<string | null>(null);
  let searchHistory = $state<string[]>([]);

  // Plain collections: a scan adds thousands of keys per round, and deep
  // reactivity on every one of them would cost more than rendering them.
  let scannedKeys: string[] = [];
  let seenKeys = new Set<string>();
  let knownRoots = new Set<string>();
  // Resuming a scan must keep using the pattern that produced its cursor,
  // even if the input has been edited since.
  let activePattern = "*";
  let scanId = 0;
  let lastRender = 0;

  function loadSearchHistory() {
    try {
      const saved = localStorage.getItem(HISTORY_KEY);
      if (saved) {
        searchHistory = JSON.parse(saved);
      }
    } catch {}
  }

  function saveSearchHistory(term: string) {
    if (!term || term.trim() === "" || term.trim() === "*") return;
    const cleanTerm = term.trim();
    const filtered = searchHistory.filter((item) => item !== cleanTerm);
    const updated = [cleanTerm, ...filtered].slice(0, 20);
    searchHistory = updated;
    try {
      localStorage.setItem(HISTORY_KEY, JSON.stringify(updated));
    } catch {}
  }

  let showHistory = $state(false);
  let filteredHistory = $derived(
    searchHistory.filter(
      (item) => !pattern || pattern === "*" || item.toLowerCase().includes(pattern.toLowerCase())
    )
  );

  function selectHistoryItem(item: string) {
    pattern = item;
    showHistory = false;
    scanKeys(true);
  }

  function clearHistory(e: MouseEvent) {
    e.stopPropagation();
    searchHistory = [];
    try {
      localStorage.removeItem(HISTORY_KEY);
    } catch {}
  }

  let isMounted = false;
  let nowTick = $state(0);

  // SCAN returns names only. A TTL is fetched once a leaf scrolls into view
  // and cached until the next reset.
  const ttls = new SvelteMap<string, number>();
  const ttlRequested = new Set<string>();
  const ttlQueue = new Set<string>();
  let ttlTimer: number | undefined;
  let ttlEpoch = 0;

  function requestTtl(key: string) {
    if (ttlRequested.has(key)) return;
    ttlRequested.add(key);
    ttlQueue.add(key);
    ttlTimer ??= window.setTimeout(flushTtls, TTL_BATCH_DELAY_MS);
  }

  async function flushTtls() {
    ttlTimer = undefined;
    const epoch = ttlEpoch;
    const batch = [...ttlQueue].slice(0, TTL_BATCH_MAX);
    for (const key of batch) ttlQueue.delete(key);
    if (ttlQueue.size > 0) ttlTimer = window.setTimeout(flushTtls, TTL_BATCH_DELAY_MS);
    if (batch.length === 0) return;

    let values: number[];
    try {
      values = await invoke<number[]>("get_keys_ttl", { connectionId, keys: batch });
    } catch {
      // -1 hides the badge; the keys stay marked as requested so a failing
      // server is not hit again on every scroll.
      values = [];
    }
    if (epoch !== ttlEpoch || !isMounted) return;
    batch.forEach((key, i) => ttls.set(key, values[i] ?? -1));
  }

  function resetTtls() {
    ttlEpoch++;
    clearTimeout(ttlTimer);
    ttlTimer = undefined;
    ttlQueue.clear();
    ttlRequested.clear();
    ttls.clear();
  }

  onMount(() => {
    isMounted = true;
    loadSearchHistory();
    const interval = setInterval(() => { nowTick++; }, 1000);
    document.addEventListener("keydown", handleKeydown);
    return () => {
      isMounted = false;
      clearInterval(interval);
      clearTimeout(ttlTimer);
      document.removeEventListener("keydown", handleKeydown);
    };
  });

  function renderTree(force = false) {
    keyCount = scannedKeys.length;
    const now = performance.now();
    // buildTree walks every key, so repaint less often as the scan grows.
    if (!force && now - lastRender < Math.max(250, scannedKeys.length / 100)) return;
    lastRender = now;
    tree = buildTree(scannedKeys, separator);
    expandNewRoots();
  }

  // Only roots seen for the first time open themselves, so a folder the user
  // collapsed stays collapsed while the scan keeps streaming in.
  function expandNewRoots() {
    const fresh = tree.filter((node) => !knownRoots.has(node.path));
    if (fresh.length === 0) return;
    for (const node of fresh) knownRoots.add(node.path);
    if (tree.length > 8) return;
    const next = new Set(expandedPaths);
    for (const node of fresh) next.add(node.path);
    expandedPaths = next;
  }

  function toggleNode(path: string) {
    const next = new Set(expandedPaths);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    expandedPaths = next;
  }

  let currentCursor = $state(0);

  function cancelScan() {
    stopping = true;
  }

  // Escape stops a running scan. A dialog on top owns Escape, so it is left alone.
  function handleKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented || document.querySelector(".backdrop")) return;
    if (loading) {
      e.preventDefault();
      cancelScan();
    } else if (confirmingLoadAll) {
      confirmingLoadAll = false;
    }
  }

  // SCAN walks every key even when the pattern matches few, so the cost of
  // Load All follows the database size, not the match count.
  async function requestLoadAll() {
    if (checkingSize) return;
    checkingSize = true;
    const size = await fetchDbSize();
    checkingSize = false;
    if (!isMounted) return;
    if (size !== null && size > CONFIRM_LOAD_ALL_ABOVE) {
      dbSize = size;
      confirmingLoadAll = true;
      return;
    }
    scanKeys(false, true);
  }

  function confirmLoadAll() {
    confirmingLoadAll = false;
    scanKeys(false, true);
  }

  // An unreadable size must not block Load All, so a failure means "no warning".
  async function fetchDbSize(): Promise<number | null> {
    try {
      const response = await invoke<{ result: { type: string; value: number } }>("execute_command", {
        connectionId,
        command: "DBSIZE",
      });
      return response.result.type === "Integer" ? response.result.value : null;
    } catch {
      return null;
    }
  }

  async function scanKeys(reset = true, all = false) {
    if (loading && !reset) return;
    const id = ++scanId;
    stopping = false;
    loading = true;
    loadingAll = all;
    stopped = false;
    confirmingLoadAll = false;
    error = null;
    if (reset) resetKeys();

    try {
      if (isExactKey(activePattern)) await loadExactKey(id);
      else await streamKeys(id, all);
      if (id !== scanId || !isMounted) return;
      stopped = stopping;
      renderTree(true);
    } catch (e) {
      if (id === scanId) error = e instanceof Error ? e.message : String(e);
    } finally {
      // A newer scan owns these flags once it has started.
      if (id === scanId) {
        loading = false;
        loadingAll = false;
        stopping = false;
      }
    }
  }

  function resetKeys() {
    scannedKeys = [];
    seenKeys = new Set();
    knownRoots = new Set();
    tree = [];
    keyCount = 0;
    currentCursor = 0;
    lastRender = 0;
    resetTtls();
    activePattern = pattern;
    if (pattern) saveSearchHistory(pattern);
  }

  function isExactKey(candidate: string) {
    return candidate !== "" && !/[*?[]/.test(candidate);
  }

  // One round-trip for type and ttl; SCAN would walk the whole keyspace.
  async function loadExactKey(id: number) {
    const meta = await invoke<{ type: string; ttl: number }>("get_key_meta", {
      connectionId,
      key: activePattern,
    });
    if (id !== scanId || !isMounted) return;
    currentCursor = 0;
    if (meta.type === "none") return;
    addKeys([activePattern]);
    ttlRequested.add(activePattern);
    ttls.set(activePattern, meta.ttl);
  }

  // Each SCAN round lands in the tree as it arrives, so results appear while
  // the scan is still running and Stop keeps whatever was found.
  async function streamKeys(id: number, all: boolean) {
    const cap = all ? LOAD_ALL_MAX_KEYS : MAX_KEYS;
    const startCount = scannedKeys.length;
    let rounds = 0;
    do {
      if (rounds > 0) {
        await new Promise((resolve) => setTimeout(resolve, SCAN_ROUND_DELAY_MS));
        if (id !== scanId || !isMounted) return;
        if (stopping) break;
      }
      const page = await invoke<ScanPage>("scan_keys", {
        connectionId,
        cursor: currentCursor,
        count: SCAN_COUNT,
        pattern: activePattern,
      });
      if (id !== scanId || !isMounted) return;
      currentCursor = page.cursor;
      addKeys(page.keys);
      rounds++;
      renderTree();
    } while (
      currentCursor !== 0 &&
      !stopping &&
      scannedKeys.length < cap &&
      (all || (scannedKeys.length - startCount < PAGE_SIZE && rounds < MAX_SCAN_PAGES))
    );
  }

  function addKeys(batch: string[]) {
    for (const key of batch) {
      if (seenKeys.has(key)) continue;
      seenKeys.add(key);
      scannedKeys.push(key);
    }
  }

  // auto-scan when connectionId or refreshTrigger changes
  $effect(() => {
    // Read the values so effect tracks them
    const currentConn = connectionId;
    const trigger = refreshTrigger;
    
    if (currentConn) {
      untrack(() => {
        // If trigger changed, reset the list completely
        scanKeys(trigger > 0);
      });
    }
  });
</script>

<div class="key-tree">
  <div class="toolbar">
    <div class="search-input-wrap">
      <input
        data-key-search
        class="pattern-input"
        type="text"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        bind:value={pattern}
        placeholder="Filter pattern (e.g. user:*)"
        onfocus={() => (showHistory = true)}
        onblur={() => setTimeout(() => (showHistory = false), 200)}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            showHistory = false;
            scanKeys(true);
          }
        }}
      />
      {#if showHistory && filteredHistory.length > 0}
        <div class="history-dropdown">
          <div class="history-header">
            <span>Recent Searches</span>
            <button type="button" class="clear-history-btn" onmousedown={clearHistory}>Clear</button>
          </div>
          {#each filteredHistory as item}
            <button
              type="button"
              class="history-item"
              onmousedown={() => selectHistoryItem(item)}
            >
              <span class="history-icon" aria-hidden="true"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg></span>
              <span class="history-text">{item}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
    <button class="refresh-btn" onclick={() => scanKeys(true)} title="Refresh">
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"></polyline><polyline points="1 20 1 14 7 14"></polyline><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path></svg>
    </button>
  </div>

  {#if error}
    <div class="error">{error}</div>
  {/if}

  <div class="tree-scroll">
    {#if tree.length > 0}
      <div class="tree-list">
        {#each tree as node (node.path)}
          <TreeNodeComponent
            {node}
            depth={0}
            {onselect}
            {expandedPaths}
            ontoggle={toggleNode}
            now={nowTick}
            {ttls}
            onvisible={requestTtl}
          />
        {/each}
      </div>
    {:else if !loading && !error}
      <div class="state-msg">
        {currentCursor === 0 ? "No keys found" : "No matches yet. Scan more to keep looking."}
      </div>
    {/if}
  </div>

  {#if loading}
    <div class="scan-status">
      <span class="spinner" aria-hidden="true"></span>
      <span class="scan-text">
        {loadingAll ? "Loading all" : "Scanning"}: {keyCount.toLocaleString()} found
      </span>
      <button class="stop-btn" onclick={cancelScan} disabled={stopping} title="Stop scanning (Esc)">
        {stopping ? "Stopping..." : "Stop"}
      </button>
    </div>
  {:else if keyCount > 0 || currentCursor !== 0}
    <div class="key-count">
      Showing {keyCount.toLocaleString()} {keyCount === 1 ? "key" : "keys"}
      {#if currentCursor === 0}
        (All loaded)
      {:else if keyCount >= LOAD_ALL_MAX_KEYS}
        (capped at {LOAD_ALL_MAX_KEYS.toLocaleString()}, refine pattern)
      {:else if stopped}
        (stopped)
      {:else}
        (more available)
      {/if}
    </div>
    {#if confirmingLoadAll}
      <div class="confirm-load-all">
        <p>
          This database has about {dbSize.toLocaleString()} keys. Load All walks every one of them
          and shows at most {LOAD_ALL_MAX_KEYS.toLocaleString()}. It can be slow; press Esc to stop.
        </p>
        <div class="scan-actions">
          <button class="load-more-btn load-all-btn" onclick={confirmLoadAll}>Load All</button>
          <button class="load-more-btn" onclick={() => (confirmingLoadAll = false)}>Cancel</button>
        </div>
      </div>
    {:else if currentCursor !== 0 && keyCount < LOAD_ALL_MAX_KEYS}
      <div class="scan-actions">
        {#if keyCount < MAX_KEYS}
          <button class="load-more-btn" onclick={() => scanKeys(false)}>Scan More Keys</button>
        {/if}
        <button
          class="load-more-btn load-all-btn"
          onclick={requestLoadAll}
          disabled={checkingSize}
          title="Scan the whole database. Can be slow on large databases; press Stop or Esc at any time."
        >{checkingSize ? "Checking..." : "Load All Keys"}</button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .key-tree {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
    flex: 1;
  }

  .toolbar {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  .search-input-wrap {
    position: relative;
    flex: 1;
    display: flex;
  }

  .history-dropdown {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    background: var(--md-surface-container-high);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
    box-shadow: var(--md-elev-2);
    z-index: 100;
    display: flex;
    flex-direction: column;
    padding: 0.375rem;
    max-height: 220px;
    overflow-y: auto;
    animation: md-dialog-in var(--md-motion-standard);
  }

  .history-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.375rem 0.5rem;
    font-size: var(--md-type-label-sm);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--md-on-surface-variant);
    border-bottom: 1px solid var(--md-outline-variant);
    margin-bottom: 0.25rem;
  }

  .clear-history-btn {
    display: inline-flex;
    align-items: center;
    min-height: 1.75rem;
    padding: 0.125rem 0.5rem;
    border-radius: var(--md-shape-full);
    font-size: var(--md-type-label-sm);
    font-weight: 500;
    color: var(--md-error);
    background: none;
    border: none;
    cursor: pointer;
  }

  .clear-history-btn:hover {
    background: color-mix(in srgb, var(--md-error) 8%, transparent);
    text-decoration: none;
  }

  .history-item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem;
    border: none;
    background: none;
    color: var(--md-on-surface);
    font-size: var(--md-type-body-sm);
    text-align: left;
    border-radius: var(--md-shape-sm);
    cursor: pointer;
    width: 100%;
  }

  .history-item:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    color: var(--md-primary);
  }

  .history-icon {
    display: inline-flex;
    color: var(--md-on-surface-variant);
    flex-shrink: 0;
  }

  .history-text {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pattern-input {
    flex: 1;
    min-height: 2.25rem;
    border-radius: var(--md-shape-full) !important;
    padding: 0.4375rem 1rem !important;
  }

  .refresh-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    flex-shrink: 0;
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-full);
    background: var(--md-surface-container-high);
    color: var(--md-on-surface-variant);
    cursor: pointer;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard), box-shadow var(--md-motion-standard);
  }

  .refresh-btn:hover:not(:disabled) {
    background: var(--md-surface-container-highest);
    color: var(--md-primary);
    box-shadow: var(--md-elev-1);
  }

  .error {
    color: var(--md-error);
    font-size: var(--md-type-body-sm);
    padding: 0.25rem 0;
  }

  .tree-scroll {
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    padding-right: 0.125rem;
  }

  .tree-list {
    display: flex;
    flex-direction: column;
  }

  .state-msg {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
    text-align: center;
    padding: 1.25rem 0.5rem;
  }

  .key-count,
  .scan-status {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
    padding: 0.625rem 0.5rem 0;
    border-top: 1px solid var(--md-outline-variant);
  }

  .scan-status {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .scan-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spinner {
    width: 0.875rem;
    height: 0.875rem;
    flex-shrink: 0;
    border: 2px solid var(--md-outline-variant);
    border-top-color: var(--md-primary);
    border-radius: var(--md-shape-full);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner { animation-duration: 2.4s; }
  }

  .stop-btn {
    flex-shrink: 0;
    min-height: 1.75rem;
    padding: 0.125rem 0.875rem;
    border: 1px solid var(--md-outline);
    border-radius: var(--md-shape-full);
    background: transparent;
    color: var(--md-primary);
    font: inherit;
    font-size: var(--md-type-body-sm);
    font-weight: 500;
    cursor: pointer;
    transition: background-color var(--md-motion-standard);
  }

  .stop-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
  }

  .stop-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .stop-btn:focus-visible,
  .load-more-btn:focus-visible {
    outline: 2px solid var(--md-primary);
    outline-offset: 2px;
  }

  .scan-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0 0.5rem 0.25rem;
  }

  .load-more-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 2.25rem;
    margin: 0;
    padding: 0.375rem 1rem;
    border: 1px solid var(--md-outline);
    border-radius: var(--md-shape-full);
    background: transparent;
    color: var(--md-primary);
    font-weight: 500;
    cursor: pointer;
    font-size: var(--md-type-body-sm);
    font-family: inherit;
    text-align: center;
    transition: background-color var(--md-motion-standard), box-shadow var(--md-motion-standard);
  }

  .load-more-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
    box-shadow: var(--md-elev-1);
  }

  .load-all-btn {
    color: var(--md-error);
  }

  .load-all-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-error) 8%, transparent);
  }

  .confirm-load-all {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0 0.5rem 0.25rem;
  }

  .confirm-load-all p {
    margin: 0;
    font-size: var(--md-type-body-sm);
    line-height: 1.45;
    color: var(--md-on-surface-variant);
  }

  .confirm-load-all .scan-actions {
    padding: 0;
  }
</style>
