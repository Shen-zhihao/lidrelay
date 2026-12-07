import { createRoot } from "react-dom/client";
import App from "@/App";
import { relayNest } from "@/api/relayNest";
import { appName } from "@/data/application";
import TrayPanel from "@/pages/trayPanel";
import "./styles.css";

document.title = appName;
const isTrayPanel = relayNest.getWindowLabel() === "tray-panel";
if (isTrayPanel) document.documentElement.dataset.trayWindow = "";

const root = document.getElementById("root");
if (!root) throw new Error("Missing RelayNest root element");

createRoot(root).render(isTrayPanel ? <TrayPanel /> : <App />);
