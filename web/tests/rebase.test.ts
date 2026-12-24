// The page's queue against the server's own change (src/lib/rebase.ts, DESIGN 9.6): after a completed base shift the
// server moves an Infrast task's plan_index on, and the page takes that number and keeps its unsaved edits.

import assert from "./assert";
import {test} from "vitest";

import {applyChanges, serverChanges} from "../src/lib/rebase";

const infrast = (id: string, planIndex?: number, extra = {}) => ({id, type: "Infrast", name: "", enabled: true, weekdays: [1, 2, 3, 4, 5, 6, 7], params: {mode: 10000, filename: "two.json", ...(planIndex === undefined ? {} : {plan_index: planIndex}), ...extra}});
const fight = (stage = "1-7") => ({id: "f", type: "Fight", name: "", enabled: true, weekdays: [1, 2, 3, 4, 5, 6, 7], params: {stage}});
const copy = (value) => structuredClone(value);

test("the server's new plan_index is taken; the page's other edits stay", () => {
  const base = [fight(), infrast("a", 0)];
  const local = copy(base);
  local[0].params.stage = "CE-6"; // not saved yet
  local[1].params.threshold = 0.5;
  local.push(infrast("new", 1)); // added here
  const server = [fight(), infrast("a", 1)];
  const changes = serverChanges(base, local, server);
  assert.deepEqual(changes, [{id: "a", key: "plan_index", value: 1}]);
  const held = local[1];
  applyChanges(local, changes!);
  assert.equal(local[1], held, "changed in place: the views keep their objects");
  assert.deepEqual(local[1].params, {mode: 10000, filename: "two.json", plan_index: 1, threshold: 0.5});
  assert.equal(local[0].params.stage, "CE-6");
  assert.equal(local[2].params.plan_index, 1);
});

test("an absent plan_index is 0's place: added, and removed again", () => {
  assert.deepEqual(serverChanges([infrast("a")], [infrast("a")], [infrast("a", 1)]), [{id: "a", key: "plan_index", value: 1}]);
  const changes = serverChanges([infrast("a", 1)], [infrast("a", 1)], [infrast("a")]);
  assert.deepEqual(changes, [{id: "a", key: "plan_index", value: undefined}]);
  const local = [infrast("a", 1)];
  applyChanges(local, changes!);
  assert.equal(Object.prototype.hasOwnProperty.call(local[0].params, "plan_index"), false);
});

test("the page's own plan_index wins; a task deleted or moved here is no problem", () => {
  const base = [infrast("a", 0), infrast("b", 2)];
  const server = [infrast("a", 1), infrast("b", 0)];
  assert.deepEqual(serverChanges(base, [infrast("a", 3), infrast("b", 2)], server), [{id: "b", key: "plan_index", value: 0}]);
  assert.deepEqual(serverChanges(base, [infrast("b", 2)], server), [{id: "b", key: "plan_index", value: 0}], "a deleted here");
  assert.deepEqual(serverChanges(base, [infrast("b", 2), infrast("a", 0)], server), [{id: "a", key: "plan_index", value: 1}, {id: "b", key: "plan_index", value: 0}], "reordered here");
  assert.deepEqual(serverChanges(base, copy(base), copy(base)), [], "nothing changed");
});

test("any other change on the server is a conflict, as before", () => {
  const base = [fight(), infrast("a", 0)];
  const cases = {
    "another param": [fight("CE-6"), infrast("a", 1)],
    "a name": [fight(), {...infrast("a", 1), name: "Day"}],
    "enabled": [{...fight(), enabled: false}, infrast("a", 0)],
    "weekdays": [fight(), {...infrast("a", 0), weekdays: [6, 7]}],
    "the order": [infrast("a", 0), fight()],
    "a task added": [fight(), infrast("a", 1), infrast("b", 0)],
    "a task removed": [infrast("a", 1)],
    "another id": [fight(), infrast("x", 1)],
  };
  for (const [name, server] of Object.entries(cases)) assert.equal(serverChanges(base, copy(base), server), null, name);
  assert.equal(serverChanges(undefined, [], []), null);
  assert.equal(serverChanges([], [], undefined), null);
});

test("使用源石 goes back to 0 in the same way", () => {
  const stone = (value: number, extra = {}) => ({...fight(), params: {stage: "1-7", stone: value, ...extra}});
  assert.deepEqual(serverChanges([stone(3)], [stone(3, {times: 5})], [stone(0)]), [{id: "f", key: "stone", value: 0}]);
  assert.deepEqual(serverChanges([stone(3)], [stone(4)], [stone(0)]), [], "typed anew here: the page's own");
  assert.deepEqual(serverChanges([stone(3), infrast("a", 0)], [stone(3), infrast("a", 0)], [stone(0), infrast("a", 1)]), [{id: "f", key: "stone", value: 0}, {id: "a", key: "plan_index", value: 1}]);
  assert.equal(serverChanges([stone(3)], [stone(3)], [stone(0, {times: 2})]), null);
});

test("goals of 干员培养 that a run has reached leave the page's list", () => {
  const train = (plans: unknown[]) => ({id: "t", type: "OperProgress", name: "", enabled: true, weekdays: [1, 2, 3, 4, 5, 6, 7], params: {plans}});
  const both = {role: "Warrior", name: "陈", elite: 2, skill_level: 7};
  const left = {role: "Warrior", name: "陈", skill_level: 7};
  const local = [train([both]), fight("CE-6")];
  const changes = serverChanges([train([both]), fight()], local, [train([left]), fight()]);
  assert.deepEqual(changes, [{id: "t", key: "plans", value: [left]}]);
  applyChanges(local, changes!);
  assert.deepEqual([local[0].params, local[1].params], [{plans: [left]}, {stage: "CE-6"}]);
  assert.deepEqual(serverChanges([train([both])], [train([both, left])], [train([])]), [], "edited here and not saved yet: the page's own");
});
