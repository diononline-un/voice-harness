import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { CompanionWindowHost } from "./components/CompanionWindowHost";
import { ErrorBoundary } from "./components/ErrorBoundary";
import "./styles.css";

const viewParam = new URLSearchParams(window.location.search).get("view");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {viewParam === "companion-pill" || viewParam === "live-scratchpad" ? (
      <ErrorBoundary scope="companion">
        <CompanionWindowHost view={viewParam} />
      </ErrorBoundary>
    ) : (
      <ErrorBoundary scope="main">
        <App />
      </ErrorBoundary>
    )}
  </React.StrictMode>
);
