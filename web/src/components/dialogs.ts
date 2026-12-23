// Dialogs with a body of their own, on top of state/ui.svelte.ts.

import {openDialog, pasted} from "../state/ui.svelte";
import PasteBody from "./PasteBody.svelte";
import PromptBody from "./PromptBody.svelte";

export {confirmDialog, openDialog} from "../state/ui.svelte";

// One line of text; null when cancelled.
export async function promptDialog({titleKey, labelKey, value = "", placeholder = ""}: {titleKey: string; labelKey: string; value?: string; placeholder?: string}): Promise<string | null> {
  let current = value;
  const result = await openDialog({titleKey, body: PromptBody, props: {labelKey, value, placeholder, onvalue: (next: string) => (current = next)}, buttons: [{key: "btn.cancel", value: null}, {key: "btn.confirm", primary: true, action: () => current}]});
  return result === null ? null : String(result);
}

// Text pasted by hand. `take` uses it, or says what is wrong with it, which keeps the dialog open.
export async function pasteDialog({titleKey, helpKey, placeholder = "", take}: {titleKey: string; helpKey: string; placeholder?: string; take: (text: string) => string}): Promise<void> {
  const typed = pasted();
  await openDialog({
    titleKey,
    body: PasteBody,
    props: {typed, helpKey, placeholder},
    wide: true,
    buttons: [{key: "btn.cancel", value: null}, {key: "btn.confirm", primary: true, action: () => ((typed.error = take(typed.text)) ? false : true)}],
  });
}
