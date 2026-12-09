<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toasts } from "$lib/stores/toasts";

  let { connectionId, onSave, onCancel }: { connectionId: string, onSave: (key: string) => void, onCancel: () => void } = $props();

  let keyName = $state("");
  let keyType = $state("string");

  // Type-specific values
  let stringValue = $state("");
  
  let hashField = $state("");
  let hashValue = $state("");
  
  let listValue = $state("");
  
  let setMember = $state("");
  
  let zsetScore = $state(0);
  let zsetMember = $state("");

  let saving = $state(false);

  const TYPES = [
    { id: "string", label: "String" },
    { id: "hash", label: "Hash" },
    { id: "list", label: "List" },
    { id: "set", label: "Set" },
    { id: "zset", label: "Sorted Set" },
  ];

  let stringFormat = $state("text");
  let stringError = $state("");

  function applyStringFormat(fmt: string) {
    stringError = "";
    try {
      if (fmt === "json-pretty") {
        stringValue = JSON.stringify(JSON.parse(stringValue), null, 2);
      } else if (fmt === "json-minify") {
        stringValue = JSON.stringify(JSON.parse(stringValue));
      }
    } catch (e) {
      stringError = "Format error: " + (e instanceof Error ? e.message : String(e));
    }
  }

  let prevStringFormat = "text";
  $effect(() => {
    if (stringFormat !== prevStringFormat) {
      applyStringFormat(stringFormat);
      prevStringFormat = stringFormat;
    }
  });

  async function handleSave() {
    if (!keyName.trim()) {
      toasts.add("Key name is required", "error");
      return;
    }

    saving = true;
    try {
      if (keyType === "string") {
        if (stringFormat.startsWith("json")) {
          try {
            JSON.parse(stringValue);
          } catch (err) {
            throw new Error("Invalid JSON: " + (err instanceof Error ? err.message : String(err)));
          }
        }
        await invoke("set_string_value", {
          connectionId,
          key: keyName.trim(),
          value: stringValue,
        });
      } else if (keyType === "hash") {
        if (!hashField.trim()) throw new Error("Hash field is required");
        await invoke("set_hash_field", {
          connectionId,
          key: keyName.trim(),
          field: hashField.trim(),
          value: hashValue,
        });
      } else if (keyType === "list") {
        if (!listValue.trim()) throw new Error("List value is required");
        await invoke("list_push", {
          connectionId,
          key: keyName.trim(),
          value: listValue,
          side: "right",
        });
      } else if (keyType === "set") {
        if (!setMember.trim()) throw new Error("Set member is required");
        await invoke("add_set_member", {
          connectionId,
          key: keyName.trim(),
          member: setMember,
        });
      } else if (keyType === "zset") {
        if (!zsetMember.trim()) throw new Error("ZSet member is required");
        await invoke("add_sorted_set", {
          connectionId,
          key: keyName.trim(),
          score: Number(zsetScore),
          member: zsetMember,
        });
      }

      onSave(keyName.trim());
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      saving = false;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (saving) return;
    if (e.key === "Escape") {
      onCancel();
      return;
    }
    // A focused button already runs its own action on Enter, and a select
    // uses Enter to pick an option, so neither may also create the key.
    const target = e.target;
    if (target instanceof HTMLButtonElement || target instanceof HTMLSelectElement) return;
    if (e.key === "Enter" && !e.shiftKey && !(target instanceof HTMLTextAreaElement)) {
      e.preventDefault();
      handleSave();
    }
  }

  onMount(() => {
    document.addEventListener("keydown", handleKeydown);
    return () => document.removeEventListener("keydown", handleKeydown);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onCancel()}>
  <div class="modal">
    <div class="modal-header">
      <div>
        <h3 class="modal-title">New Redis Key</h3>
        <p class="modal-sub">Pick a type, name the key, then set its first value.</p>
      </div>
      <button class="close-btn" aria-label="Close" onclick={onCancel}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg></button>
    </div>

    <div class="modal-body">
      <div class="form-group">
        <label for="add-key-type">Type</label>
        <div class="type-tabs" role="radiogroup" aria-label="Key type">
          {#each TYPES as type (type.id)}
            <button
              class="type-tab"
              role="radio"
              aria-checked={keyType === type.id}
              onclick={() => (keyType = type.id)}
            >{type.label}</button>
          {/each}
        </div>
      </div>

      <div class="form-group">
        <label for="add-key-name">Key Name</label>
        <input id="add-key-name" type="text" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={keyName} placeholder="e.g. user:1001" />
      </div>


      {#if keyType === "string"}
        <div class="form-group">
          <div class="field-head">
            <label for="add-string-value">Value</label>
            <select id="add-string-format" class="input format-select" bind:value={stringFormat}>
              <option value="text">Plain Text</option>
              <option value="json-pretty">JSON Pretty</option>
              <option value="json-minify">JSON Minify</option>
            </select>
          </div>
          {#if stringError}
            <div class="field-error">{stringError}</div>
          {/if}
          <textarea id="add-string-value" class="input textarea" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={stringValue} placeholder="String value..." rows="7"></textarea>
        </div>
      {:else if keyType === "hash"}
        <div class="form-group">
          <label for="add-hash-field">Field Name</label>
          <input id="add-hash-field" type="text" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={hashField} placeholder="e.g. name" />
        </div>
        <div class="form-group">
          <label for="add-hash-value">Value</label>
          <textarea id="add-hash-value" class="input textarea" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={hashValue} placeholder="Field value..." rows="3"></textarea>
        </div>
      {:else if keyType === "list"}
        <div class="form-group">
          <label for="add-list-value">Initial Value</label>
          <input id="add-list-value" type="text" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={listValue} placeholder="Item value" />
        </div>
      {:else if keyType === "set"}
        <div class="form-group">
          <label for="add-set-member">Initial Member</label>
          <input id="add-set-member" type="text" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={setMember} placeholder="Member value" />
        </div>
      {:else if keyType === "zset"}
        <div class="form-group">
          <label for="add-zset-score">Score</label>
          <input id="add-zset-score" type="number" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={zsetScore} placeholder="0" />
        </div>
        <div class="form-group">
          <label for="add-zset-member">Member</label>
          <input id="add-zset-member" type="text" class="input" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" bind:value={zsetMember} placeholder="Member value" />
        </div>
      {/if}
    </div>

    <div class="modal-footer">
      <span class="footer-hint">Press <kbd>Enter</kbd> to create</span>
      <div class="footer-actions">
        <button class="btn" onclick={onCancel} disabled={saving}>Cancel</button>
        <button class="btn btn-primary" onclick={handleSave} disabled={saving}>
          {saving ? "Creating..." : "Create Key"}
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
    width: 30rem;
    max-width: 90vw;
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    box-shadow: var(--md-elev-3);
    animation: md-dialog-in var(--md-motion-emphasized);
  }

  .modal-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    padding: 1.5rem 1.5rem 1rem;
  }

  .modal-title {
    font-size: var(--md-type-title-lg);
    font-weight: 500;
    color: var(--md-on-surface);
    margin: 0;
  }

  .modal-sub {
    margin: 0.25rem 0 0;
    font-size: var(--md-type-body-sm);
    color: var(--md-on-surface-variant);
  }

  .close-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    flex-shrink: 0;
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

  .close-btn:focus-visible {
    outline: 2px solid var(--md-primary);
    outline-offset: 2px;
  }

  .modal-body {
    padding: 0 1.5rem 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1.125rem;
    overflow-y: auto;
  }

  .form-group {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .form-group label {
    font-size: var(--md-type-label-md);
    font-weight: 500;
    color: var(--md-on-surface-variant);
  }

  .type-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.375rem;
  }

  .type-tab {
    padding: 0.4rem 0.75rem;
    border-radius: var(--md-shape-sm);
    border: 1px solid var(--md-outline);
    background: transparent;
    color: var(--md-on-surface-variant);
    font: inherit;
    font-size: var(--md-type-label-lg);
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color var(--md-motion-standard),
      border-color var(--md-motion-standard),
      color var(--md-motion-standard);
  }

  .type-tab:hover {
    background: color-mix(in srgb, var(--md-primary) 8%, transparent);
    color: var(--md-on-surface);
  }

  .type-tab[aria-checked="true"] {
    background: var(--md-primary-container);
    border-color: transparent;
    color: var(--md-on-primary-container);
  }

  .type-tab:focus-visible {
    outline: 2px solid var(--md-primary);
    outline-offset: 2px;
  }

  .field-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }

  .format-select {
    width: auto;
    padding: 0.3rem 2rem 0.3rem 0.55rem;
    font-size: var(--md-type-label-md);
    background-position: right 0.5rem center;
  }

  .field-error {
    color: var(--md-error);
    font-size: var(--md-type-body-sm);
  }

  .textarea {
    resize: vertical;
    font-family: var(--font-mono);
    line-height: 1.5;
  }

  .modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 1rem 1.5rem 1.25rem;
    border-top: 1px solid var(--md-outline-variant);
  }

  .footer-hint {
    font-size: var(--md-type-label-md);
    color: var(--md-on-surface-variant);
  }

  .footer-hint kbd {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    padding: 0.1rem 0.3rem;
    border-radius: var(--md-shape-xs);
    border: 1px solid var(--md-outline);
    background: var(--md-surface-container-lowest);
  }

  .footer-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
