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
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const current = options.find((o) => o.value === value);

  return (
    <div ref={wrapRef} className={`vh-glass-select ${className}`}>
      <button
        type="button"
        className={`vh-glass-select-trigger vh-magnetic ${open ? "is-open" : ""}`}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <span className="vh-glass-select-value">
          {current?.label ?? placeholder}
        </span>
        <IconChevronDown size={14} />
      </button>

      {open && (
        <div
          className={`vh-glass-select-menu ${align === "right" ? "is-right" : ""}`}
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
