<script lang="ts">
  import { onMount } from "svelte";

  let {
    title,
    initialKeyName,
    initialValue,
    onSave,
    onCancel,
  }: {
    title: string;
    initialKeyName?: string;
    initialValue: string;
    onSave: (value: string, newKeyName?: string) => Promise<void>;
    onCancel: () => void;
  } = $props();

  let value = $state("");
  let keyName = $state("");
  let saving = $state(false);
  let error = $state("");
  let format = $state("text");

  onMount(() => {
    value = initialValue;
    keyName = initialKeyName || "";
    if (value.trim() && (value.trim().startsWith("{") || value.trim().startsWith("["))) {
      try {
        JSON.parse(value);
        format = "json-pretty";
      } catch (e) {
        format = "text";
      }
    }
    prevFormat = format;
    document.addEventListener("keydown", handleKeydown);
    return () => document.removeEventListener("keydown", handleKeydown);
  });

  function applyFormat(fmt: string) {
    error = "";
    try {
      if (fmt === "json-pretty") {
        value = JSON.stringify(JSON.parse(value), null, 2);
      } else if (fmt === "json-minify") {
        value = JSON.stringify(JSON.parse(value));
      } else if (fmt === "to-hex") {
        value = Array.from(new TextEncoder().encode(value))
          .map(b => b.toString(16).padStart(2, '0'))
          .join('');
      } else if (fmt === "from-hex") {
        const hex = value.replace(/\s/g, '');
        if (hex.length % 2 !== 0 || !/^[0-9A-Fa-f]*$/.test(hex)) {
          throw new Error("Invalid hex string");
        }
        const bytes = new Uint8Array(hex.match(/.{1,2}/g)?.map(byte => parseInt(byte, 16)) || []);
        value = new TextDecoder().decode(bytes);
      }
    } catch (e) {
      error = "Format error: " + (e instanceof Error ? e.message : String(e));
    }
  }

  let prevFormat = "text";
  $effect(() => {
    if (format !== prevFormat) {
      applyFormat(format);
      prevFormat = format;
    }
  });

  async function handleSave() {
    saving = true;
    error = "";
    try {
      if (format.startsWith("json")) {
        try {
          JSON.parse(value);
        } catch (err) {
          throw new Error("Invalid JSON: " + (err instanceof Error ? err.message : String(err)));
        }
      }

      if (initialKeyName !== undefined) {
        if (!keyName.trim()) throw new Error("Key/field name cannot be empty");
        await onSave(value, keyName.trim());
      } else {
        await onSave(value);
      }
    } catch (e) {
      error = String(e);
      saving = false; // only reset if error. on success, modal closes.
    }
  }

  function onBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget && !saving) onCancel();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !saving) {
      onCancel();
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      handleSave();
    }
  }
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
      {#if initialKeyName !== undefined}
        <div class="form-group" style="margin-bottom:1rem;">
          <label for="key-name-input" style="display:block; font-size:0.75rem; font-weight:600; color:var(--color-muted); margin-bottom:0.25rem;">Key / Field Name</label>
          <input id="key-name-input" type="text" class="key-input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={keyName} disabled={saving} />
        </div>
      {/if}
      <div class="toolbar">
        <label for="format-select-input" style="font-size:0.75rem; font-weight:600; color:var(--color-muted);">Value</label>
        <select id="format-select-input" class="format-select" bind:value={format}>
          <option value="text">Plain Text</option>
          <option value="json-pretty">JSON Pretty</option>
          <option value="json-minify">JSON Minify</option>
          <option value="to-hex">Text &rarr; Hex</option>
          <option value="from-hex">Hex &rarr; Text</option>
        </select>
      </div>
      <textarea
        class="edit-area"
        bind:value
        disabled={saving}
        placeholder="Enter value..."
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
      ></textarea>
    </div>

    <div class="footer">
      <span class="hint">Press Cmd+Enter or Ctrl+Enter to save</span>
      <div class="actions">
        <button class="btn" onclick={onCancel} disabled={saving}>Cancel</button>
        <button class="btn btn-primary" onclick={handleSave} disabled={saving}>
          {saving ? "Saving..." : "Save Changes"}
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
    width: 600px;
    max-width: 90vw;
    height: 70vh;
    max-height: 800px;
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
    font-size: var(--md-type-title-lg);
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
    padding: 0.75rem 1rem;
    font-size: var(--md-type-body-sm);
    margin: 0 1.5rem 0.75rem;
    border-radius: var(--md-shape-sm);
  }

  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1.5rem;
    background: var(--md-surface-container);
    border-bottom: 1px solid var(--md-outline-variant);
  }

  .key-input {
    width: 100%;
    font-family: inherit;
    font-size: var(--md-type-body-md);
  }

  .body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
    padding: 1rem 1.5rem;
  }

  .edit-area {
    flex: 1;
    width: 100%;
    font-family: var(--font-mono);
    font-size: var(--md-type-body-sm);
    padding: 1rem;
    resize: none;
    line-height: 1.6;
    background: var(--md-surface-container-highest);
    border-radius: var(--md-shape-md);
  }

  .footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    flex-wrap: wrap;
    padding: 0.75rem 1.5rem 1.25rem;
  }

  .hint {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
  }

  .actions {
    display: flex;
    gap: 0.5rem;
    margin-left: auto;
  }
</style>
