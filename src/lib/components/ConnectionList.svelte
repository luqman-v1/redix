<script lang="ts">
  import type { ConnectionConfig } from "$lib/types/connection";
  import { connections, activeConnection, connectToServer, disconnectFromServer } from "$lib/stores/connections";
  import { toasts } from "$lib/stores/toasts";
  import ConnectionForm from "./ConnectionForm.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let showForm = $state(false);
  let editingConnection = $state<ConnectionConfig | null>(null);
  let connectionList = $state<ConnectionConfig[]>([]);
  let active = $state<ConnectionConfig | null>(null);
  let deletingId = $state<string | null>(null);
  let connectingId = $state<string | null>(null);

  const UNCATEGORIZED = "Uncategorized";

  let groupedConnections = $derived((() => {
    const groups: Record<string, ConnectionConfig[]> = {};
    for (const conn of connectionList) {
      const folder = conn.folder || UNCATEGORIZED;
      if (!groups[folder]) groups[folder] = [];
      groups[folder].push(conn);
    }
    return Object.entries(groups).sort((a, b) => {
      if (a[0] === UNCATEGORIZED) return 1;
      if (b[0] === UNCATEGORIZED) return -1;
      return a[0].localeCompare(b[0]);
    }).map(([folder, conns]) => ({ folder, conns }));
  })());

  // ponytail: $derived(get(store)) only reads once — need manual subscribe for reactivity
  $effect(() => {
    const unsub = connections.subscribe((v) => { connectionList = v; });
    return unsub;
  });
  $effect(() => {
    const unsub = activeConnection.subscribe((v) => { active = v; });
    return unsub;
  });

  function openAdd() {
    editingConnection = null;
    showForm = true;
  }

  function openEdit(conn: ConnectionConfig) {
    editingConnection = conn;
    showForm = true;
  }

  function closeForm() {
    showForm = false;
    editingConnection = null;
  }

  async function handleDelete(conn: ConnectionConfig) {
    try {
      if (active?.id === conn.id) {
        await disconnectFromServer(conn.id);
      }
      await connections.remove(conn.id);
      deletingId = null;
    } catch (e) {
      toasts.add(String(e), "error");
    }
  }

  async function selectActive(conn: ConnectionConfig) {
    if (connectingId) return;
    connectingId = conn.id;
    try {
      await connectToServer(conn);
      onclose();
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      connectingId = null;
    }
  }

  function onBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget) {
      onclose();
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onBackdropClick}>
  <div class="modal">
    <div class="header">
      <h2 class="title">Connections</h2>
      <div class="header-actions">
        <button class="add-btn" onclick={openAdd}>+ Add</button>
        <button class="close-btn" aria-label="Close" onclick={onclose}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg></button>
      </div>
    </div>

    {#if connectionList.length === 0}
      <p class="empty">No connections yet</p>
    {:else}
      <ul class="list">
        {#each groupedConnections as group (group.folder)}
          <div class="folder-header">
            <span>{group.folder}</span>
          </div>
          {#each group.conns as conn (conn.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <li
              class="item"
              class:active={active?.id === conn.id}
              onclick={() => selectActive(conn)}
            >
              <div class="info">
                <span class="name">
                  {conn.name}
                  {#if connectingId === conn.id}
                    <span style="font-size:0.65rem; color:var(--color-accent); margin-left:0.25rem;">(Connecting...)</span>
                  {/if}
                </span>
                <span class="addr">{conn.host}:{conn.port}</span>
              </div>
              <div class="item-actions">
                {#if deletingId === conn.id}
                  <button
                    class="confirm-btn"
                    onclick={(e) => { e.stopPropagation(); handleDelete(conn); }}
                  >
                    Sure?
                  </button>
                  <button
                    class="icon-btn" aria-label="Cancel" title="Cancel"
                    onclick={(e) => { e.stopPropagation(); deletingId = null; }}
                  >
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg>
                  </button>
                {:else}
                  <button
                    class="icon-btn"
                    onclick={(e) => { e.stopPropagation(); openEdit(conn); }}
                    title="Edit"
                  >
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"></path></svg>
                  </button>
                  <button
                    class="icon-btn danger"
                    onclick={(e) => { e.stopPropagation(); deletingId = conn.id; }}
                    title="Delete"
                  >
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg>
                  </button>
                {/if}
              </div>
            </li>
          {/each}
        {/each}
      </ul>
    {/if}

  </div>

  {#if showForm}
    <ConnectionForm editing={editingConnection} onclose={closeForm} />
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: var(--md-scrim);
    display: flex;
    align-items: center;
    justify-content: center;
    animation: md-fade-in var(--md-motion-standard);
  }

  @keyframes md-fade-in {
    from { opacity: 0; }
    to { opacity: 1; }
  }

  .modal {
    background: var(--md-surface-container-high);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-xl);
    width: 36rem;
    max-width: 90vw;
    min-height: 24rem;
    max-height: 80vh;
    display: flex;
    flex-direction: column;
    box-shadow: var(--md-elev-3);
    overflow: hidden;
    animation: md-dialog-in var(--md-motion-emphasized);
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 1.25rem 1.5rem 0.75rem;
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .close-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    border-radius: var(--md-shape-full);
    background: none;
    border: none;
    color: var(--md-on-surface-variant);
    font-size: 1rem;
    cursor: pointer;
    line-height: 1;
  }

  .close-btn:hover {
    color: var(--md-on-surface);
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .title {
    font-size: var(--md-type-title-lg);
    font-weight: 500;
    color: var(--md-on-surface);
    margin: 0;
  }

  .add-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    min-height: 2.25rem;
    background: transparent;
    border: 1px solid var(--md-outline);
    border-radius: var(--md-shape-full);
    color: var(--md-primary);
    padding: 0.375rem 1rem;
    font-size: var(--md-type-label-lg);
    cursor: pointer;
    font-weight: 500;
    transition: background-color var(--md-motion-standard), box-shadow var(--md-motion-standard);
  }

  .add-btn:hover {
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
    box-shadow: var(--md-elev-1);
  }

  .empty {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-md);
    text-align: center;
    padding: 2rem 1.5rem;
    margin: 0;
  }

  .list {
    list-style: none;
    padding: 0.25rem 0.75rem 0.75rem;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
    overflow-y: auto;
    flex: 1;
  }

  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.625rem 0.75rem;
    border-radius: var(--md-shape-md);
    cursor: pointer;
    transition: background-color var(--md-motion-standard);
  }

  .folder-header {
    font-size: var(--md-type-label-md);
    font-weight: 600;
    color: var(--md-on-surface-variant);
    letter-spacing: 0.04em;
    padding: 0.875rem 0.75rem 0.375rem;
    display: flex;
    align-items: center;
  }

  .folder-header:first-child {
    padding-top: 0.375rem;
  }

  .item:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
  }

  .item.active {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
  }

  .item.active .name,
  .item.active .addr {
    color: var(--md-on-primary-container);
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
    min-width: 0;
  }

  .name {
    font-size: var(--md-type-body-md);
    font-weight: 500;
    color: var(--md-on-surface);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .addr {
    font-size: var(--md-type-body-sm);
    font-family: var(--font-mono);
    color: var(--md-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item.active .addr {
    opacity: 0.85;
  }

  .item-actions {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    opacity: 0;
    transition: opacity var(--md-motion-standard);
  }

  .item:hover .item-actions,
  .item:focus-within .item-actions {
    opacity: 1;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    background: none;
    border: none;
    cursor: pointer;
    font-size: var(--md-type-body-sm);
    padding: 0;
    border-radius: var(--md-shape-full);
    color: var(--md-on-surface-variant);
    line-height: 1;
  }

  .icon-btn:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    color: var(--md-on-surface);
  }

  .icon-btn.danger:hover {
    color: var(--md-error);
    background: color-mix(in srgb, var(--md-error) 10%, transparent);
  }

  .confirm-btn {
    background: var(--md-error);
    color: var(--md-on-error-container);
    border: none;
    border-radius: var(--md-shape-full);
    padding: 0.375rem 0.875rem;
    font-size: var(--md-type-label-md);
    font-weight: 600;
    cursor: pointer;
  }

  .confirm-btn:hover {
    filter: brightness(1.08);
  }
</style>
