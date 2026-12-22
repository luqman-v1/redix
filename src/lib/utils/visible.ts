// One IntersectionObserver for every tree leaf; an observer per row would cost
// more than the rows themselves on a 10k-key tree.
const callbacks = new WeakMap<Element, () => void>();
let observer: IntersectionObserver | undefined;

function sharedObserver(): IntersectionObserver {
  observer ??= new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const callback = callbacks.get(entry.target);
      callbacks.delete(entry.target);
      observer?.unobserve(entry.target);
      callback?.();
    }
  });
  return observer;
}

/** Svelte action: runs `callback` once, the first time the element is on screen. */
export function onVisible(element: Element, callback: () => void) {
  callbacks.set(element, callback);
  sharedObserver().observe(element);
  return {
    destroy() {
      callbacks.delete(element);
      observer?.unobserve(element);
    },
  };
}
