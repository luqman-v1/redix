<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { invoke } from "@tauri-apps/api/core";
  import { getVersion } from "@tauri-apps/api/app";
  import { listen } from "@tauri-apps/api/event";
  import Layout from "$lib/components/Layout.svelte";
  import ToastContainer from "$lib/components/ToastContainer.svelte";
  import ThemeToggle from "$lib/components/ThemeToggle.svelte";
  import McpIndicator from "$lib/components/McpIndicator.svelte";
  import ConnectionList from "$lib/components/ConnectionList.svelte";
  import KeyTree from "$lib/components/KeyTree.svelte";
  import Console from "$lib/components/Console.svelte";
  import PubSubViewer from "$lib/components/PubSubViewer.svelte";
  import MemoryAnalyzer from "$lib/components/MemoryAnalyzer.svelte";
  import SlowLogViewer from "$lib/components/SlowLogViewer.svelte";
  import ValueViewer from "$lib/components/viewers/ValueViewer.svelte";
  import PromptModal from "$lib/components/PromptModal.svelte";
  import AddKeyModal from "$lib/components/AddKeyModal.svelte";
  import Dashboard from "$lib/components/Dashboard.svelte";
  import { toasts } from "$lib/stores/toasts";
  import { connections, activeConnection, disconnectFromServer } from "$lib/stores/connections";
  import { theme } from "$lib/stores/theme";
  import { registerShortcuts } from "$lib/utils/shortcuts";
  import { checkForUpdate, type UpdateInfo } from "$lib/utils/version-check";
  import type { ConnectionConfig } from "$lib/types/connection";
  import {
    openConsoleTab as openConsole,
    openPubSubTab as openPubSub,
    openMemoryAnalyzerTab as openMemory,
    openSlowLogTab as openSlow,
    openKeyTab,
    closeTab as closeTabAt,
    closeOtherTabs as closeOthers,
    type Tab,
  } from "$lib/stores/tabs";
  import {
    selectKey,
    refreshKeyMeta,
    renameKey as renameKeyAction,
    setKeyTtl as setKeyTtlAction,
    deleteKey as deleteKeyAction,
    switchDatabase,
  } from "$lib/utils/key-actions";
  let active = $state<ConnectionConfig | null>(null);
  let openTabs = $state<Tab[]>([]);
  let activeTabIndex = $state(0);
  let appVersion = $state("");
  let updateInfo = $state<UpdateInfo | null>(null);
  let selectedKey = $derived(openTabs[activeTabIndex]?.key ?? null);
  let selectedKeyType = $derived(openTabs[activeTabIndex]?.type ?? null);
  let selectedKeyTtl = $derived(openTabs[activeTabIndex]?.ttl ?? null);
  let showConnections = $state(false);
  
  interface CommandLog { command: string; duration: number; timestamp: number; }
  let commandLogs = $state<CommandLog[]>([]);
  let showCommandLog = $state(false);
  
  let tabContextMenu = $state<{ x: number, y: number, index: number } | null>(null);

  function handleTabContextMenu(e: MouseEvent, index: number) {
    e.preventDefault();
    tabContextMenu = { x: e.clientX, y: e.clientY, index };
  }

  function closeAllTabs() {
    openTabs = [];
    activeTabIndex = 0;
    tabContextMenu = null;
  }

  function closeOtherTabs() {
    if (tabContextMenu) {
      const res = closeOthers(openTabs, tabContextMenu.index);
      openTabs = res.tabs;
      activeTabIndex = res.activeIndex;
      tabContextMenu = null;
    }
  }

  function applyTabResult(res: { tabs: Tab[]; activeIndex: number }) {
    openTabs = res.tabs;
    activeTabIndex = res.activeIndex;
  }

  function openConsoleTab() {
    applyTabResult(openConsole(openTabs, activeTabIndex));
  }

  function openPubSubTab() {
    applyTabResult(openPubSub(openTabs, activeTabIndex));
  }

  function openMemoryAnalyzerTab() {
    applyTabResult(openMemory(openTabs, activeTabIndex));
  }

  function openSlowLogTab() {
    applyTabResult(openSlow(openTabs, activeTabIndex));
  }

  let renamingKey = $state(false);
  let deletingKey = $state(false);
  let addingKey = $state(false);
  let lookingUpKey = $state(false);
  let editingTtl = $state(false);
  let refreshKeyCount = $state(0);

  // Show connections when there is no active connection. Untracked on
  // showConnections so dismissing the modal is not immediately undone by
  // this effect re-running; it still fires when the active connection drops.
  $effect(() => {
    active;
    untrack(() => {
      if (!active && !showConnections) {
        showConnections = true;
      }
    });
  });

  $effect(() => {
    const unsub = activeConnection.subscribe((v) => { active = v; });
    return unsub;
  });

  let treeRefreshTrigger = $state(0);

  onMount(() => {
    // Eagerly trigger connection store loading on client mount
    connections.load();

    const cleanup = registerShortcuts([
      {
        key: "t",
        ctrl: true,
        action: () => theme.toggle(),
        description: "Toggle theme",
      },
      {
        key: "k",
        ctrl: true,
        action: () => {
          openConsoleTab();
          // wait a tick for the console to mount, then focus
          requestAnimationFrame(() => {
            const input = document.querySelector<HTMLInputElement>("[data-console-input]");
            input?.focus();
          });
        },
        description: "Open console",
      },
      {
        key: "f",
        ctrl: true,
        action: () => {
          const input = document.querySelector<HTMLInputElement>(
            "[data-key-search]",
          );
          input?.focus();
        },
        description: "Focus key search",
      },
    ]);

    getVersion().then(async (v) => {
      appVersion = v;
      updateInfo = await checkForUpdate(v);
    });

    let unlistenPromise = listen<{command: string, duration: number}>("command-log", (e) => {
      commandLogs.push({
        command: e.payload.command,
        duration: e.payload.duration,
        timestamp: Date.now()
      });
      if (commandLogs.length > 200) commandLogs.shift();
    });

    return () => {
      cleanup();
      unlistenPromise.then(fn => fn());
    };
  });

  async function handleKeySelect(key: string) {
    const res = await selectKey(active, openTabs, activeTabIndex, key, openKeyTab);
    if (res) applyTabResult(res);
  }

  async function handleDisconnect() {
    if (active) {
      await disconnectFromServer(active.id);
      activeConnection.set(null);
      openTabs = [];
      activeTabIndex = 0;
    }
  }

  async function handleRename(newName: string) {
    if (!active || !selectedKey) return;
    const ok = await renameKeyAction(active, selectedKey, newName);
    if (ok) {
      openTabs[activeTabIndex].key = newName;
      renamingKey = false;
    }
  }

  async function handleSetTtl(newTtlStr: string) {
    if (!active || !selectedKey) return;
    const newTtl = await setKeyTtlAction(active, selectedKey, newTtlStr);
    if (newTtl !== null) {
      openTabs[activeTabIndex].ttl = newTtl;
      editingTtl = false;
    }
  }

  async function handleDeleteKey() {
    if (!active || !selectedKey) return;
    const ok = await deleteKeyAction(active, selectedKey);
    if (ok) {
      applyTabResult(closeTabAt(openTabs, activeTabIndex, activeTabIndex));
      deletingKey = false;
    }
  }

  async function handleRefreshKey() {
    const meta = await refreshKeyMeta(active, selectedKey);
    if (meta) {
      openTabs[activeTabIndex].type = meta.type;
      openTabs[activeTabIndex].ttl = meta.ttl;
      refreshKeyCount++;
    }
  }

  async function changeDb(e: Event) {
    if (!active) return;
    const newDb = Number((e.target as HTMLSelectElement).value);
    const switched = await switchDatabase(active, newDb, (c) => connections.save(c), (c) => activeConnection.set(c));
    if (switched) {
      openTabs = [];
      activeTabIndex = 0;
    }
  }

  function handleKeyAdded(keyName: string) {
    if (!active) return;
    addingKey = false;
    treeRefreshTrigger++;
    handleKeySelect(keyName);
  }

  function closeTab(index: number) {
    applyTabResult(closeTabAt(openTabs, activeTabIndex, index));
  }

  async function copyKeyToClipboard() {
    if (!selectedKey) return;
    try {
      await navigator.clipboard.writeText(selectedKey);
      toasts.add("Key copied to clipboard", "success");
    } catch (e) {
      toasts.add("Failed to copy key", "error");
    }
  }
