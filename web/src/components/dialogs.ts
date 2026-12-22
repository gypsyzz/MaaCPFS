// Dialogs with a body of their own, on top of state/ui.svelte.ts.

import {openDialog} from "../state/ui.svelte";
import PromptBody from "./PromptBody.svelte";

export {confirmDialog, openDialog} from "../state/ui.svelte";

// One line of text; null when cancelled.
export async function promptDialog({titleKey, labelKey, value = "", placeholder = ""}: {titleKey: string; labelKey: string; value?: string; placeholder?: string}): Promise<string | null> {
  let current = value;
  const result = await openDialog({titleKey, body: PromptBody, props: {labelKey, value, placeholder, onvalue: (next: string) => (current = next)}, buttons: [{key: "btn.cancel", value: null}, {key: "btn.confirm", primary: true, action: () => current}]});
  return result === null ? null : String(result);
}
