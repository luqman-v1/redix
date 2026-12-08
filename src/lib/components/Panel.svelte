<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    initialSize = 200,
    minSize = 100,
    maxSize = 500,
    direction = "horizontal",
    children,
  }: {
    initialSize?: number;
    minSize?: number;
    maxSize?: number;
    direction?: "horizontal" | "vertical";
    children: Snippet;
  } = $props();

  // svelte-ignore state_referenced_locally
  let size = $state(initialSize);
  let dragging = $state(false);
  let startPos = $state(0);
  let startSize = $state(0);
  let panelEl: HTMLElement | null = $state(null);

  function onPointerDown(e: PointerEvent) {
    dragging = true;
    startPos = direction === "horizontal" ? e.clientX : e.clientY;
    startSize = size;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const delta =
      direction === "horizontal" ? e.clientX - startPos : e.clientY - startPos;
    size = Math.max(minSize, Math.min(maxSize, startSize + delta));
  }

  function onPointerUp() {
    dragging = false;
  }

  function onKeydown(e: KeyboardEvent) {
    const step = 10;
    if (direction === "horizontal") {
      if (e.key === "ArrowLeft") size = Math.max(minSize, size - step);
      if (e.key === "ArrowRight") size = Math.min(maxSize, size + step);
    } else {
      if (e.key === "ArrowUp") size = Math.max(minSize, size - step);
      if (e.key === "ArrowDown") size = Math.min(maxSize, size + step);
    }
  }
</script>

<div
  bind:this={panelEl}
  style:display="flex"
  style:flex-direction={direction === "horizontal" ? "row" : "column"}
  style:overflow="hidden"
>
  <div
    style:width={direction === "horizontal" ? `${size}px` : "100%"}
    style:height={direction === "vertical" ? `${size}px` : "100%"}
    style:flex-shrink="0"
    style:overflow="auto"
    style:background-color="var(--md-surface-container-low)"
    style:color="var(--md-on-surface)"
  >
    {@render children()}
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="resize-handle"
    class:horizontal={direction === "horizontal"}
    class:vertical={direction === "vertical"}
    class:dragging
    style:flex-shrink="0"
    style:width={direction === "horizontal" ? "10px" : "100%"}
    style:height={direction === "vertical" ? "10px" : "100%"}
    style:cursor={direction === "horizontal" ? "col-resize" : "row-resize"}
    style:user-select={dragging ? "none" : "auto"}
    role="separator"
    tabindex="0"
    aria-orientation={direction === "horizontal" ? "vertical" : "horizontal"}
    aria-label={direction === "horizontal" ? "Resize sidebar" : "Resize bottom panel"}
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    onkeydown={onKeydown}
  ></div>
</div>

<style>
  .resize-handle {
    position: relative;
    background: transparent;
  }

  .resize-handle::before {
    content: "";
    position: absolute;
    inset: 0;
    margin: auto;
    background: var(--md-outline-variant);
    border-radius: var(--md-shape-full);
    transition: background-color var(--md-motion-standard), width var(--md-motion-standard), height var(--md-motion-standard);
  }

  .resize-handle.horizontal::before {
    width: 2px;
    height: 100%;
  }

  .resize-handle.vertical::before {
    width: 100%;
    height: 2px;
  }

  .resize-handle:hover::before,
  .resize-handle:focus-visible::before,
  .resize-handle.dragging::before {
    background: var(--md-primary);
  }

  .resize-handle.horizontal:hover::before,
  .resize-handle.horizontal.dragging::before {
    width: 4px;
  }

  .resize-handle.vertical:hover::before,
  .resize-handle.vertical.dragging::before {
    height: 4px;
  }
</style>
