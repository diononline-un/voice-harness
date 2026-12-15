import React, { useState } from "react";
import type {
  Area,
  AreaRetentionPolicy,
  RetentionSweepReport,
} from "../types";

export interface RetentionPopoverProps {
  policies: AreaRetentionPolicy[];
  onUpdatePolicy: (
    area: Area,
    retainDays: number | null,
    enabled: boolean
  ) => Promise<void>;
  onRunSweep: () => Promise<RetentionSweepReport>;
}

const RETENTION_DAY_CHOICES: ReadonlyArray<{ value: string; label: string }> = [
  { value: "30", label: "30 days" },
  { value: "60", label: "60 days" },
  { value: "90", label: "90 days" },
  { value: "180", label: "180 days" },
  { value: "365", label: "365 days" },
  { value: "forever", label: "Keep forever" },
];

export function RetentionPopover({
  policies,
  onUpdatePolicy,
  onRunSweep,
}: RetentionPopoverProps): React.ReactElement {
  const [sweepStatus, setSweepStatus] = useState<string | null>(null);

  async function handleSelectChange(area: Area, rawVal: string): Promise<void> {
    if (rawVal === "forever") {
      await onUpdatePolicy(area, null, true);
    } else {
      const days = Number.parseInt(rawVal, 10);
      if (!Number.isNaN(days) && days > 0) {
        await onUpdatePolicy(area, days, true);
      }
    }
  }

  async function handleRunSweep(): Promise<void> {
    const report = await onRunSweep();
    const count = report.cleanedCaptureIds.length;
    setSweepStatus(
      count === 1
        ? "Cleaned 1 expired managed file"
        : `Cleaned ${count} expired managed files`
    );
  }

  return (
    <section
      className="theme-popover"
      aria-label="Area Retention Policies"
    >
      <span className="field-label">Per-Area Retention Policies</span>

      {policies.map((pol) => {
        const selectValue =
          pol.retainDays === null ? "forever" : String(pol.retainDays);
        return (
          <div key={pol.area} className="quiet-header-row">
            <label
              className="field-label"
              htmlFor={`vh-retention-${pol.area.toLowerCase()}`}
            >
              {pol.area}
            </label>
            <select
              id={`vh-retention-${pol.area.toLowerCase()}`}
              aria-label={`${pol.area} retention`}
              className="select-control mono"
              value={selectValue}
              onChange={(e) =>
                void handleSelectChange(pol.area, e.target.value)
              }
            >
              {RETENTION_DAY_CHOICES.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>
        );
      })}

      <p className="field-label">
        Pinned Captures and Link in-place external files are immune to automatic
        cleanup
      </p>

      <div className="quiet-header-row">
        <button
          type="button"
          className="btn"
          onClick={() => void handleRunSweep()}
        >
          Run retention sweep
        </button>
        {sweepStatus && <span className="mono field-label">{sweepStatus}</span>}
      </div>
    </section>
  );
}
