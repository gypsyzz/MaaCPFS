// The words of the form's controls that are not in src/lib: option texts (never JSON) and the stage field's suggestion
// texts and note (src/components/form/options.ts, stagetext.ts, DESIGN 6.1, 6.4).

import {test} from "vitest";

import {optionLabel, rawText} from "../src/components/form/options";
import {noteText, stageText} from "../src/components/form/stagetext";
import {initI18n} from "../src/lib/i18n.svelte";
import assert from "./assert";
import {strings} from "./catalog";

test("an option's label in the page's language, else its value written out; a stored value without an option as text", () => {
  initI18n(strings, "en");
  assert.equal(optionLabel({value: 1, label: {zh: "一", en: "One"}}), "One");
  assert.equal(optionLabel({value: 1, label: {zh: "一"}}), "一");
  assert.equal(optionLabel({value: "Phantom"}), "Phantom");
  assert.equal(optionLabel({value: true}), "true");
  assert.equal(optionLabel({value: null}), "null");
  assert.equal(rawText("text"), "text");
  assert.equal(rawText(5), "5");
  assert.equal(rawText({a: [1, 2]}), "(a: [1, 2])");
  assert.equal(rawText(null), "—");
  initI18n(strings, "zh");
});

test("a suggested stage: the event, why it cannot be used or when it opens; a permanent stage's label or tip and days", () => {
  initI18n(strings, "zh");
  const event = {value: "DS-8", kind: "event", open: true, usable: true, event: "星星不愿入睡", start: null};
  assert.equal(stageText(event), "星星不愿入睡");
  assert.equal(stageText({...event, usable: false, reason: "core_too_old", minimum_required: "v6.24.0"}), "星星不愿入睡 · 不可用：需要 MaaCore v6.24.0 或更新版本");
  assert.ok(stageText({...event, open: false, start: "2026-12-20T08:00:00Z"}).startsWith("星星不愿入睡 · "));
  assert.ok(stageText({...event, open: false, start: "2026-12-20T08:00:00Z"}).endsWith(" 开放"));
  const permanent = {value: "CE-6", kind: "permanent", label: {zh: "龙门币-6/5", en: "CE-6"}, tip: {zh: "CE-6: 龙门币", en: "CE-6: LMD"}, open: true, days: [2, 4, 6, 7]};
  assert.equal(stageText(permanent), "龙门币-6/5");
  assert.equal(stageText({...permanent, open: false}), "龙门币-6/5 · 周二、周四、周六、周日开放");
  initI18n(strings, "en");
  assert.equal(stageText(permanent), "CE-6: LMD", "a label that is only the code: the tip");
  initI18n(strings, "zh");
});

test("the note under the stage field, by kind", () => {
  initI18n(strings, "zh");
  assert.equal(noteText("AP-5", {kind: "closed_today", days: [1, 4]}), "AP-5 今天不开放，开放日：周一、周四");
  assert.equal(noteText("DS-6", {kind: "unusable", reason: "not_in_resource", minimum: ""}), "DS-6 不可用：已安装的资源里没有这个关卡，请更新资源");
  assert.equal(noteText("AD-7", {kind: "event_ended"}), "AD-7 不是当前开放活动的关卡，活动可能已结束");
  assert.ok(noteText("XY-8", {kind: "not_started", start: "2026-12-20T08:00:00Z"}).startsWith("XY-8 尚未开放，"));
});