</script>

{#snippet sidebar()}
  <div class="sidebar">
    <div class="sidebar-header">
      <div class="conn-group" style="flex: 1; margin-right: 0.5rem;">
        <button class="conn-selector" onclick={() => showConnections = true} title={active?.name}>
          <span class="conn-name">{active ? active.name : "Select Connection..."}</span>
          <span style="font-size:0.7em; opacity:0.7;">▼</span>
        </button>
        {#if active}
          <select class="db-selector" value={active.db} onchange={changeDb} title="Select Database">
            {#each Array(16) as _, i}
              <option value={i}>DB {i}</option>
            {/each}
          </select>
        {/if}
      </div>
      <ThemeToggle />
      <McpIndicator />
    </div>
    {#if active}
      <div class="sidebar-actions">
        <button class="action-btn primary-action" onclick={() => addingKey = true} title="Create a new key">
          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"></line><line x1="5" y1="12" x2="19" y2="12"></line></svg>
          New Key
        </button>
        <button class="action-btn icon-only" onclick={() => lookingUpKey = true} title="Lookup an exact key" aria-label="Lookup an exact key">
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>
        </button>
        <span class="action-sep" aria-hidden="true"></span>
        <button class="action-btn icon-only" title="Open Console (Ctrl+K)" onclick={openConsoleTab} aria-label="Open Console">
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="13 17 18 12 13 7"></polyline>
            <line x1="6" y1="17" x2="11" y2="12"></line>
            <line x1="6" y1="7" x2="11" y2="12"></line>
          </svg>
        </button>
        <button class="action-btn icon-only" title="Live Pub/Sub Viewer" onclick={openPubSubTab} aria-label="Live Pub/Sub Viewer">
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M4 11a9 9 0 0 1 9 9"></path>
            <path d="M4 4a16 16 0 0 1 16 16"></path>
            <circle cx="5" cy="19" r="1"></circle>
          </svg>
        </button>
        <button class="action-btn icon-only" title="Memory Analyzer" onclick={openMemoryAnalyzerTab} aria-label="Memory Analyzer">
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="10"></circle>
            <line x1="12" y1="16" x2="12" y2="12"></line>
            <line x1="12" y1="8" x2="12.01" y2="8"></line>
          </svg>
        </button>
        <button class="action-btn icon-only" title="Slow Log Viewer" onclick={openSlowLogTab} aria-label="Slow Log Viewer">
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="10"></circle>
            <polyline points="12 6 12 12 16 14"></polyline>
          </svg>
        </button>
      </div>
      <KeyTree
        connectionId={active.id}
        separator={active.key_separator}
        refreshTrigger={treeRefreshTrigger}
        onselect={handleKeySelect}
      />
      
      <div style="font-size: 0.65rem; color: var(--color-muted); text-align: center; padding-top: 0.5rem; opacity: 0.6; pointer-events: none;">
        Redix v{appVersion}
      </div>
    {/if}

    {#if updateInfo}
      {@const release = updateInfo}
      <button
        class="update-banner"
        title="Open the {release.latest} release on GitHub"
        onclick={() => openUrl(release.url)}
      >
        <span class="update-title">Update available</span>
        <span class="update-version">v{appVersion} &rarr; v{release.latest}</span>
      </button>
    {/if}
  </div>
{/snippet}

{#snippet main()}
  {#if active}
    {#if selectedKey}
      {#if openTabs.length > 0}
        <div class="tabs-bar">
          {#each openTabs as tab, i}
            <div 
              class="tab" 
              class:active={i === activeTabIndex} 
              onclick={() => activeTabIndex = i}
              onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') activeTabIndex = i; }}
              oncontextmenu={(e) => handleTabContextMenu(e, i)}
              role="tab"
              tabindex="0"
              aria-selected={i === activeTabIndex}
            >
              {#if tab.key === '__REDIS_CONSOLE__'}
                <span class="tab-title" title="Console"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"></polyline><line x1="12" y1="19" x2="20" y2="19"></line></svg>Console</span>
              {:else if tab.key === '__PUBSUB__'}
                <span class="tab-title" title="Pub/Sub"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 11a9 9 0 0 1 9 9"></path><path d="M4 4a16 16 0 0 1 16 16"></path><circle cx="5" cy="19" r="1"></circle></svg>Pub/Sub</span>
              {:else if tab.key === '__MEMORY_ANALYZER__'}
                <span class="tab-title" title="Memory Analyzer"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><line x1="12" y1="16" x2="12" y2="12"></line><line x1="12" y1="8" x2="12.01" y2="8"></line></svg>Memory</span>
              {:else if tab.key === '__SLOW_LOG__'}
                <span class="tab-title" title="Slow Log"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><polyline points="12 6 12 12 16 14"></polyline></svg>Slow Log</span>
              {:else}
                <span class="tab-title" title={tab.key}>{tab.key.split(active.key_separator || ":").pop() || tab.key}</span>
              {/if}
              <button class="tab-close" onclick={(e) => { e.stopPropagation(); closeTab(i); }}>&times;</button>
            </div>
          {/each}
        </div>
      {/if}

      {#if tabContextMenu}
        <div class="context-menu" style="left: {tabContextMenu.x}px; top: {tabContextMenu.y}px;">
          <button class="ctx-item" onclick={closeOtherTabs}>Close Others</button>
          <button class="ctx-item" onclick={closeAllTabs}>Close All</button>
        </div>
      {/if}

      {#if selectedKey === '__REDIS_CONSOLE__'}
        <div style="flex: 1; display: flex; flex-direction: column; overflow: hidden; min-height: 0;">
          <Console connectionId={active.id} onclose={() => closeTab(activeTabIndex)} />
        </div>
      {:else if selectedKey === '__PUBSUB__'}
        <div style="flex: 1; display: flex; flex-direction: column; overflow: hidden; min-height: 0;">
          <PubSubViewer config={active} />
        </div>
      {:else if selectedKey === '__MEMORY_ANALYZER__'}
        <div style="flex: 1; display: flex; flex-direction: column; overflow: hidden; min-height: 0;">
          <MemoryAnalyzer connectionId={active.id} onselect={handleKeySelect} />
        </div>
      {:else if selectedKey === '__SLOW_LOG__'}
        <div style="flex: 1; display: flex; flex-direction: column; overflow: hidden; min-height: 0;">
          <SlowLogViewer connectionId={active.id} />
        </div>
      {:else if selectedKeyType}
        {@const parts = selectedKey.split(active.key_separator || ":")}
        <div class="key-header">
          <div class="key-breadcrumb-wrap">
            <div class="key-breadcrumb" style="user-select: all;">{#each parts as part, i}<span class="breadcrumb-part">{part}</span>{#if i < parts.length - 1}<span class="breadcrumb-sep">{active.key_separator || ":"}</span>{/if}{/each}</div>
            <button class="icon-btn" onclick={copyKeyToClipboard} title="Copy full key path">
              <svg viewBox="0 0 24 24" width="14" height="14" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path></svg>
            </button>
          </div>
          <div class="key-meta">
            <span class="key-type-badge">{selectedKeyType}</span>
            {#if selectedKeyTtl !== null}
              <button class="key-ttl-badge clickable" title="Click to edit TTL" onclick={() => editingTtl = true}>
                TTL: {selectedKeyTtl < 0 ? "Infinite" : `${selectedKeyTtl}s`}
              </button>
            {/if}
            <div class="key-actions">
              <button class="icon-btn" onclick={handleRefreshKey} title="Refresh Data">
                <svg viewBox="0 0 24 24" width="14" height="14" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M21 2v6h-6"></path><path d="M3 12a9 9 0 0 1 15-6.7L21 8"></path><path d="M3 22v-6h6"></path><path d="M21 12a9 9 0 0 1-15 6.7L3 16"></path></svg>
              </button>
              <button class="icon-btn" onclick={() => renamingKey = true} title="Rename Key"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"></path></svg></button>
              {#if deletingKey}
                <button class="confirm-btn" onclick={handleDeleteKey}>Sure?</button>
                <button class="icon-btn" aria-label="Cancel delete" onclick={() => deletingKey = false}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg></button>
              {:else}
                <button class="icon-btn danger" onclick={() => deletingKey = true} title="Delete Key"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg></button>
              {/if}
            </div>
          </div>
        </div>
        
        {#key refreshKeyCount}
          <ValueViewer type={selectedKeyType} connectionId={active.id} key={selectedKey} />
        {/key}

        {#if renamingKey}
          <PromptModal
            title="Rename Key"
            initialValue={selectedKey}
            onSave={handleRename}
            onCancel={() => renamingKey = false}
          />
        {/if}

        {#if editingTtl}
          <PromptModal
            title="Edit TTL (seconds, -1 for infinite)"
            initialValue={String(selectedKeyTtl)}
            onSave={handleSetTtl}
            onCancel={() => editingTtl = false}
          />
        {/if}
      {/if}
    {:else}
      <Dashboard connectionId={active.id} name={active.name} />
    {/if}
  {:else}
    <div class="main-empty">
      <div class="empty-content">
        <div class="empty-logo">
          <img src="/logo.svg" alt="Redix Logo" />
        </div>
        <h2 class="empty-title">Redix</h2>
        <p class="empty-desc">Connect to a Redis server to get started</p>
        <button class="btn btn-primary btn-lg" onclick={() => showConnections = true}>Connect Now</button>
      </div>
    </div>
  {/if}
{/snippet}

{#snippet bottom()}
  <div class="bottom-panel">
    <div class="bottom-header">
      <span style="font-weight: 600; font-size: 0.75rem;">Command Log</span>
      <div style="display:flex; gap: 0.5rem; align-items:center;">
        <button class="clear-btn" onclick={() => commandLogs = []}>Clear</button>
        <button class="clear-btn" style="padding: 0 0.25rem; font-size: 0.8rem;" onclick={() => showCommandLog = false} title="Close Log"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg></button>
      </div>
    </div>
    <div class="bottom-content">
      {#each commandLogs.slice().reverse() as log}
        <div class="log-entry">
          <span class="log-time">{new Date(log.timestamp).toLocaleTimeString([], {hour12:false, hour:'2-digit', minute:'2-digit', second:'2-digit'})}</span>
          <span class="log-cmd">{log.command}</span>
          <span class="log-dur">{log.duration}ms</span>
        </div>
      {/each}
    </div>
  </div>
{/snippet}

<ToastContainer />
<Layout {sidebar} {main} {bottom} showBottom={active !== null && showCommandLog} />

{#if active}
  <button 
    class="log-toggle-btn"
    class:active={showCommandLog}
    onclick={() => showCommandLog = !showCommandLog}
    title="Toggle Command Log"
  >
    <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <polyline points="4 17 10 11 4 5"></polyline>
      <line x1="12" y1="19" x2="20" y2="19"></line>
    </svg>
  </button>
{/if}

{#if showConnections}
  <ConnectionList onclose={() => showConnections = false} />
{/if}

{#if addingKey && active}
  <AddKeyModal
    connectionId={active.id}
    onSave={handleKeyAdded}
    onCancel={() => addingKey = false}
  />
{/if}

{#if lookingUpKey && active}
  <PromptModal
    title="Lookup Key (Exact Match)"
    placeholder="Enter exact key name..."
    saveText="Find"
    savingText="Finding..."
    onSave={async (key) => { lookingUpKey = false; await handleKeySelect(key.trim()); }}
    onCancel={() => lookingUpKey = false}
  />
{/if}

<style>
  .sidebar {
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    height: 100%;
  }

  .sidebar-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .conn-group {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .conn-selector {
    background: var(--md-surface-container-high);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
    padding: 0.4375rem 0.875rem;
    color: var(--md-on-surface);
    font-size: var(--md-type-label-lg);
    font-weight: 500;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    flex: 1;
    min-width: 0;
    min-height: 2rem;
    transition: background-color var(--md-motion-standard), border-color var(--md-motion-standard), box-shadow var(--md-motion-standard);
  }

  .conn-selector:hover {
    border-color: var(--md-outline);
    background: var(--md-surface-container-highest);
    box-shadow: var(--md-elev-1);
  }

  .conn-name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .db-selector {
    width: auto !important;
    min-height: 2rem;
    border-radius: var(--md-shape-md) !important;
    background-color: var(--md-surface-container-high);
    font-size: var(--md-type-body-sm) !important;
    font-weight: 600;
    padding-top: 0.3125rem !important;
    padding-bottom: 0.3125rem !important;
  }

  .sidebar-actions {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0 0.125rem;
  }

  .action-sep {
    width: 1px;
    height: 1.25rem;
    background: var(--md-outline-variant);
    flex-shrink: 0;
    margin: 0 0.125rem;
  }

  .action-btn {
    min-height: 2rem;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--md-shape-full);
    padding: 0.3125rem 0.625rem;
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard), box-shadow var(--md-motion-standard);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    flex-shrink: 0;
  }

  .action-btn.primary-action {
    background: var(--md-primary);
    color: var(--md-on-primary);
    border-color: transparent;
    padding: 0.3125rem 0.875rem;
  }

  .action-btn.primary-action:hover {
    background: color-mix(in srgb, var(--md-primary) 92%, var(--md-surface-container-lowest));
    box-shadow: var(--md-elev-1);
    color: var(--md-on-primary);
  }

  .action-btn.icon-only {
    width: 2rem;
    height: 2rem;
    min-height: 2rem;
    padding: 0;
  }

  .action-btn:hover {
    color: var(--md-primary);
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
  }

  .update-banner {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.125rem;
    width: 100%;
    margin-top: 0.5rem;
    padding: 0.75rem 1rem;
    border: 1px solid var(--md-primary);
    border-radius: var(--md-shape-md);
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--md-motion-standard), box-shadow var(--md-motion-standard);
  }

  .update-banner:hover {
    background: color-mix(in srgb, var(--md-primary-container) 90%, var(--md-on-primary-container));
    box-shadow: var(--md-elev-1);
  }

  .update-title {
    font-size: var(--md-type-label-md);
    font-weight: 600;
  }

  .update-version {
    font-size: var(--md-type-body-sm);
    color: var(--md-on-primary-container);
    opacity: 0.8;
    font-family: var(--font-mono);
  }

  .main-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    background: transparent;
    color: var(--md-on-surface-variant);
  }

  .empty-content {
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    animation: fadeIn var(--md-motion-emphasized);
  }

  .empty-logo {
    width: 88px;
    height: 88px;
    margin-bottom: 1.25rem;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--md-primary-container);
    border-radius: var(--md-shape-xl);
    padding: 14px;
  }

  .empty-logo img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .empty-title {
    margin: 0 0 0.5rem 0;
    font-weight: 500;
    font-size: 2.25rem;
    letter-spacing: -0.01em;
    color: var(--md-on-surface);
  }

  .empty-desc {
    margin: 0 0 2rem 0;
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-md);
  }

  .bottom-panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--md-surface-container-low);
    border-top: 1px solid var(--md-outline-variant);
  }

  .bottom-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.375rem 0.75rem;
    background: var(--md-surface-container);
    border-bottom: 1px solid var(--md-outline-variant);
    color: var(--md-on-surface);
  }

  .clear-btn {
    background: transparent;
    border: none;
    color: var(--md-on-surface-variant);
    cursor: pointer;
    font-size: var(--md-type-body-sm);
    font-weight: 500;
    border-radius: var(--md-shape-full);
    padding: 0.25rem 0.625rem;
  }

  .clear-btn:hover {
    color: var(--md-primary);
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
  }

  .bottom-content {
    flex: 1;
    overflow-y: auto;
    padding: 0.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    font-family: var(--font-mono);
    font-size: var(--md-type-body-sm);
  }

  .log-entry {
    display: flex;
    gap: 0.75rem;
    padding: 0.375rem 0.5rem;
    border-radius: var(--md-shape-sm);
    align-items: flex-start;
  }

  .log-entry:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
  }

  .log-time {
    color: var(--md-on-surface-variant);
    min-width: 60px;
  }

  .log-cmd {
    color: var(--md-primary);
    flex: 1;
    word-break: break-all;
  }

  .log-dur {
    color: var(--md-on-surface-variant);
    text-align: right;
    min-width: 40px;
  }

  @keyframes fadeIn {
    from { opacity: 0; transform: translateY(8px); }
    to { opacity: 1; transform: translateY(0); }
  }

  .tabs-bar {
    display: flex;
    overflow-x: auto;
    background: var(--md-surface-container-low);
    border-bottom: 1px solid var(--md-outline-variant);
    scrollbar-width: none;
  }

  .tabs-bar::-webkit-scrollbar {
    display: none;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    padding: 0.5rem 0.75rem 0.5rem 1rem;
    min-height: 2.5rem;
    border-right: 1px solid var(--md-outline-variant);
    cursor: pointer;
    font-size: var(--md-type-body-md);
    font-weight: 500;
    color: var(--md-on-surface-variant);
    background: transparent;
    min-width: 0;
    max-width: 220px;
    border-radius: 0;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard);
  }

  .tab:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
    color: var(--md-on-surface);
  }

  .tab.active {
    background: color-mix(in srgb, var(--md-primary) 12%, var(--md-surface-container-low));
    color: var(--md-on-surface);
    box-shadow: inset 0 -2px 0 var(--md-primary);
  }

  .tab-title {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font-mono);
  }

  .tab-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: var(--md-shape-full);
    background: none;
    border: none;
    color: inherit;
    font-size: 0.875rem;
    line-height: 1;
    padding: 0;
    cursor: pointer;
    opacity: 0.65;
    flex-shrink: 0;
  }

  .tab-close:hover {
    opacity: 1;
    background: color-mix(in srgb, var(--md-on-surface) 10%, transparent);
  }

  .context-menu {
    position: fixed;
    z-index: 1000;
    background: var(--md-surface-container-high);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
    box-shadow: var(--md-elev-2);
    display: flex;
    flex-direction: column;
    padding: 0.375rem;
    min-width: 150px;
    animation: md-dialog-in var(--md-motion-standard);
  }

  .ctx-item {
    background: none;
    border: none;
    color: var(--md-on-surface);
    padding: 0.5625rem 0.75rem;
    text-align: left;
    font-size: var(--md-type-body-md);
    cursor: pointer;
    border-radius: var(--md-shape-sm);
  }

  .ctx-item:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .key-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    flex-wrap: wrap;
    padding: 0.75rem 1.25rem;
    border-bottom: 1px solid var(--md-outline-variant);
    background: var(--md-surface-container-low);
  }

  .key-breadcrumb-wrap {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    min-width: 0;
  }

  .key-breadcrumb {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    font-size: var(--md-type-body-md);
    font-family: var(--font-mono);
    color: var(--md-on-surface);
    background: var(--md-surface-container-highest);
    padding: 0.375rem 0.875rem;
    border-radius: var(--md-shape-full);
    overflow-wrap: anywhere;
  }

  .breadcrumb-part {
    font-weight: 500;
  }

  .breadcrumb-sep {
    color: var(--md-on-surface-variant);
    margin: 0 0.25rem;
  }

  .key-meta {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-shrink: 0;
  }

  .key-type-badge {
    font-size: var(--md-type-label-md);
    padding: 0.3125rem 0.75rem;
    border-radius: var(--md-shape-sm);
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    font-weight: 600;
    flex-shrink: 0;
  }

  .key-ttl-badge {
    font-size: var(--md-type-label-md);
    padding: 0.3125rem 0.75rem;
    border-radius: var(--md-shape-sm);
    background: transparent;
    border: 1px solid var(--md-outline);
    color: var(--md-on-surface-variant);
    font-weight: 500;
    white-space: nowrap;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard), border-color var(--md-motion-standard);
  }

  .key-ttl-badge.clickable {
    cursor: pointer;
  }

  .key-ttl-badge.clickable:hover {
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
    color: var(--md-primary);
    border-color: var(--md-primary);
  }

  .log-toggle-btn {
    position: fixed;
    bottom: 1rem;
    left: 1rem;
    z-index: 50;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: var(--md-shape-md);
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
    border: none;
    cursor: pointer;
    box-shadow: var(--md-elev-2);
    transition: background-color var(--md-motion-standard), box-shadow var(--md-motion-standard), transform var(--md-motion-standard);
  }

  .log-toggle-btn:hover {
    box-shadow: var(--md-elev-3);
    transform: translateY(-1px);
  }

  .log-toggle-btn.active {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
  }

  .key-actions {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    margin-left: 0.5rem;
    padding-left: 0.625rem;
    border-left: 1px solid var(--md-outline-variant);
  }

  .icon-btn {
    background: transparent;
    border: none;
    color: var(--md-on-surface-variant);
    font-size: 1rem;
    cursor: pointer;
    width: 2rem;
    height: 2rem;
    padding: 0;
    border-radius: var(--md-shape-full);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard);
  }

  .icon-btn:hover {
    color: var(--md-on-surface);
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .icon-btn.danger:hover {
    color: var(--md-error);
    background: color-mix(in srgb, var(--md-error) 10%, transparent);
  }

  .confirm-btn {
    background: var(--md-error);
    color: var(--md-error-container);
    border: none;
    border-radius: var(--md-shape-full);
    padding: 0.25rem 0.625rem;
    font-size: var(--md-type-label-md);
    font-weight: 600;
    cursor: pointer;
    box-shadow: var(--md-elev-1);
  }

  .confirm-btn:hover {
    filter: brightness(1.08);
  }
</style>
