// Stage suggestions of `options_from: stages` (DESIGN 6.4): which entries to offer, the note under the field when
// the value will not work today, and what a stage drops with the depot stock (9.4), from MAA's data or, where that names
// no item, the game's stage table. Pure: no DOM, so the tests run it without a browser. `doc` is the response of
// GET /api/options/stages.

import {L, lang, t} from "./i18n.svelte";

// The GUI treats an unknown code of two letters and one or two digits ("AD-7") as a stage of an event that has ended.
export const EVENT_CODE_RE = /^[A-Za-z]{2}-\d{1,2}$/;
// A typed stage as the resource's stages.json names it: "12-17-HARD" drops what "12-17" does.
const DIFFICULTY_RE = /-(HARD|NORMAL)$/i;
// What 合成玉 is made from: 源石碎片, which a factory makes from 固源岩 or 装置 only. An event's text about 玉 ("每理智0.7玉")
// belongs to these items of the stage table.
const JADE_SOURCES = ["30012", "30062"];

const own = (object, key) => !!object && typeof object === "object" && Object.prototype.hasOwnProperty.call(object, key);

function entriesOf(doc) {
  return doc && Array.isArray(doc.options) ? doc.options : [];
}

// Entries to suggest: never hidden ones; with `hide` (ui.hide_closed_stages) only those open now and usable.
export function visibleStages(doc, hide) {
  return entriesOf(doc).filter((entry) => !entry.hidden && (!hide || (entry.open && entry.usable !== false)));
}

// The kinds of resource stages with their highest stage (the server's RESOURCE_KINDS): MaaCore takes the kind alone
// ("CE": the highest stage that is open and can be auto-deployed) or a full code ("CE-5").
const RESOURCE_KINDS = {CE: 6, LS: 6, CA: 5, AP: 5, SK: 5};

// "CE" for "CE" itself and for "CE-1" to "CE-6", whatever the case of the letters; null for anything else.
export function resourceKind(value) {
  const found = /^([A-Za-z]{2})(?:-([1-9]\d?))?$/.exec(value);
  if (!found) return null;
  const kind = found[1].toUpperCase();
  if (!own(RESOURCE_KINDS, kind)) return null;
  return found[2] === undefined || Number(found[2]) <= RESOURCE_KINDS[kind] ? kind : null;
}

// The entry that decides for `value`, as the server's entry_of has it: its own; for a resource stage with a number
// ("CE-5") the one of its kind ("CE"); for another code of two letters and a number a permanent stage with the same
// letters ("OF-2" beside "OF-1"); and a stage of the same event, for a stage of it that the list does not name ("UR-3"
// beside "UR-7", where MaaCore finds the stages its own way: doc.own_way) and for the event's "SSReopen-XX".
function entryOf(doc, value) {
  const entries = entriesOf(doc);
  const exact = entries.find((item) => item.value === value);
  if (exact) return exact;
  const kind = resourceKind(value);
  if (kind) return entries.find((item) => item.kind === "permanent" && item.value === kind) || null;
  const rerun = /^SSReopen-(..)$/.exec(value);
  const letters = EVENT_CODE_RE.test(value) ? value.slice(0, 2) : rerun ? rerun[1] : null;
  if (!letters) return null;
  const same = (item) => EVENT_CODE_RE.test(item.value) && item.value.slice(0, 2).toUpperCase() === letters.toUpperCase();
  if (!rerun) {
    const permanent = entries.find((item) => item.kind === "permanent" && same(item));
    if (permanent) return permanent;
    if (!doc.own_way) return null;
  }
  const ofEvent = entries.filter((item) => item.kind === "event" && same(item));
  return ofEvent.find((item) => item.open && item.usable !== false) || ofEvent[0] || null;
}

// Why `value` will not work today, or null. A warning only; it never blocks saving or running.
//   {kind: "closed_today", days}            a permanent stage that is not open on this game day
//   {kind: "not_started", start}            a stage of an event that has not started
//   {kind: "unusable", reason, minimum}     an event stage the installed MAA cannot run (reason as in the response)
//   {kind: "event_ended"}                   an event-like code that is not a stage of an open event
// Empty values and other hand-typed stages ("4-10", "H10-1-Hard", Annihilation) get no note, and
// without activity data there is no "event_ended" note, since the open event is not known.
export function stageNote(doc, value) {
  if (!doc || typeof value !== "string" || value === "") return null;
  // A rerun MaaCore refuses (`no_rerun`: the event keeps a way to its stages of its own), listed or typed by hand.
  const rerun = /^SSReopen-(..)$/.exec(value);
  if (rerun && Array.isArray(doc.no_rerun) && doc.no_rerun.includes(rerun[1].toUpperCase())) return {kind: "unusable", reason: "not_in_resource", minimum: ""};
  const entry = entryOf(doc, value);
  if (entry && entry.kind === "permanent") return entry.open ? null : {kind: "closed_today", days: entry.days || []};
  if (entry && entry.kind === "event") {
    if (entry.usable === false) return {kind: "unusable", reason: entry.reason, minimum: entry.minimum_required || ""};
    return entry.open ? null : {kind: "not_started", start: entry.start};
  }
  if (EVENT_CODE_RE.test(value) && doc.activity) return {kind: "event_ended"};
  return null;
}

