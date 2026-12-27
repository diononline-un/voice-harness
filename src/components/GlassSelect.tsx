import React, { useEffect, useRef, useState } from "react";
import { IconChevronDown } from "./Icons";

export interface GlassSelectOption<T extends string = string> {
  value: T;
  label: string;
  hint?: string;
}

export interface GlassSelectProps<T extends string = string> {
  value: T;
  options: ReadonlyArray<GlassSelectOption<T>>;
  onChange: (value: T) => void;
  ariaLabel: string;
  placeholder?: string;
  className?: string;
  align?: "left" | "right";
}

export function GlassSelect<T extends string = string>({
  value,
  options,
  onChange,
  ariaLabel,
  placeholder = "Select…",
  className = "",
  align = "left",
}: GlassSelectProps<T>): React.ReactElement {
  const [open, setOpen] = useState(false);
  const [openUp, setOpenUp] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  const current = options.find((o) => o.value === value);

  const handleToggle = () => {
    setOpen((prev) => {
      const next = !prev;
      if (next && wrapRef.current) {
        const rect = wrapRef.current.getBoundingClientRect();
        const scrollParent = wrapRef.current.closest(
          ".vh-settings-body, .vh-focus-canvas, .vh-split-note-pane"
        );
        const containerBottom = scrollParent
          ? Math.min(window.innerHeight, scrollParent.getBoundingClientRect().bottom)
          : window.innerHeight;
        const spaceBelow = containerBottom - rect.bottom;
        const spaceAbove = rect.top;
        setOpenUp(spaceBelow < 252 && spaceAbove > spaceBelow);
      }
      return next;
    });
  };

  return (
    <div ref={wrapRef} className={`vh-glass-select ${className}`}>
      <button
        type="button"
        className={`vh-glass-select-trigger vh-magnetic ${open ? "is-open" : ""}`}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={handleToggle}
      >
        <span className="vh-glass-select-value">
          {current?.label ?? placeholder}
        </span>
        <IconChevronDown size={14} />
      </button>

      {open && (
        <div
          className={`vh-glass-select-menu ${align === "right" ? "is-right" : ""} ${
            openUp ? "is-up" : ""
          }`}
          role="listbox"
          aria-label={ariaLabel}
        >
          {options.map((opt) => {
            const active = opt.value === value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={active}
                className={`vh-glass-select-option ${active ? "is-selected" : ""}`}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
              >
                <span>{opt.label}</span>
                {opt.hint && <span className="vh-glass-select-hint">{opt.hint}</span>}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
