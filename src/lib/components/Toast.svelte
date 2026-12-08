<script lang="ts">
  import type { Toast } from "$lib/stores/toasts";
  import { toasts } from "$lib/stores/toasts";

  let { toast }: { toast: Toast } = $props();
</script>

<div class="toast toast--{toast.type}" role="alert">
  <span class="toast-icon" aria-hidden="true">
    {#if toast.type === "success"}
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 11.08V12a10 10 0 1 1-5.93-9.14"></path><polyline points="22 4 12 14.01 9 11.01"></polyline></svg>
    {:else if toast.type === "error"}
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><line x1="15" y1="9" x2="9" y2="15"></line><line x1="9" y1="9" x2="15" y2="15"></line></svg>
    {:else}
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>
    {/if}
  </span>
  <span class="toast-message">{toast.message}</span>
  <button class="toast-close" onclick={() => toasts.remove(toast.id)} aria-label="Dismiss">
    &times;
  </button>
</div>

<style>
  .toast {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    background: var(--md-inverse-surface);
    color: var(--md-inverse-on-surface);
    border-radius: var(--md-shape-sm);
    box-shadow: var(--md-elev-3);
    min-width: 280px;
    max-width: 420px;
    font-size: var(--md-type-body-md);
    animation: slide-in var(--md-motion-emphasized);
  }

  .toast-icon {
    display: inline-flex;
    flex-shrink: 0;
  }

  .toast--success .toast-icon {
    color: var(--md-success);
  }

  .toast--error .toast-icon {
    color: var(--md-error);
  }

  .toast--warning .toast-icon {
    color: var(--md-warning);
  }

  .toast-message {
    flex: 1;
    word-break: break-word;
  }

  .toast-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    flex-shrink: 0;
    background: none;
    border: none;
    color: inherit;
    opacity: 0.7;
    cursor: pointer;
    font-size: 1.125rem;
    line-height: 1;
    padding: 0;
    border-radius: var(--md-shape-full);
  }

  .toast-close:hover {
    opacity: 1;
    background: color-mix(in srgb, var(--md-inverse-on-surface) 12%, transparent);
  }

  @keyframes slide-in {
    from {
      transform: translateX(16px);
      opacity: 0;
    }
    to {
      transform: translateX(0);
      opacity: 1;
    }
  }
</style>
