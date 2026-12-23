// The queue store (src/state/store.svelte.ts) against a small fake server that moves a base plan on by itself (DESIGN
// 9.6): the page takes the new plan_index and rev, its unsaved edits survive, also with a save in flight, and a real
// conflict is still one.

import {test, vi} from "vitest";

import {queue} from "../src/state/store.svelte";
import assert from "./assert";

// No page here: fetch answers from the fake server below. `hold`: a save waits before the server takes it; `late`: its
// answer waits after the server has taken it.
const server: {tasks: any[]; rev: number; puts: any[]; hold: Promise<void> | null; late: Promise<void> | null} = {tasks: [], rev: 1, puts: [], hold: null, late: null};
vi.stubGlobal("fetch", async (path: string, init: RequestInit) => {
  const reply = (status: number, body: unknown) => new Response(JSON.stringify(body), {status, headers: {"Content-Type": "application/json"}});
  assert.equal(path, "/api/queue");
  if (init.method === "GET") return reply(200, {tasks: structuredClone(server.tasks), rev: String(server.rev)});
  const body = JSON.parse(init.body as string);
  server.puts.push(body);
  if (server.hold) await server.hold;
  if (body.rev !== String(server.rev)) return reply(409, {error: "the document was changed elsewhere", field: "rev"});
  server.tasks = body.tasks;
  server.rev += 1;
  const answer = {tasks: structuredClone(server.tasks), rev: String(server.rev)};
  if (server.late) await server.late;
  return reply(200, answer);
});

const TASKS = [
  {id: "f", type: "Fight", name: "", enabled: true, weekdays: [1, 2, 3, 4, 5, 6, 7], params: {stage: "1-7"}},
  {id: "a", type: "Infrast", name: "", enabled: true, weekdays: [1, 2, 3, 4, 5, 6, 7], params: {mode: 10000, filename: "two.json", plan_index: 0}},
];

function start() {
  Object.assign(server, {tasks: structuredClone(TASKS), rev: 1, puts: [], hold: null, late: null});
  queue.set({tasks: structuredClone(TASKS), rev: "1"});
  const moved: string[][] = [];
  const off = queue.on("server_change", (changes: {id: string}[]) => moved.push(changes.map((change) => change.id)));
  const reloads: boolean[] = [];
  const offReload = queue.on("reload", () => reloads.push(true));
  return {moved, reloads, off: () => (off(), offReload())};
}

// What the backend does after a completed base shift: the task's next plan, a new rev.
function move(value = 1) {
  server.tasks[1].params.plan_index = value;
  server.rev += 1;
}

test("without unsaved edits: the new number and rev, nothing sent", async () => {
  const page = start();
  const held = queue.tasks[1];
  move();
  await queue.sync();
  assert.equal(queue.rev, "2");
  assert.equal(queue.tasks[1], held, "the same object");
  assert.equal(held.params.plan_index, 1);
  assert.deepEqual(page.moved, [["a"]]);
  assert.deepEqual(page.reloads, [], "the views are not rebuilt");
  assert.deepEqual(server.puts, []);
  page.off();
});

test("an unsaved edit survives the move and goes out with the new number", async () => {
  const page = start();
  queue.tasks[0].params.stage = "CE-6";
  queue.changed();
  move();
  await queue.sync();
  assert.deepEqual(server.puts.map((put) => put.rev), ["1", "2"], "refused once (stale rev), then sent again");
  assert.equal(server.tasks[0].params.stage, "CE-6");
  assert.equal(server.tasks[1].params.plan_index, 1);
  assert.equal(queue.rev, String(server.rev));
  assert.equal(queue.saver.dirty, false);
  assert.deepEqual(page.moved, [["a"]]);
  page.off();
});

test("a save in flight: the move comes before the server takes it, or after", async () => {
  for (const before of [true, false]) {
    const page = start();
    queue.tasks[0].params.stage = "CE-6";
    queue.saver.dirty = true;
    let release = () => {};
    server[before ? "hold" : "late"] = new Promise<void>((resolve) => (release = resolve));
    const saving = queue.flush();
    await new Promise((resolve) => setTimeout(resolve, 10));
    move(); // before: the save is then refused (409); after: it was taken and its answer is still on the way
    const synced = queue.sync(); // the event, while the page still waits for the save's answer
    Object.assign(server, {hold: null, late: null});
    release();
    await Promise.all([saving, synced]);
    assert.deepEqual(server.puts.map((put) => put.rev), before ? ["1", "2"] : ["1"], `before: ${before}`);
    assert.equal(server.tasks[0].params.stage, "CE-6");
    assert.equal(server.tasks[1].params.plan_index, 1);
    assert.equal(queue.tasks[1].params.plan_index, 1);
    assert.equal(queue.rev, String(server.rev));
    assert.deepEqual(page.reloads, []);
    page.off();
  }
});

test("the page's own unsaved number wins", async () => {
  const page = start();
  queue.tasks[1].params.plan_index = 2;
  queue.changed();
  move();
  await queue.sync();
  assert.equal(server.tasks[1].params.plan_index, 2);
  assert.equal(queue.rev, String(server.rev));
  assert.deepEqual(page.moved, []);
  page.off();
});

test("another change on the server is a conflict as before", async () => {
  const page = start();
  queue.tasks[1].params.threshold = 0.5;
  queue.changed();
  server.tasks[0].params.stage = "CE-6"; // another page saved
  server.rev += 1;
  await queue.sync();
  assert.deepEqual(queue.tasks, server.tasks, "the server's document; the edit is lost, with the usual message");
  assert.deepEqual(page.reloads, [true]);
  page.off();
});
