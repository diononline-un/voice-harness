import React from "react";
import type { CaptureSortField, CaptureSortRule, SortDirection } from "../types";
import { GlassSelect } from "./GlassSelect";
import { Icon } from "./Icons";

export const SORT_FIELD_OPTIONS: ReadonlyArray<{
  value: CaptureSortField;
  label: string;
  defaultDirection: SortDirection;
}> = [
  { value: "recordedAt", label: "Recorded Date", defaultDirection: "desc" },
  { value: "title", label: "Title", defaultDirection: "asc" },
  { value: "durationMs", label: "Duration", defaultDirection: "desc" },
  { value: "area", label: "Area", defaultDirection: "asc" },
  { value: "captureKind", label: "Capture Kind", defaultDirection: "asc" },
  { value: "pinned", label: "Pinned", defaultDirection: "desc" },
];

export interface SortPopoverProps {
  sortRules: CaptureSortRule[];
  onChangeSortRules: (rules: CaptureSortRule[]) => void;
  viewMode: "grouped" | "sorted";
  onChangeViewMode: (mode: "grouped" | "sorted") => void;
  onClose?: () => void;
}

export function SortPopover({
  sortRules,
  onChangeSortRules,
  viewMode,
  onChangeViewMode,
  onClose,
}: SortPopoverProps): React.ReactElement {
  function handleFieldChange(index: number, field: CaptureSortField): void {
    const next = sortRules.map((rule, idx) =>
      idx === index ? { ...rule, field } : rule
    );
    onChangeSortRules(next);
  }

  function handleToggleDirection(index: number): void {
    const next = sortRules.map((rule, idx) =>
      idx === index
        ? {
            ...rule,
            direction: (rule.direction === "asc" ? "desc" : "asc") as SortDirection,
          }
        : rule
    );
    onChangeSortRules(next);
  }

  function handleRemoveRule(index: number): void {
    onChangeSortRules(sortRules.filter((_, idx) => idx !== index));
  }

  function handleAddRule(): void {
    const used = new Set(sortRules.map((r) => r.field));
    const nextOpt =
      SORT_FIELD_OPTIONS.find((opt) => !used.has(opt.value)) ??
      SORT_FIELD_OPTIONS[0];
    onChangeSortRules([
      ...sortRules,
      { field: nextOpt.value, direction: nextOpt.defaultDirection },
    ]);
  }

  function handleReset(): void {
    onChangeSortRules([]);
    onChangeViewMode("grouped");
  }

  return (
    <section className="vh-glass-popover" aria-label="Sort captures">
      <div className="vh-popover-head">
        <div className="vh-seg-group" role="group" aria-label="Archive view mode">
          <button
            type="button"
            className={`vh-seg-pill ${viewMode === "grouped" ? "is-active" : ""}`}
            aria-pressed={viewMode === "grouped"}
            onClick={() => onChangeViewMode("grouped")}
          >
            Folders
          </button>
          <button
            type="button"
            className={`vh-seg-pill ${viewMode === "sorted" ? "is-active" : ""}`}
            aria-pressed={viewMode === "sorted"}
            onClick={() => onChangeViewMode("sorted")}
          >
            Flat list
          </button>
        </div>

        <div className="vh-inline-actions">
          <button type="button" className="vh-ghost-pill" onClick={handleReset}>
            Reset
          </button>
          {onClose && (
            <button
              type="button"
              className="vh-icon-pill vh-icon-pill-sm"
              aria-label="Close sort"
              onClick={onClose}
            >
              <Icon name="x" />
            </button>
          )}
        </div>
      </div>

      {sortRules.length === 0 ? (
        <p className="vh-muted-copy">Default: Recorded Date · Newest first</p>
      ) : (
        <div className="vh-sort-rule-list" role="list" aria-label="Sort rules">
          {sortRules.map((rule, idx) => (
            <div
              key={`${rule.field}-${idx}`}
              className="vh-sort-rule-row"
              role="listitem"
            >
              <GlassSelect
                value={rule.field}
                options={SORT_FIELD_OPTIONS}
                ariaLabel={`Sort field ${idx + 1}`}
                onChange={(val) => handleFieldChange(idx, val)}
              />
              <button
                type="button"
                className="vh-pill-btn mono"
                aria-label={`Sort direction ${idx + 1}: ${
                  rule.direction === "asc" ? "Asc" : "Desc"
                }`}
                onClick={() => handleToggleDirection(idx)}
              >
                {rule.direction === "asc" ? "Asc" : "Desc"}
              </button>
              <button
                type="button"
                className="vh-icon-pill vh-icon-pill-sm"
                aria-label={`Remove sort rule ${idx + 1}`}
                onClick={() => handleRemoveRule(idx)}
              >
                <Icon name="x" />
              </button>
            </div>
          ))}
        </div>
      )}

      <div>
        <button type="button" className="vh-ghost-pill" onClick={handleAddRule}>
          + Add sort rule
        </button>
      </div>
    </section>
  );
}
