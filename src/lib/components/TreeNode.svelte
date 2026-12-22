<script lang="ts">
  import { untrack } from "svelte";
  import type { TreeNode } from "$lib/utils/tree-builder";
  import Self from "./TreeNode.svelte";
  import { onVisible } from "$lib/utils/visible";

  interface Props {
    node: TreeNode;
    depth: number;
    onselect: (key: string) => void;
    expandedPaths?: Set<string>;
    ontoggle?: (path: string) => void;
    now?: number;
    ttls: ReadonlyMap<string, number>;
    onvisible: (key: string) => void;
  }

  let { node, depth, onselect, expandedPaths, ontoggle, now = 0, ttls, onvisible }: Props = $props();
  let internalExpanded = $state(false);
  let isOpen = $derived(ontoggle && expandedPaths ? expandedPaths.has(node.path) : internalExpanded);

  function toggle() {
    if (ontoggle) ontoggle(node.path);
    else internalExpanded = !internalExpanded;
  }

  let baseTtl = $derived(ttls.get(node.path) ?? -1);
  let countdown = $state(0);
  let currentTtl = $derived(baseTtl > 0 ? baseTtl - countdown : baseTtl);

  $effect(() => {
    baseTtl;
    untrack(() => { countdown = 0; });
  });

  // Driven by the single parent interval (`now`), not per-leaf subscriptions.
  $effect(() => {
    const t = now;
    if (t <= 0) return;
    untrack(() => {
      if (baseTtl > 0 && baseTtl - countdown > 0) countdown++;
    });
  });

  function formatTtl(s: number): string {
    if (s <= 0) return "";
    if (s < 60) return `${s}s`;
    const m = Math.floor(s / 60);
    if (m < 60) return `${m}m ${s % 60}s`;
    const h = Math.floor(m / 60);
    return `${h}h ${m % 60}m`;
  }
</script>

{#if node.isLeaf}
  <button
    class="tree-item leaf"
    style:padding-left="{depth * 16 + 8}px"
    onclick={() => onselect(node.path)}
    use:onVisible={() => onvisible(node.path)}
  >
    <span class="toggle-spacer" aria-hidden="true"></span>
    <span class="leaf-dot" aria-hidden="true"></span>
    <span class="name">{node.name}</span>
    {#if currentTtl > 0}
      <span class="ttl-badge">{formatTtl(currentTtl)}</span>
    {/if}
  </button>
{:else}
  <button
    class="tree-item folder"
    style:padding-left="{depth * 16 + 8}px"
    onclick={toggle}
    aria-expanded={isOpen}
  >
    <span class="toggle" class:open={isOpen} aria-hidden="true">
      <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"></polyline></svg>
    </span>
    <span class="folder-icon" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
        {#if isOpen}
          <path d="M3 19V6a1 1 0 0 1 1-1h4.5l2 2.5H19a1 1 0 0 1 1 1V10"></path>
          <path d="M3 19l2.4-7.2a1 1 0 0 1 .95-.8H21a1 1 0 0 1 .95 1.3L19.8 18.3a1 1 0 0 1-.95.7H3z"></path>
        {:else}
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"></path>
        {/if}
      </svg>
    </span>
    <span class="name">{node.name}</span>
    <span class="badge">{node.count}</span>
  </button>
  {#if isOpen}
    {#each node.children as child (child.path)}
      <Self node={child} depth={depth + 1} {onselect} {expandedPaths} {ontoggle} {now} {ttls} {onvisible} />
    {/each}
  {/if}
{/if}

<style>
  .tree-item {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    width: 100%;
    min-height: 1.75rem;
    border: none;
    background: none;
    color: var(--md-on-surface);
    font-size: var(--md-type-body-sm);
    font-family: inherit;
    padding-top: 0.25rem;
    padding-bottom: 0.25rem;
    padding-right: 0.5rem;
    cursor: pointer;
    text-align: left;
    border-radius: var(--md-shape-sm);
    white-space: nowrap;
    user-select: none;
    -webkit-user-select: none;
    transition: background-color var(--md-motion-standard);
  }

  .tree-item:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .tree-item.folder {
    font-weight: 500;
  }

  .tree-item.leaf:hover .name {
    color: var(--md-primary);
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1rem;
    color: var(--md-on-surface-variant);
    flex-shrink: 0;
    transition: transform var(--md-motion-standard);
  }

  .toggle.open {
    transform: rotate(90deg);
  }

  .folder-icon {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--md-on-surface-variant);
    transition: color var(--md-motion-standard);
  }

  .tree-item.folder:hover .folder-icon {
    color: var(--md-primary);
  }

  .toggle-spacer {
    width: 1rem;
    flex-shrink: 0;
  }

  .leaf-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--md-shape-full);
    background: var(--md-secondary-container);
    flex-shrink: 0;
    margin: 0 2px;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color var(--md-motion-standard);
  }

  .badge {
    margin-left: auto;
    font-size: var(--md-type-label-sm);
    font-weight: 600;
    color: var(--md-on-surface-variant);
    background: var(--md-surface-container-high);
    padding: 0.125rem 0.4375rem;
    border-radius: var(--md-shape-full);
    flex-shrink: 0;
  }

  .ttl-badge {
    margin-left: auto;
    font-size: var(--md-type-label-sm);
    font-weight: 500;
    color: var(--md-on-surface-variant);
    background: var(--md-surface-container-high);
    padding: 0.125rem 0.4375rem;
    border-radius: var(--md-shape-full);
    font-family: var(--font-mono);
    flex-shrink: 0;
  }
</style>
