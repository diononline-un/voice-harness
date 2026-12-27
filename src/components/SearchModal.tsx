import React, { useEffect, useRef, useState } from "react";
import { formatDurationMs, type VhIpcClient } from "../lib/ipc";
import type { SearchEntityKind, SearchHit } from "../types";
import { IconClose } from "./Icons";

export interface SearchModalProps {
  isOpen: boolean;
  workspaceId: string;
  workspaceName: string;
  client: VhIpcClient;
  onClose: () => void;
  onSelectHit: (hit: SearchHit) => void;
}

function entityBadgeLabel(kind: SearchEntityKind): string {
  switch (kind) {
    case "capture":
      return "Note";
    case "tag":
      return "#Tag";
    case "speaker":
      return "Speaker";
    case "block":
      return "Transcript";
    case "editor_note":
      return "Note";
    case "polish_output":
      return "Summary";
  }
}

export function SearchModal({
  isOpen,
  workspaceId,
  workspaceName,
  client,
  onClose,
  onSelectHit,
}: SearchModalProps): React.ReactElement | null {
  const [query, setQuery] = useState<string>("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [activeIndex, setActiveIndex] = useState<number>(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    setQuery("");
    setHits([]);
    setActiveIndex(0);
    const id = window.setTimeout(() => {
      inputRef.current?.focus();
    }, 0);
    return () => window.clearTimeout(id);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen || !workspaceId) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setHits([]);
      setActiveIndex(0);
      return;
    }
    let cancelled = false;
    client.searchWorkspace(workspaceId, trimmed, 24).then((results) => {
      if (cancelled) return;
      setHits(results);
      setActiveIndex(0);
    });
    return () => {
      cancelled = true;
    };
  }, [isOpen, workspaceId, query, client]);

  if (!isOpen) return null;

  function handleKeyDown(e: React.KeyboardEvent): void {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key === "ArrowDown" && hits.length > 0) {
      e.preventDefault();
      setActiveIndex((prev) => (prev + 1) % hits.length);
      return;
    }
    if (e.key === "ArrowUp" && hits.length > 0) {
      e.preventDefault();
      setActiveIndex((prev) => (prev - 1 + hits.length) % hits.length);
      return;
    }
    if (e.key === "Enter" && hits[activeIndex]) {
      e.preventDefault();
      onSelectHit(hits[activeIndex]);
    }
  }

  return (
    <div
      className="vh-modal-backdrop"
      onClick={onClose}
      onKeyDown={handleKeyDown}
    >
      <div
        className="vh-modal-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Search Workspace"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="vh-settings-header">
          <div className="vh-inline-actions">
            <h2 className="vh-modal-title">Search</h2>
            <span className="vh-meta-pill">{workspaceName}</span>
          </div>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close search"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </div>

        <div className="vh-field-stack">
          <label className="sr-only" htmlFor="vh-fts-modal-input">
            Search across Workspace
          </label>
          <input
            ref={inputRef}
            id="vh-fts-modal-input"
            className="vh-pill-input vh-search-modal-input"
            type="search"
            aria-label="Search across Workspace"
            placeholder="Search notes, #tags, speakers, transcripts, summaries…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>

        {query.trim().length === 0 ? (
          <p className="vh-muted-copy">
            Search titles, #tags, speakers, transcripts, and summaries.
          </p>
        ) : hits.length === 0 ? (
          <p className="vh-muted-copy">No results in {workspaceName}.</p>
        ) : (
          <ul className="quiet-list vh-modal-results" aria-label="Search results">
            {hits.map((hit, idx) => {
              const badge = entityBadgeLabel(hit.entityKind);
              const ts = formatDurationMs(hit.jumpMs);
              return (
                <li key={`${hit.entityKind}-${hit.entityId}-${idx}`}>
                  <button
                    type="button"
                    className="search-hit-btn"
                    aria-current={idx === activeIndex ? "true" : "false"}
                    onClick={() => onSelectHit(hit)}
                  >
                    <div className="quiet-header-row">
                      <div className="field-inline">
                        <span className="kind-badge">{badge}</span>
                        <span className="search-hit-title">
                          {hit.captureTitle}
                        </span>
                      </div>
                      <span className="mono field-label">{ts}</span>
                    </div>
                    <span className="search-hit-snippet">{hit.snippet}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
