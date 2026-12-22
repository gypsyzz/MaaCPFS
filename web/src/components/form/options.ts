// Texts of options and of stored values the options do not have (DESIGN 6.1): never JSON.

import {L} from "../../lib/i18n.svelte";
import {plainInline} from "../../lib/readonly";

export function optionLabel(option: {value: any; label?: any}): string {
  return L(option.label, typeof option.value === "string" ? option.value : JSON.stringify(option.value));
}

// A stored value no option has, as text: a string as it is, anything else written out.
export function rawText(value: unknown): string {
  return typeof value === "string" ? value : plainInline(value, true);
}
