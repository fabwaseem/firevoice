import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Overlay } from "./Overlay";
import "./overlay.css";
import { useSettings, type Theme } from "@/stores/settings";

// the pill wears the app's theme (light, dark, or the system's), and follows a change made while it is up: the
// settings live in this web view's storage, shared with the main window, which writes them
function wear(theme: Theme) {
  const dark = theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  document.querySelector('meta[name="color-scheme"]')?.setAttribute("content", dark ? "dark" : "light");
}
wear(useSettings.getState().theme);
useSettings.subscribe((s) => wear(s.theme));
window.addEventListener("storage", (e) => {
  if (e.key === "firevoice.settings") void useSettings.persist.rehydrate();
});
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => wear(useSettings.getState().theme));

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Overlay />
  </StrictMode>,
);
