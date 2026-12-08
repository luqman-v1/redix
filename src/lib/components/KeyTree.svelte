<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack, onMount } from "svelte";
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
  const MAX_SCAN_PAGES = 20;
  const MAX_KEYS = 10000;
  const HISTORY_KEY = "redix_search_history";

  let pattern = $state("*");
  let loading = $state(false);
  let allKeys = $state<{key: string; ttl: number}[]>([]);
  let displayedCount = $state(0);
  let tree = $state<TreeNode[]>([]);
  let expandedPaths = $state<Set<string>>(new Set());
  let keyCount = $state(0);
  let error = $state<string | null>(null);
  let searchHistory = $state<string[]>([]);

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

  onMount(() => {
    isMounted = true;
    loadSearchHistory();
    const interval = setInterval(() => { nowTick++; }, 1000);
    return () => { isMounted = false; clearInterval(interval); };
  });

  function updateTree() {
    const slice = allKeys.slice(0, displayedCount);
    keyCount = allKeys.length;
    tree = buildTree(slice, separator);
    if (tree.length <= 8) expandedPaths = new Set(tree.map((n) => n.path));
  }

  function toggleNode(path: string) {
    const next = new Set(expandedPaths);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    expandedPaths = next;
  }

  let currentCursor = $state(0);
  async function scanKeys(reset = true) {
    if (loading) return;
    loading = true;
    error = null;

    if (reset) {
      tree = [];
      allKeys = [];
      keyCount = 0;
      displayedCount = 0;
      currentCursor = 0;
      if (pattern) {
        saveSearchHistory(pattern);
      }
    }

    try {
      let newKeys: {key: string; ttl: number}[] = [];
      let c = currentCursor;
      let iterations = 0;
      
      const isWildcard = pattern.includes('*') || pattern.includes('?') || pattern.includes('[');
      if (!isWildcard && pattern) {
        // exact match fallback: single round-trip for type+ttl
        const meta = await invoke<{ type: string; ttl: number }>("get_key_meta", { connectionId, key: pattern });
        if (meta.type !== "none") {
          newKeys.push({ key: pattern, ttl: meta.ttl });
        }
        c = 0;
      } else {
        do {
          if (iterations > 0 && c === 0) break;
          const result = await invoke<{ cursor: number; keys: {key: string; ttl: number}[] }>(
            "scan_keys",
            {
              connectionId,
              cursor: c,
              count: 1000,
              pattern,
            }
          );
          if (!isMounted) return;
          c = result.cursor;
          newKeys.push(...result.keys);
          iterations++;
          // ponytail: removed iteration limit so sparse wildcard searches (e.g. foo:*) 
          // don't abort prematurely on huge DBs. Will scan until PAGE_SIZE found or DB end.
        } while (newKeys.length < PAGE_SIZE && c !== 0 && iterations < MAX_SCAN_PAGES);
      }

      currentCursor = c;
      const keyMap = new Map();
      for (const item of allKeys) keyMap.set(item.key, item);
      for (const item of newKeys) keyMap.set(item.key, item);
      allKeys = Array.from(keyMap.values()).slice(0, MAX_KEYS);
      displayedCount = allKeys.length;
      updateTree();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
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
    <button class="refresh-btn" onclick={() => scanKeys(true)} disabled={loading} title="Refresh">
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"></polyline><polyline points="1 20 1 14 7 14"></polyline><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path></svg>
    </button>
  </div>

  {#if error}
    <div class="error">{error}</div>
  {/if}

  <div class="tree-scroll">
    {#if loading && tree.length === 0}
      <div class="state-msg">Scanning keys...</div>
    {:else if !loading && keyCount === 0 && !error}
      <div class="state-msg">No keys found</div>
    {:else}
      <div class="tree-list">
        {#each tree as node (node.path)}
          <TreeNodeComponent {node} depth={0} {onselect} {expandedPaths} ontoggle={toggleNode} now={nowTick} />
        {/each}
      </div>
      {#if keyCount > 0 || currentCursor !== 0}
        <div class="key-count">
          Showing {displayedCount} keys
          {#if allKeys.length >= MAX_KEYS && currentCursor !== 0}
            (capped at {MAX_KEYS} — refine pattern)
          {:else if currentCursor === 0}
            (All loaded)
          {/if}
        </div>
        {#if currentCursor !== 0 && allKeys.length < MAX_KEYS}
          <button class="load-more-btn" onclick={() => scanKeys(false)} disabled={loading}>
            {loading ? 'Scanning DB...' : 'Scan More Keys'}
          </button>
        {/if}
      {/if}
    {/if}
  </div>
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

  .key-count {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
    padding: 0.625rem 0.5rem 0;
    border-top: 1px solid var(--md-outline-variant);
    margin-top: 0.5rem;
  }

  .load-more-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 2.25rem;
    margin: 0.5rem 0.5rem 0.25rem;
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
</style>
