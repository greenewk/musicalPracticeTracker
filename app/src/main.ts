import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// On macOS the window buttons sit inside the sidebar, so it needs top room.
if (/Mac/.test(navigator.platform) && !location.hash.startsWith("#/switcher")) {
  document.documentElement.classList.add("mac");
}

export default mount(App, { target: document.getElementById("app")! });
