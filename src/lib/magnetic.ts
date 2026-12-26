/**
 * Lightweight delegated magnetic micro-interaction for `.vh-magnetic` controls.
 * Sets `--mag-x` / `--mag-y` CSS custom properties with zero React re-renders
 * and respects `prefers-reduced-motion: reduce`.
 */

const MAX_OFFSET_PX = 4.5;

export function attachMagneticHover(root: HTMLElement | Document = document): () => void {
  if (typeof window === "undefined") return () => {};
  const reduced =
    window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
  if (reduced) return () => {};

  let activeEl: HTMLElement | null = null;

  const reset = (el: HTMLElement | null) => {
    if (!el) return;
    el.style.setProperty("--mag-x", "0px");
    el.style.setProperty("--mag-y", "0px");
  };

  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "mouse") return;
    const target = (e.target as HTMLElement | null)?.closest?.(
      ".vh-magnetic"
    ) as HTMLElement | null;

    if (target !== activeEl) {
      reset(activeEl);
      activeEl = target;
    }
    if (!target || target.hasAttribute("disabled")) return;

    const rect = target.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const relX = (e.clientX - rect.left) / rect.width - 0.5;
    const relY = (e.clientY - rect.top) / rect.height - 0.5;
    const dx = Math.max(-MAX_OFFSET_PX, Math.min(MAX_OFFSET_PX, relX * MAX_OFFSET_PX * 2));
    const dy = Math.max(-MAX_OFFSET_PX, Math.min(MAX_OFFSET_PX, relY * MAX_OFFSET_PX * 2));

    target.style.setProperty("--mag-x", `${dx.toFixed(2)}px`);
    target.style.setProperty("--mag-y", `${dy.toFixed(2)}px`);
  };

  const onLeave = () => {
    reset(activeEl);
    activeEl = null;
  };

  root.addEventListener("pointermove", onMove as EventListener, { passive: true });
  root.addEventListener("pointerleave", onLeave as EventListener, { passive: true });
  window.addEventListener("blur", onLeave);

  return () => {
    reset(activeEl);
    root.removeEventListener("pointermove", onMove as EventListener);
    root.removeEventListener("pointerleave", onLeave as EventListener);
    window.removeEventListener("blur", onLeave);
  };
}
