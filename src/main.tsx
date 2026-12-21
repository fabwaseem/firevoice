import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { ContextMenu } from "./components/shell/ContextMenu";
import { applyTheme, useSettings } from "./stores/settings";
import "./styles/globals.css";
import { isMac } from "./lib/platform";

// the system, for the few styles that differ (macOS: room for its own window buttons)
document.documentElement.dataset.os = isMac ? "mac" : "other";

applyTheme(useSettings.getState().theme);

/** The look is built on CSS that WebKit has had since Safari 16.4 (cascade layers, color-mix, @property). The Mac and
 * Linux apps draw with the system's WebKit, so on a Mac whose Safari was never updated the page would come out
 * unstyled and half unusable: say what to do instead, in plain HTML that needs none of it. */
function modernEnough(): boolean {
  try {
    return CSS.supports("color", "color-mix(in oklab, red, blue)") && CSS.supports("selector(:has(a))");
  } catch {
    return false;
  }
}

const root = document.getElementById("root")!;
if (modernEnough()) {
  createRoot(root).render(
    <StrictMode>
      <App />
      <ContextMenu />
    </StrictMode>,
  );
} else {
  root.innerHTML = `<div style="font:15px/1.5 -apple-system,system-ui,sans-serif;max-width:440px;margin:18vh auto;padding:0 24px;color:#222">
    <h1 style="font-size:22px;margin:0 0 8px">FireVoice needs a newer system</h1>
    <p style="margin:0 0 8px">This computer's web engine is too old to draw FireVoice. On a Mac, update Safari or macOS in
    System Settings, Software Update (Safari 16.4 or later; macOS 11 Big Sur can install it). On Linux, update the
    WebKitGTK package.</p>
    <p style="margin:0;color:#666">Nothing was changed on your computer. Open FireVoice again after the update.</p>
  </div>`;
}