// An item id as {id, name, count}: name null when the item index does not name it, count null when the depot does not
// list it or was never scanned.
function itemOf(doc, id) {
  const item = own(doc.items, id) ? doc.items[id] : {};
  const named = item.name && typeof item.name === "object" && (item.name.zh || item.name.en);
  return {id, name: named ? item.name : null, count: Number.isInteger(item.count) ? item.count : null};
}

// A code typed by hand as a key of `map`: as typed, else without "-HARD" / "-NORMAL" ("12-17-HARD" drops what "12-17" does).
function codeIn(map, value) {
  const code = own(map, value) ? value : value.replace(DIFFICULTY_RE, "");
  return own(map, code) ? code : null;
}

// What `value` drops by MAA's data, as groups of {id, name, count}: a listed stage its own `drops`, a code typed by
// hand the resource's one main drop. [] for none.
export function stageDrops(doc, value) {
  if (!doc || typeof value !== "string" || value === "") return [];
  const entry = entriesOf(doc).find((item) => item.value === value);
  let groups = entry ? entry.drops : null;
  if (!entry) {
    const code = codeIn(doc.main_drops, value);
    groups = code !== null && typeof doc.main_drops[code] === "string" ? [[doc.main_drops[code]]] : [];
  }
  if (!Array.isArray(groups)) return [];
  return groups.filter((group) => Array.isArray(group) && group.length).map((group) => group.map((id) => itemOf(doc, id)));
}

// What `value` drops by the game's stage table, separate items {id, name, count} (each a main drop of its own, unlike
// the groups of the chip stages): a listed stage its `table_drops`, a code typed by hand the top-level `table_drops`.
// Only used where stageDrops gives none; [] for none. Items without a name are left out.
export function tableDrops(doc, value) {
  if (!doc || typeof value !== "string" || value === "") return [];
  const entry = entriesOf(doc).find((item) => item.value === value);
  const code = entry ? null : codeIn(doc.table_drops, value);
  const ids = entry ? entry.table_drops : code !== null ? doc.table_drops[code] : null;
  if (!Array.isArray(ids)) return [];
  return ids.filter((id) => typeof id === "string").map((id) => itemOf(doc, id)).filter((item) => item.name);
}

// The stock numbers as the GUI writes them: "12" for one item, "12&3" for a group (a chip stage's two classes),
// "12&3 / 4&--" for several groups ("--" not known);
// "" when no number is known, so that no bracket is shown at all.
export function stockText(groups) {
  if (!groups.some((group) => group.some((item) => item.count !== null))) return "";
  return groups.map((group) => group.map((item) => (item.count === null ? "--" : String(item.count))).join("&")).join(" / ");
}

// A large number as MAA's GUI shortens it (its FormatNumber without the short thousands): plain below 10000, then
// "12.3k", "3.5M", "1.2B", one decimal at most.
export function shortNumber(number) {
  const short = (divisor, letter) => `${Math.round(number / (divisor / 10)) / 10}${letter}`;
  if (number >= 1e9) return short(1e9, "B");
  if (number >= 1e6) return short(1e6, "M");
  if (number >= 1e4) return short(1e3, "k");
  return String(number);
}

// What a resource stage counts in the depot (the entry's `stock`, pairs of item and what one of it counts: CE the
// 龙门币, LS the 作战记录 by their 经验), as MAA's GUI adds it to the tip since v6.24.0: the sum over the items the depot
// knows, shortened; "" for an entry without the rule and while none of the items is known.
function countedStock(doc, entry) {
  const parts = entry && Array.isArray(entry.stock) ? entry.stock.filter((part) => Array.isArray(part) && typeof part[0] === "string" && Number.isFinite(part[1])) : [];
  const known = parts.map((part) => [itemOf(doc, part[0]).count, part[1]]).filter(([count]) => count !== null);
  return known.length ? shortNumber(known.reduce((sum, [count, weight]) => sum + count * weight, 0)) : "";
}

// 合成玉 per sanity of an event's stage, when MAA's data gives it (`orundum_efficiency`, since MAA v6.24.0-beta.1).
function efficiencyOf(entry) {
  return entry && typeof entry.orundum_efficiency === "string" && entry.orundum_efficiency ? entry.orundum_efficiency : null;
}

// What an event's stage says about itself: its 玉 per sanity as MAA's GUI words it ("0.7 合成玉/理智"), else MAA's text
// for its drop ("每理智0.7玉", "代理1~8关").
function eventText(entry) {
  const efficiency = efficiencyOf(entry);
  if (efficiency !== null) return t("stages.orundum_efficiency", {n: efficiency});
  return entry && typeof entry.drop_text === "string" ? entry.drop_text : "";
}

