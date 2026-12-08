<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onMount, onDestroy } from "svelte";
  import type { ConnectionConfig } from "$lib/types/connection";

  interface Props {
    config: ConnectionConfig;
  }

  let { config }: Props = $props();

  let channel = $state("");
  let isSubscribed = $state(false);
  let messages = $state<{ time: Date; channel: string; payload: string }[]>([]);
  let reversedMessages = $derived(messages.slice().reverse());
  let unlisten: UnlistenFn | null = null;
  let error = $state("");
  let subscriptionId = $state<string | null>(null);

  async function handleSubscribe() {
    if (!channel.trim()) return;
    error = "";
    
    try {
      if (isSubscribed && subscriptionId) {
        await invoke("unsubscribe_channel", { subId: subscriptionId });
        isSubscribed = false;
        subscriptionId = null;
        if (unlisten) {
          unlisten();
          unlisten = null;
        }
      } else {
        // Clear messages on new subscription?
        // messages = [];
        
        subscriptionId = await invoke<string>("subscribe_channel", {
          config,
          channel: channel.trim(),
        });
        
        isSubscribed = true;
        
        unlisten = await listen<{ channel: string; payload: string }>(`pubsub-${subscriptionId}`, (event) => {
          messages.push({
            time: new Date(),
            channel: event.payload.channel,
            payload: event.payload.payload,
          });
          if (messages.length > 10000) {
            messages.shift();
          }
        });
      }
    } catch (e) {
      error = String(e);
      isSubscribed = false;
    }
  }

  onDestroy(async () => {
    if (unlisten) unlisten();
    if (subscriptionId) {
      try {
        await invoke("unsubscribe_channel", { subId: subscriptionId });
      } catch (e) {}
    }
  });
</script>

<div class="pubsub-wrapper">
  <div class="pubsub-header">
    <div class="input-group">
      <input 
        type="text" 
        bind:value={channel} 
        placeholder="Channel name (e.g. events, user:*)" 
        disabled={isSubscribed}
        autocapitalize="off"
        autocomplete="off"
        autocorrect="off"
        spellcheck="false"
      />
      <button class="btn btn-primary" onclick={handleSubscribe} disabled={!channel.trim()}>
        {isSubscribed ? "Unsubscribe" : "Subscribe"}
      </button>
      <button class="btn" onclick={() => messages = []} disabled={messages.length === 0}>
        Clear
      </button>
    </div>
    {#if error}
      <div class="error">{error}</div>
    {/if}
  </div>

  <div class="pubsub-body">
    {#if messages.length === 0}
      <div class="empty">No messages received yet.</div>
    {:else}
      <div class="messages">
        {#each reversedMessages as msg}
          <div class="msg-row">
            <span class="time">{msg.time.toLocaleTimeString()}</span>
            <span class="channel">{msg.channel}</span>
            <span class="payload">{msg.payload}</span>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .pubsub-wrapper {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    padding: 1.25rem 1.5rem;
    gap: 1rem;
    background: var(--md-surface-container-lowest);
    color: var(--md-on-surface);
  }

  .pubsub-header {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .input-group {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }

  .input-group input {
    flex: 1;
    min-width: 200px;
  }

  .error {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    padding: 0.75rem 1rem;
    border-radius: var(--md-shape-sm);
    font-size: var(--md-type-body-sm);
  }

  .pubsub-body {
    flex: 1;
    min-height: 0;
    background: var(--md-surface-container-low);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .empty {
    padding: 3rem 1rem;
    text-align: center;
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-md);
  }

  .messages {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .msg-row {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
    padding: 0.625rem 1rem;
    border-bottom: 1px solid var(--md-outline-variant);
    font-family: var(--font-mono);
    font-size: var(--md-type-body-sm);
    transition: background-color var(--md-motion-standard);
  }

  .msg-row:hover {
    background: color-mix(in srgb, var(--md-on-surface) 4%, transparent);
  }

  .msg-row:last-child {
    border-bottom: none;
  }

  .time {
    color: var(--md-on-surface-variant);
    white-space: nowrap;
  }

  .channel {
    color: var(--md-primary);
    font-weight: 600;
    white-space: nowrap;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    padding: 0.125rem 0.5rem;
    border-radius: var(--md-shape-sm);
  }

  .payload {
    color: var(--md-on-surface);
    word-break: break-all;
    flex: 1;
  }
</style>
