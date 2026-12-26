import React from "react";
import type { CaptureSortField, CaptureSortRule, SortDirection } from "../types";
import { Icon } from "./Icons";

export const SORT_FIELD_OPTIONS: ReadonlyArray<{
  field: CaptureSortField;
  label: string;
  defaultDirection: SortDirection;
}> = [
  { field: "recordedAt", label: "Recorded Date", defaultDirection: "desc" },
  { field: "title", label: "Title", defaultDirection: "asc" },
  { field: "durationMs", label: "Duration", defaultDirection: "desc" },
  { field: "area", label: "Area", defaultDirection: "asc" },
  { field: "captureKind", label: "Capture Kind", defaultDirection: "asc" },
  { field: "pinned", label: "Pinned", defaultDirection: "desc" },
];

export const SORT_FIELD_LABELS: Record<CaptureSortField, string> = {
  recordedAt: "Recorded Date",
  title: "Title",
  durationMs: "Duration",
  area: "Area",
  captureKind: "Capture Kind",
  pinned: "Pinned",
};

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
            direction: (rule.direction === "asc"
              ? "desc"
              : "asc") as SortDirection,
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
    const candidate =
      SORT_FIELD_OPTIONS.find((opt) => !used.has(opt.field)) ??
      SORT_FIELD_OPTIONS[0];
    onChangeSortRules([
      ...sortRules,
      { field: candidate.field, direction: candidate.defaultDirection },
    ]);
  }

  function handleReset(): void {
    onChangeSortRules([]);
    onChangeViewMode("grouped");
  }

  return (
    <section className="sort-popover" aria-label="Sort captures">
      <div className="quiet-header-row">
        <div
          className="view-mode-toggle"
          role="group"
          aria-label="Archive view mode"
        >
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={viewMode === "grouped"}
            onClick={() => onChangeViewMode("grouped")}
          >
            Grouped
          </button>
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={viewMode === "sorted"}
            onClick={() => onChangeViewMode("sorted")}
          >
            Sorted list
          </button>
        </div>

        <div className="field-inline">
          <button type="button" className="quiet-tab" onClick={handleReset}>
            Reset
          </button>
          {onClose && (
            <button
              type="button"
              className="quiet-tab"
              aria-label="Close sort"
              onClick={onClose}
            >
              <Icon name="x" />
            </button>
          )}
        </div>
      </div>

      {sortRules.length === 0 ? (
        <p className="field-label">
          Default order: Recorded Date · Desc
        </p>
      ) : (
        <div className="sort-rule-list" role="list" aria-label="Sort rules">
          {sortRules.map((rule, idx) => (
            <div
              key={`${rule.field}-${idx}`}
              className="sort-rule-row"
              role="listitem"
            >
              <label className="sr-only" htmlFor={`vh-sort-field-${idx}`}>
                {`Sort field ${idx + 1}`}
              </label>
              <select
                id={`vh-sort-field-${idx}`}
                aria-label={`Sort field ${idx + 1}`}
                className="select-control"
                value={rule.field}
                onChange={(e) =>
                  handleFieldChange(idx, e.target.value as CaptureSortField)
                }
              >
                {SORT_FIELD_OPTIONS.map((opt) => (
                  <option key={opt.field} value={opt.field}>
                    {opt.label}
                  </option>
                ))}
              </select>

              <button
                type="button"
                className="btn mono"
                aria-label={`Sort direction ${idx + 1}: ${
                  rule.direction === "asc" ? "Asc" : "Desc"
                }`}
                onClick={() => handleToggleDirection(idx)}
              >
                {rule.direction === "asc" ? "Asc" : "Desc"}
              </button>

              <button
                type="button"
                className="icon-btn"
                aria-label={`Remove sort rule ${idx + 1}`}
                onClick={() => handleRemoveRule(idx)}
              >
                <Icon name="x" />
              </button>
            </div>
          ))}
        </div>
      )}

      <div className="quiet-header-row">
        <button type="button" className="quiet-tab" onClick={handleAddRule}>
          + Add sort
        </button>
      </div>
    </section>
  );
}
