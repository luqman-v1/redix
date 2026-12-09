<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";
  import type { McpStatus, McpSession } from "$lib/types/mcp";

  const POLL_MS = 3000;
  let status = $state<McpStatus | null>(null);
  let open = $state(false);
  let busy = $state(false);
  let now = $state(Math.floor(Date.now() / 1000));
  let wrapper: HTMLDivElement | null = $state(null);

  let agents = $derived(status?.sessions.length ?? 0);
  let tone = $derived(!status?.enabled ? "off" : agents > 0 ? "live" : "idle");

  async function refresh() {
    try {
      status = await invoke<McpStatus>("mcp_status");
      now = Math.floor(Date.now() / 1000);
    } catch {
      status = null;
    }
  }

  async function toggle() {
    if (!status || busy) return;
    busy = true;
    try {
      status = await invoke<McpStatus>("set_mcp_enabled", { enabled: !status.enabled });
      now = Math.floor(Date.now() / 1000);
    } catch (err) {
      toasts.add(`MCP toggle failed: ${err}`, "error");
    } finally {
      busy = false;
    }
  }

  function idleFor(session: McpSession) {
    const seconds = Math.max(0, now - session.lastSeen);
    if (seconds < 5) return "active now";
    if (seconds < 60) return `${seconds}s ago`;
    return `${Math.floor(seconds / 60)}m ago`;
  }

  function metaFor(session: McpSession) {
    const calls = session.toolCalls === 1 ? "1 call" : `${session.toolCalls} calls`;
    const last = session.lastTool ? `, last ${session.lastTool}` : "";
    return `pid ${session.pid}, ${calls}${last}`;
  }

  onMount(() => {
    refresh();
    const timer = setInterval(refresh, POLL_MS);
    const onPointerDown = (event: PointerEvent) => {
      if (open && wrapper && !wrapper.contains(event.target as Node)) open = false;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") open = false;
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      clearInterval(timer);
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  });
</script>

<div class="mcp" bind:this={wrapper}>
  <button
    class="mcp-button {tone}"
    aria-label="MCP server status"
    aria-expanded={open}
    title={status?.enabled
      ? `MCP server on. ${agents === 0 ? "No agents connected" : `${agents} agent${agents === 1 ? "" : "s"} connected`}`
      : "MCP server off"}
    onclick={() => (open = !open)}
  >
    <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <path d="M9 2v6"></path>
      <path d="M15 2v6"></path>
      <path d="M6 8h12v3a6 6 0 0 1-12 0z"></path>
      <path d="M12 17v5"></path>
    </svg>
    <span class="dot {tone}" aria-hidden="true"></span>
    {#if agents > 0 && status?.enabled}
      <span class="count">{agents}</span>
    {/if}
  </button>

  {#if open}
    <div class="panel">
      <div class="panel-row">
        <div>
          <div class="panel-title">MCP server</div>
          <div class="panel-sub">
            {#if !status}
              Status unavailable
            {:else if !status.enabled}
              Off: agents get an error instead of Redis access
            {:else if agents === 0}
              On: no agents connected
            {:else}
              On: {agents} agent{agents === 1 ? "" : "s"} connected
            {/if}
            {#if status?.enabled && agents === 0}
              <div class="hint">waiting for an agent to call a tool</div>
            {/if}
          </div>
        </div>
        <button
          class="switch"
          role="switch"
          aria-checked={status?.enabled ?? false}
          aria-label="Enable MCP access"
          disabled={!status || busy}
          onclick={toggle}
        >
          <span class="knob"></span>
        </button>
      </div>

      {#if status?.sessions.length}
        <ul class="sessions">
          {#each status.sessions as session (session.pid)}
            <li>
              <span class="row-head">
                <span class="client">{session.client}{session.version ? ` ${session.version}` : ''}</span>
                <span class="idle">{idleFor(session)}</span>
              </span>
              <span class="meta">{metaFor(session)}</span>
            </li>
          {/each}
        </ul>
      {/if}

      {#if status}
        <div class="setup">
          <div class="setup-label">Point an agent at</div>
          <code>{status.command} mcp</code>
        </div>
        <p class="note">
          Agents talk to Redix over stdio with its own connection pool. Turning this off stops
          running servers within a few seconds.
        </p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .mcp {
    position: relative;
    flex-shrink: 0;
    margin-right: 0.5rem;
  }

  .mcp-button {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    border-radius: var(--md-shape-full);
    border: 1px solid var(--md-outline-variant);
    background: var(--md-surface-container-high);
    color: var(--md-on-surface-variant);
    cursor: pointer;
    transition: background-color var(--md-motion-standard), color var(--md-motion-standard);
  }

  .mcp-button:hover {
    background: var(--md-surface-container-highest);
    color: var(--md-primary);
  }

  .mcp-button.off {
    color: var(--md-error);
  }

  .dot {
    position: absolute;
    top: 0.3rem;
    right: 0.3rem;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: var(--md-shape-full);
    background: var(--md-outline);
  }

  .dot.live {
    background: var(--md-success);
  }

  .dot.idle {
    background: var(--md-warning);
  }

  .dot.off {
    background: var(--md-error);
  }

  .count {
    position: absolute;
    bottom: 0.1rem;
    right: 0.1rem;
    min-width: 0.9rem;
    padding: 0 0.15rem;
    border-radius: var(--md-shape-full);
    background: var(--md-primary);
    color: var(--md-on-primary);
    font-size: 0.6rem;
    line-height: 0.9rem;
    text-align: center;
  }

  /* The sidebar is 20rem wide and scrolls; a 20rem popover anchored to the
     button's right edge was clipped at the left edge. 17.5rem fits inside. */
  .panel {
    position: absolute;
    top: calc(100% + 0.4rem);
    right: 0;
    width: 17.5rem;
    max-width: calc(100vw - 2rem);
    padding: 0.85rem;
    border-radius: var(--md-shape-md);
    border: 1px solid var(--md-outline-variant);
    background: var(--md-surface-container-high);
    color: var(--md-on-surface);
    box-shadow: var(--md-elev-3);
    z-index: 40;
  }

  .panel-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }

  .panel-title {
    font-size: 0.9rem;
    font-weight: 600;
  }

  .panel-sub {
    margin-top: 0.15rem;
    font-size: 0.78rem;
    color: var(--md-on-surface-variant);
  }

  .hint {
    margin-top: 0.2rem;
    font-size: 0.75rem;
    color: var(--md-on-surface-variant);
  }

  .switch {
    position: relative;
    flex-shrink: 0;
    width: 2.6rem;
    height: 1.5rem;
    padding: 0;
    border-radius: var(--md-shape-full);
    border: 1px solid var(--md-outline);
    background: var(--md-surface-container-lowest);
    cursor: pointer;
    transition: background-color var(--md-motion-standard), border-color var(--md-motion-standard);
  }

  .switch[aria-checked="true"] {
    background: var(--md-primary);
    border-color: var(--md-primary);
  }

  .switch:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .mcp-button:focus-visible,
  .switch:focus-visible {
    outline: 2px solid var(--md-primary);
    outline-offset: 2px;
  }

  .knob {
    position: absolute;
    top: 0.15rem;
    left: 0.15rem;
    width: 1rem;
    height: 1rem;
    border-radius: var(--md-shape-full);
    background: var(--md-on-surface-variant);
    transition: transform var(--md-motion-standard), background-color var(--md-motion-standard);
  }

  .switch[aria-checked="true"] .knob {
    transform: translateX(1.1rem);
    background: var(--md-on-primary);
  }

  .sessions {
    margin: 0.7rem 0 0;
    padding: 0 0.1rem 0 0;
    list-style: none;
    max-height: 11rem;
    overflow-y: auto;
  }

  .sessions li {
    padding: 0.4rem 0;
    border-top: 1px solid var(--md-outline-variant);
  }

  .row-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .client {
    font-size: 0.8rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .idle,
  .meta {
    color: var(--md-on-surface-variant);
    font-size: 0.75rem;
  }

  .idle {
    flex-shrink: 0;
  }

  .meta {
    display: block;
    margin-top: 0.1rem;
    overflow-wrap: anywhere;
  }

  .setup {
    margin-top: 0.75rem;
    padding-top: 0.6rem;
    border-top: 1px solid var(--md-outline-variant);
  }

  .setup-label {
    font-size: 0.75rem;
    color: var(--md-on-surface-variant);
  }

  .setup code {
    display: block;
    margin-top: 0.3rem;
    padding: 0.4rem 0.45rem;
    border-radius: var(--md-shape-xs);
    background: var(--md-surface-container-lowest);
    font-size: 0.75rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
    user-select: all;
  }

  .note {
    margin: 0.6rem 0 0;
    font-size: 0.75rem;
    line-height: 1.45;
    color: var(--md-on-surface-variant);
  }
</style>
