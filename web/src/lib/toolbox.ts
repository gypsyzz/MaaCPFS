// 识别 of 牛杂: the settings of 公招识别, what its result shows, and the export formats of 干员识别 and 仓库识别, all as MAA's
// GUI has them in 小工具. Without the DOM, for the tests. The results are those of GET /api/toolbox.

import {lang, t} from "./i18n.svelte";

export const TOOLS = ["recruit", "operbox", "depot"] as const;
export type Tool = (typeof TOOLS)[number];

// The one a selected entry of 牛杂 stands for (`tool:recruit`), or null.
export function toolOf(value: string): Tool | null {
  return TOOLS.find((name) => value === `tool:${name}`) || null;
}

// The form of 公招识别 over the config's `recruit_calc`.
export const RECRUIT_FIELDS = [
  {key: "select", kind: "multi", label: {zh: "自动选择 Tags", en: "Select tags automatically"}, default: [3, 4, 5, 6], options: [3, 4, 5, 6].map((level) => ({value: level, label: {zh: `${level} 星`, en: `${level}★`}}))},
  {key: "set_time", kind: "bool", label: {zh: "自动设置时间", en: "Set the time automatically"}, default: true},
  {key: "time_3", kind: "duration", label: {zh: "3 星招募时限", en: "Time for 3★"}, default: 540, min: 60, max: 540, step: 10, show_if: {key: "set_time", eq: true}},
  {key: "time_4", kind: "duration", label: {zh: "4 星招募时限", en: "Time for 4★"}, default: 540, min: 60, max: 540, step: 10, show_if: {key: "set_time", eq: true}},
  {key: "show_potential", kind: "bool", label: {zh: "显示干员潜能（4/5/6★ Tags）", en: "Show potentials (4/5/6★ tags)"}, help: {zh: "请先用「干员识别」获取干员信息。", en: "Needs a finished Operator Recognition."}, default: true},
];

export function operName(oper): string {
  return (lang() === "en" && oper.name_en) || oper.name || oper.id || "";
}

// The combinations of a recruitment: each its level, tags and operators, the rarest first and among them the lowest
// potential. `potential`: a number, "max", "new" (not owned), or null where the GUI shows none.
export function recruitRows(recruit, operbox, showPotential: boolean) {
  const own = new Map<string, any>((operbox?.own || []).map((oper) => [oper.id, oper]));
  return (recruit?.result || []).map((combination) => {
    const opers = (combination.opers || []).map((oper) => {
      const mine = own.get(oper.id);
      const shown = showPotential && own.size > 0 && oper.id && (combination.level >= 4 || oper.level === 1);
      return {id: oper.id, name: operName({...oper, name_en: mine?.name_en}), level: oper.level, potential: !shown ? null : !mine ? "new" : mine.potential === 6 ? "max" : mine.potential};
    });
    const order = (oper) => (oper.potential === "max" ? 6 : typeof oper.potential === "number" ? oper.potential : -1);
    return {level: combination.level, tags: combination.tags || [], opers: opers.sort((a, b) => b.level - a.level || order(a) - order(b))};
  });
}

// Operators by rarity, the highest first; the owned ones by elite, level and potential.
export function byRarity(opers) {
  const groups = new Map<number, any[]>();
  for (const oper of opers || []) groups.set(oper.rarity, [...(groups.get(oper.rarity) || []), oper]);
  return [...groups.entries()].sort((a, b) => b[0] - a[0]).map(([rarity, list]) => ({rarity, opers: list.sort((a, b) => (b.elite || 0) - (a.elite || 0) || (b.level || 0) - (a.level || 0) || (b.potential || 0) - (a.potential || 0))}));
}

export const itemName = (item) => (item.name && (item.name[lang()] || item.name.zh || item.name.en)) || item.id;

// Export -----------------------------------------------------------------------------------------------------------------

export const EXPORTS: Record<"operbox" | "depot", {value: string; key: string; extension: string}[]> = {
  depot: [
    {value: "arkplanner", key: "toolbox.export.arkplanner", extension: "json"},
    {value: "lolicon", key: "toolbox.export.lolicon", extension: "json"},
    {value: "markdown", key: "toolbox.export.markdown", extension: "md"},
    {value: "csv", key: "toolbox.export.csv", extension: "csv"},
  ],
  operbox: [
    {value: "json", key: "toolbox.export.json", extension: "json"},
    {value: "markdown", key: "toolbox.export.markdown", extension: "md"},
    {value: "csv", key: "toolbox.export.csv", extension: "csv"},
  ],
};

const csvCell = (value) => (/[",\n]/.test(String(value ?? "")) ? `"${String(value).replace(/"/g, '""')}"` : String(value ?? ""));

function depotText(format: string, items): string {
  const known = items.filter((item) => item.count >= 0);
  if (format === "arkplanner") return JSON.stringify({"@type": "@penguin-statistics/depot", items: known.map((item) => ({id: item.id, have: item.count, name: itemName(item)}))});
  if (format === "lolicon") return JSON.stringify(Object.fromEntries(known.map((item) => [item.id, item.count])));
  if (format === "markdown") return ["# Arknights Depot Export", "", "| ID | Name | Count |", "| --- | --- | --- |", ...known.map((item) => `| ${item.id} | ${itemName(item)} | ${item.count} |`)].join("\n");
  return ["ID,Name,Count", ...known.map((item) => `${item.id},${csvCell(itemName(item))},${item.count}`)].join("\n");
}

function operboxText(format: string, doc): string {
  const all = [...doc.own.map((oper) => ({...oper, own: true})), ...doc.missing.map((oper) => ({...oper, own: false}))].map((oper) => ({id: oper.id, name: operName(oper), rarity: oper.rarity, elite: oper.elite || 0, level: oper.level || 0, own: oper.own, potential: oper.potential || 0}));
  if (format === "json") return JSON.stringify(all, null, 2);
  const heads = ["name", "id", "rarity", "elite", "level", "own", "potential"].map((key) => t(`toolbox.head.${key}`));
  const row = (oper) => [oper.name, oper.id, oper.rarity, oper.elite, oper.level, t(oper.own ? "toolbox.yes" : "toolbox.no"), oper.potential];
  if (format === "markdown") return [`| ${heads.join(" | ")} |`, `| ${heads.map(() => ":--").join(" | ")} |`, ...all.map((oper) => `| ${row(oper).join(" | ")} |`)].join("\n");
  return [heads, ...all.map(row)].map((cells) => cells.map(csvCell).join(",")).join("\n");
}

// The text of a result in one of its formats, and the name of its file.
export function exported(tool: "operbox" | "depot", format: string, doc): {text: string; name: string} {
  const extension = EXPORTS[tool].find((item) => item.value === format)?.extension || "txt";
  return {text: tool === "depot" ? depotText(format, doc.items) : operboxText(format, doc), name: `Arknights_${tool === "depot" ? "Depot" : "OperBox"}_Export.${extension}`};
}
