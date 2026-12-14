import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// The main window on macOS is transparent with a vibrancy sidebar.
if (/Mac/.test(navigator.platform) && !location.hash.startsWith("#/switcher")) {
  document.documentElement.classList.add("mac");
}

export default mount(App, { target: document.getElementById("app")! });
