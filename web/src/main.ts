// One profile's page: the shell's loading line gives way to the app.

import {mount} from "svelte";
import "./app.css";
import "./lib/appwindow";
import App from "./components/App.svelte";

document.getElementById("shell-message")?.remove();
mount(App, {target: document.body});
