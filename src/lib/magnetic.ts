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
  let activeRect: DOMRect | null = null;
  let pendingX = 0;
  let pendingY = 0;
  let rafId = 0;

  const reset = (el: HTMLElement | null) => {
    if (!el) return;
    el.style.setProperty("--mag-x", "0px");
    el.style.setProperty("--mag-y", "0px");
  };

  const flush = () => {
    rafId = 0;
    if (!activeEl || !activeRect || activeRect.width <= 0 || activeRect.height <= 0) {
      return;
    }
    const relX = (pendingX - activeRect.left) / activeRect.width - 0.5;
    const relY = (pendingY - activeRect.top) / activeRect.height - 0.5;
    const dx = Math.max(-MAX_OFFSET_PX, Math.min(MAX_OFFSET_PX, relX * MAX_OFFSET_PX * 2));
    const dy = Math.max(-MAX_OFFSET_PX, Math.min(MAX_OFFSET_PX, relY * MAX_OFFSET_PX * 2));
    activeEl.style.setProperty("--mag-x", `${dx.toFixed(2)}px`);
    activeEl.style.setProperty("--mag-y", `${dy.toFixed(2)}px`);
  };

  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "mouse") return;
    const target = (e.target as HTMLElement | null)?.closest?.(
      ".vh-magnetic"
    ) as HTMLElement | null;

    if (target !== activeEl) {
      reset(activeEl);
      activeEl = target;
      activeRect =
        target && !target.hasAttribute("disabled")
          ? target.getBoundingClientRect()
          : null;
    }
    if (!activeEl || !activeRect) return;

    pendingX = e.clientX;
    pendingY = e.clientY;
    if (!rafId) {
      rafId = window.requestAnimationFrame(flush);
    }
  };

  const onLeave = () => {
    if (rafId) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
    reset(activeEl);
    activeEl = null;
    activeRect = null;
  };

  root.addEventListener("pointermove", onMove as EventListener, { passive: true });
  root.addEventListener("pointerleave", onLeave as EventListener, { passive: true });
  window.addEventListener("blur", onLeave);
  window.addEventListener("scroll", onLeave, { passive: true, capture: true });

  return () => {
    onLeave();
    root.removeEventListener("pointermove", onMove as EventListener);
    root.removeEventListener("pointerleave", onLeave as EventListener);
    window.removeEventListener("blur", onLeave);
    window.removeEventListener("scroll", onLeave, { capture: true });
  };
}
