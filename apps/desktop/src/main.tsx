import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Overlay } from "./Overlay";
import "./styles.css";
import "./falcon.css";

const overlay = window.location.hash === "#overlay";
if (overlay) document.documentElement.classList.add("overlay");

const root = document.getElementById("root");
if (!root) throw new Error("missing #root");
createRoot(root).render(<StrictMode>{overlay ? <Overlay /> : <App />}</StrictMode>);
