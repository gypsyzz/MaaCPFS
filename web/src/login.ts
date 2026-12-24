// The login page at /login (SPEC 7): the password, once per browser.

import {mount} from "svelte";
import "./app.css";
import "./lib/appwindow";
import Login from "./components/login/Login.svelte";

mount(Login, {target: document.body});
