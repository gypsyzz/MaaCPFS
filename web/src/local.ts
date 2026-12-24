// The local settings at /local/ (SPEC 4.3, 6). The app opens it as /local/#token=<64 hex>: no request carries the
// fragment. The token is kept in sessionStorage, for this tab only (a reload keeps it, another tab does not have it),
// and taken out of the address at once.

import {mount} from "svelte";
import "./app.css";
import "./lib/appwindow";
import LocalSettings from "./components/local/LocalSettings.svelte";
import {TOKEN_KEY, takeToken} from "./lib/local";
import {initShellStrings} from "./lib/shell";

const body = document.body.dataset;
initShellStrings(body);

// A browser that refuses storage: the token lasts as long as the page.
function tabStorage(): Storage | null {
  try {
    return sessionStorage;
  } catch {
    return null;
  }
}

const storage = tabStorage();
const token = takeToken(location, storage || {getItem: () => null, setItem: () => {}}, (address) => history.replaceState(history.state, "", address));

function forget() {
  try {
    storage?.removeItem(TOKEN_KEY);
  } catch {
    // nothing kept
  }
}

mount(LocalSettings, {target: document.body, props: {token, version: body.version || "", forget}});
