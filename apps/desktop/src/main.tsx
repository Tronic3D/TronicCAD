import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { installWebviewGuard } from "./components/webviewGuard";
import "./i18n";
import "./styles.css";

installWebviewGuard();

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