// The stage table's items of `value` in the order of the line, and the event's text: `inside` when the text is about 玉
// and an item is what 玉 is made from (JADE_SOURCES). Those items come first then, the text in the first one's bracket;
// any other text goes at the end of the line.
function tableLayout(doc, value) {
  const items = tableDrops(doc, value);
  const entry = items.length ? entriesOf(doc).find((item) => item.value === value) : null;
  const text = eventText(entry);
  const jade = efficiencyOf(entry) !== null || text.includes("玉") ? items.filter((item) => JADE_SOURCES.includes(item.id)) : [];
  return jade.length ? {items: [...jade, ...items.filter((item) => !jade.includes(item))], text, inside: true} : {items, text, inside: false};
}

// The numbers at the end of a suggestion row: those of the line's bracket, or "540 / 2885" for the stage table's items
// (in the line's order).
export function dropStock(doc, value) {
  // As the line under the field: not the drop item of a stage that is fought for 玉.
  const entry = value ? entriesOf(doc).find((item) => item.value === value) : null;
  const groups = efficiencyOf(entry) !== null ? [] : stageDrops(doc, value);
  if (!groups.length && countedStock(doc, entry)) return countedStock(doc, entry);
  return stockText(groups.length ? groups : tableLayout(doc, value).items.map((item) => [item]));
}

// The stage table's items for the line, one part each: "固源岩 (库存 540)", "糖 (库存 --)", without brackets when no
// count is known; `note` goes into the first one's bracket: "固源岩 (库存 540，每理智0.7玉)", "固源岩 (每理智0.7玉)".
function tableParts(items, note) {
  const known = items.some((item) => item.count !== null);
  return items.map((item, index) => {
    const inside = [known ? `${t("stages.inventory")} ${item.count === null ? "--" : item.count}` : "", index === 0 ? note : ""].filter(Boolean);
    const name = L(item.name, item.id);
    return inside.length ? `${name} (${inside.join(lang() === "zh" ? "，" : ", ")})` : name;
  });
}

// The line under the stage field in parts that are kept whole where it wraps (the stage table's items one by one, each
// with the separator that follows it, then the event's text unless it went into a bracket), else the line as one part.
// dropLine joins them.
export function dropParts(doc, value) {
  const entry = value ? entriesOf(doc).find((item) => item.value === value) : null;
  // A stage MAA's data gives the 玉 per sanity of is fought for that, whatever else it names as its drop.
  const groups = efficiencyOf(entry) !== null ? [] : stageDrops(doc, value);
  const tip = entry && entry.kind === "permanent" ? L(entry.tip) : "";
  const text = eventText(entry);
  if (!groups.length) {
    const table: {items: any[]; text?: string; inside?: boolean} = tip ? {items: []} : tableLayout(doc, value);
    if (table.items.length) {
      const parts = [...tableParts(table.items, table.inside ? text : ""), ...(text && !table.inside ? [text] : [])];
      parts[0] = `${value}: ${parts[0]}`;
      return parts.map((part, index) => (index === parts.length - 1 ? part : `${part} ${index < table.items.length - 1 ? "/" : "·"}`));
    }
    const counted = tip ? countedStock(doc, entry) : "";
    const line = tip ? (counted ? `${tip} (${t("stages.inventory")} ${counted})` : tip) : text ? `${value}: ${text}` : "";
    return line ? [line] : null;
  }
  const single = groups.length === 1 && groups[0].length === 1 ? groups[0][0] : null;
  const head = tip || (single && single.name ? `${value}: ${L(single.name, single.id)}` : "");
  if (!head) return null;
  const stock = stockText(groups);
  return [stock ? `${head} (${t("stages.inventory")} ${stock})` : head];
}

// The line under the stage field, the GUI's stage tip: "UR-8: 扭转醇 (库存 12)" for a stage with one item, the
// catalog's tip for the others, "PR-A-1: 奶&盾芯片 (库存 12&3)": a chip stage has the stock of what it drops, chips or
// chip packs, not all three tiers as in MAA's GUI (the user's choice, 2026-12-28). Without a drop item from MAA's data:
// the stage table's items, each with its count, and the event stage's text, in the bracket of what 玉 is made from when
// it is about 玉 ("UR-5: 固源岩 (库存 540，每理智0.7玉) / 糖 (库存 2885)"), else at the end ("XX-1: 糖 (库存 2885) · 代理");
// else no number: the text ("UR-5: 每理智0.7玉") or the tip alone ("AP: 红票"). CE and LS have what they are fought for
// in the depot (countedStock): "CE: 龙门币 (库存 3.5M)", "LS: 经验 (库存 1.2M)". Null for 当前/上次 (empty) and for stages
// nothing is known about.
export function dropLine(doc, value) {
  const parts = dropParts(doc, value);
  return parts ? parts.join(" ") : null;
}
