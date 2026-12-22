// What the server writes into a shell other than a profile's page (README: "The shells"): JSON in a data attribute of
// <body>, and the strings of the page's language (`data-strings`, `data-lang`), the only ones it has.

import {initI18n} from "./i18n.svelte";

export function shellJson(text: string | undefined, fallback: any): any {
  try {
    return JSON.parse(text || "") ?? fallback;
  } catch {
    return fallback;
  }
}

export function initShellStrings(data: DOMStringMap) {
  const strings = shellJson(data.strings, {});
  const table = strings && typeof strings === "object" && !Array.isArray(strings) ? strings : {};
  initI18n({zh: table, en: table}, data.lang);
}
