import React from "react";
import {
  ACCENT_OPTIONS,
  THEME_OPTIONS,
  type AccentKey,
  type AppearanceState,
  type ThemeKey,
  type UpdateAppearanceInput,
} from "../types";

export interface AppearancePopoverProps {
  appearance: AppearanceState;
  onChange: (update: UpdateAppearanceInput) => void;
}

export function AppearancePopover({
  appearance,
  onChange,
}: AppearancePopoverProps): React.ReactElement {
  return (
    <section
      className="theme-popover"
      aria-label="Appearance and custom CSS"
    >
      <div className="theme-controls">
        <div className="field-inline">
          <label className="field-label" htmlFor="vh-theme-select">
            Theme
          </label>
          <select
            id="vh-theme-select"
            className="select-control"
            value={appearance.theme}
            onChange={(e) => onChange({ theme: e.target.value as ThemeKey })}
          >
            {THEME_OPTIONS.map((t) => (
              <option key={t.key} value={t.key}>
                {t.label}
              </option>
            ))}
          </select>
        </div>

        <div className="field-inline" role="group" aria-label="Signal accent">
          {ACCENT_OPTIONS.map((a) => (
            <button
              key={a.key}
              type="button"
              className="swatch-btn"
              aria-pressed={appearance.accent === a.key}
              aria-label={`Signal accent ${a.label}`}
              title={`Signal accent: ${a.label}`}
              onClick={() => onChange({ accent: a.key as AccentKey })}
            >
              <span className={`swatch-core swatch-${a.key}`} />
            </button>
          ))}
        </div>
      </div>

      <div className="field-inline">
        <label className="field-label" htmlFor="vh-tile-opacity">
          Tile opacity
        </label>
        <input
          id="vh-tile-opacity"
          className="range-slider"
          type="range"
          min="0.35"
          max="1"
          step="0.05"
          value={appearance.tileOpacity}
          onChange={(e) =>
            onChange({ tileOpacity: Number.parseFloat(e.target.value) })
          }
        />
        <span className="mono field-label">
          {Math.round(appearance.tileOpacity * 100)}%
        </span>
      </div>

      <div className="field-inline">
        <label className="field-label" htmlFor="vh-glass-blur">
          Glass blur
        </label>
        <input
          id="vh-glass-blur"
          className="range-slider"
          type="range"
          min="0"
          max="32"
          step="2"
          value={appearance.glassBlur}
          onChange={(e) =>
            onChange({ glassBlur: Number.parseInt(e.target.value, 10) })
          }
        />
        <span className="mono field-label">{appearance.glassBlur} px</span>
      </div>

      <div className="field-stack">
        <label className="field-label" htmlFor="vh-custom-css">
          Custom CSS ({appearance.themeCssPath})
        </label>
        <textarea
          id="vh-custom-css"
          className="css-editor-area"
          spellCheck={false}
          value={appearance.customCss}
          onChange={(e) => onChange({ customCss: e.target.value })}
        />
      </div>
    </section>
  );
}
