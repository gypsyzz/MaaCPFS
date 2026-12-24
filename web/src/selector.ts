// The user selector at `/` (DESIGN 12.3): one box per profile, two per row, and the button in the top bar that adds a user.

import {mount} from "svelte";
import "./app.css";
import "./lib/appwindow";
import Selector from "./components/selector/Selector.svelte";

mount(Selector, {target: document.body});
