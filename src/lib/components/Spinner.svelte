<script lang="ts">
  let { size = 16 }: { size?: number } = $props();
</script>

<svg class="md-spinner" width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
  <circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="2.5" opacity="0.25" />
  <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" />
</svg>

<style>
  .md-spinner {
    color: var(--md-primary);
    animation: md-spin 0.8s linear infinite;
    flex-shrink: 0;
  }

  @keyframes md-spin {
    to { transform: rotate(360deg); }
  }
</style>
