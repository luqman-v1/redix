<script lang="ts">
  import { onMount } from "svelte";

  let {
    title,
    initialValue = "",
    placeholder = "",
    saveText = "Save",
    savingText = "Saving...",
    onSave,
    onCancel,
  }: {
    title: string;
    initialValue?: string;
    placeholder?: string;
    saveText?: string;
    savingText?: string;
    onSave: (value: string) => Promise<void>;
    onCancel: () => void;
  } = $props();

  let value = $state("");
  onMount(() => {
    value = initialValue;
  });
  let saving = $state(false);
  let error = $state("");

  async function handleSave() {
    if (!value.trim()) return;
    saving = true;
    error = "";
    try {
      await onSave(value.trim());
    } catch (e) {
      error = String(e);
      saving = false;
    }
  }

  function onBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget && !saving) onCancel();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !saving) {
      onCancel();
    }
  }

  onMount(() => {
    document.addEventListener("keydown", handleKeydown);
    return () => document.removeEventListener("keydown", handleKeydown);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onBackdropClick}>
  <div class="modal">
    <div class="header">
      <h3 class="title">{title}</h3>
      <button class="close-btn" aria-label="Close" onclick={onCancel} disabled={saving}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg></button>
    </div>

    {#if error}
      <div class="error">{error}</div>
    {/if}

    <div class="body">
      <!-- svelte-ignore a11y_autofocus -->
      <input
        type="text"
        class="input-field"
        bind:value
        disabled={saving}
        {placeholder}
        onkeydown={(e) => e.key === "Enter" && handleSave()}
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        autofocus
      />
    </div>

    <div class="footer">
      <div class="actions">
        <button class="btn" onclick={onCancel} disabled={saving}>Cancel</button>
        <button class="btn btn-primary" onclick={handleSave} disabled={saving || !value.trim()}>
          {saving ? savingText : saveText}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 100;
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
    width: 420px;
    max-width: 90vw;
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
    padding: 1.25rem 1.5rem 0.5rem;
  }

  .title {
    margin: 0;
    font-size: var(--md-type-title-md);
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .close-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    background: none;
    border: none;
    color: var(--md-on-surface-variant);
    font-size: 1.125rem;
    cursor: pointer;
    line-height: 1;
    padding: 0;
    border-radius: var(--md-shape-full);
  }

  .close-btn:hover {
    color: var(--md-on-surface);
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .error {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    padding: 0.75rem 1.5rem;
    font-size: var(--md-type-body-sm);
    margin: 0 1.5rem;
    border-radius: var(--md-shape-sm);
  }

  .body {
    padding: 1rem 1.5rem 0.5rem;
  }

  .footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: 0.75rem 1.5rem 1.25rem;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
