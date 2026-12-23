// The suggestion rows of a stage input (DESIGN 6.4), for 关卡指定 and 候选关卡 alike: the stages of the source, then the
// field's own options, each once, with the depot stock of what it drops at the end.

import {t} from "../../lib/i18n.svelte";
import {dropStock, visibleStages} from "../../lib/stages";
import type {SuggestRow} from "../../lib/suggest";
import {optionLabel, rawText} from "./options";
import {stageText} from "./stagetext";
import type {Field} from "./types";

export function stageRows(doc: any, hide: boolean, field: Field): SuggestRow[] {
  const seen = new Set<string>();
  const result: SuggestRow[] = [];
  const add = (value: string, text: string, stock: string) => {
    if (seen.has(value)) return;
    seen.add(value);
    result.push({value, text: text !== value ? text : "", end: stock, endTitle: stock ? `${t("stages.inventory")} ${stock}` : ""});
  };
  for (const entry of visibleStages(doc, hide)) add(entry.value, stageText(entry), dropStock(doc, entry.value));
  for (const option of field.options || []) add(rawText(option.value), optionLabel(option), "");
  return result;
}
