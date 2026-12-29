import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { api } from "./api/client";
import "./fonts";
import "./styles.css";
import "./styles/progression.css";
import "./styles/goals.css";
import "./styles/campaigns.css";
import "./styles/designer.css";
import "./styles/runs.css";
import "./styles/binder.css";
import "./styles/packs.css";
import "./styles/motion.css";
import "./styles/matches.css";
import "./styles/rules.css";
import "./styles/studio.css";
import "./styles/looks.css";
import "./styles/living.css";
import "./styles/families.css";
import "./styles/ready.css";
import "./styles/live.css";
import "./styles/hub-colors.css";
import "./styles/hub.css";
import "./styles/hub-screens.css";
import "./styles/hub-styled.css";
import "./styles/hub-pages.css";
import "./styles/realms-table.css";
import "./styles/updates.css";

window.addEventListener("error", (e) => void api.logFrontendError(e.message, e.error?.stack).catch(() => {}));
window.addEventListener("unhandledrejection", (e) =>
  void api.logFrontendError(String(e.reason?.message ?? e.reason), e.reason?.stack).catch(() => {}),
);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
