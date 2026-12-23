// 识别 of 牛杂 (src/lib/toolbox.ts): what 公招识别 shows and the export formats of MAA's GUI; and the choices of a number (schema.ts).

import {beforeAll, test} from "vitest";

import {initI18n} from "../src/lib/i18n.svelte";
import {flagSet, withFlag} from "../src/lib/schema";
import {byRarity, exported, recruitRows, toolOf} from "../src/lib/toolbox";
import assert from "./assert";
import {strings} from "./catalog";

beforeAll(() => initI18n(strings, "zh"));

const operbox = {
  own: [
    {id: "a", name: "煌", name_en: "Blaze", rarity: 6, elite: 2, level: 90, potential: 6},
    {id: "b", name: "艾雅法拉", rarity: 6, elite: 2, level: 60, potential: 2},
    {id: "c", name: "夜刀", rarity: 2, elite: 0, level: 30, potential: 6},
  ],
  missing: [{id: "d", name: "年", rarity: 6}],
};

test("the operators of a combination: the rarest first, then the lowest potential, with what is new", () => {
  const recruit = {result: [{level: 6, tags: ["高级资深干员"], opers: [{id: "a", name: "煌", level: 6}, {id: "c", name: "夜刀", level: 2}, {id: "b", name: "艾雅法拉", level: 6}, {id: "d", name: "年", level: 6}]}]};
  const [row] = recruitRows(recruit, operbox, true);
  assert.deepEqual(row.opers.map((oper) => [oper.name, oper.potential]), [["年", "new"], ["艾雅法拉", 2], ["煌", "max"], ["夜刀", "max"]]);
  assert.deepEqual(recruitRows(recruit, operbox, false)[0].opers.map((oper) => oper.potential), [null, null, null, null]);
  assert.equal(recruitRows(recruit, null, true)[0].opers[0].potential, null, "without 干员识别 nobody knows");
  assert.equal(recruitRows({result: [{level: 3, tags: [], opers: [{id: "d", name: "年", level: 3}]}]}, operbox, true)[0].opers[0].potential, null, "3★ tags show none");
  assert.deepEqual(recruitRows(null, operbox, true), []);
});

test("operators by rarity", () => {
  assert.deepEqual(byRarity(operbox.own).map((group) => [group.rarity, group.opers.map((oper) => oper.name)]), [[6, ["煌", "艾雅法拉"]], [2, ["夜刀"]]]);
});

test("the export formats of MAA's GUI", () => {
  const depot = {items: [{id: "30012", name: {zh: "固源岩", en: "Orirock Cube"}, count: 540}, {id: "x,1", name: {}, count: 2}]};
  assert.equal(exported("depot", "arkplanner", depot).text, '{"@type":"@penguin-statistics/depot","items":[{"id":"30012","have":540,"name":"固源岩"},{"id":"x,1","have":2,"name":"x,1"}]}');
  assert.equal(exported("depot", "lolicon", depot).text, '{"30012":540,"x,1":2}');
  assert.deepEqual(exported("depot", "csv", depot), {text: 'ID,Name,Count\n30012,固源岩,540\nx,1,"x,1",2', name: "Arknights_Depot_Export.csv"});
  assert.ok(exported("depot", "markdown", depot).text.endsWith("| 30012 | 固源岩 | 540 |\n| x,1 | x,1 | 2 |"));
  const list = JSON.parse(exported("operbox", "json", operbox).text);
  assert.deepEqual([list.length, list[0], list[3]], [4, {id: "a", name: "煌", rarity: 6, elite: 2, level: 90, own: true, potential: 6}, {id: "d", name: "年", rarity: 6, elite: 0, level: 0, own: false, potential: 0}]);
  assert.equal(exported("operbox", "markdown", operbox).text.split("\n")[2], "| 煌 | a | 6 | 2 | 90 | 是 | 6 |");
});

test("a number whose bits are choices", () => {
  assert.equal(withFlag(withFlag(0, 4, true), 1, true), 5);
  assert.equal(withFlag(4096 + 5, 1, false), 4100, "a bit no choice has stays");
  assert.equal(withFlag("x", 2, true), 2);
  assert.ok(flagSet(5, 4) && !flagSet(5, 2) && !flagSet(null, 1));
});

test("an entry of 牛杂 that stands for a recognition", () => {
  assert.deepEqual(["tool:recruit", "tool:depot", "tool:gacha", "recruit", ""].map(toolOf), ["recruit", "depot", null, null, null]);
});
