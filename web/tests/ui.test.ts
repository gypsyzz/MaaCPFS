// The page's own state for toasts, dialogs and the save indicator (src/state/ui.svelte.ts), and the task names of the
// list (src/state/tasks.ts).

import {test} from "vitest";

import {initI18n} from "../src/lib/i18n.svelte";
import {catalog} from "../src/state/store.svelte";
import {taskLabel} from "../src/state/tasks";
import {DIALOG_KEY_GRACE_MS, confirmDialog, dialogClosed, dialogs, dismissToast, isOpeningKeystroke, openDialog, saveIndicator, setSaveState, toast, toasts} from "../src/state/ui.svelte";
import assert from "./assert";
import {loadTask, strings} from "./catalog";

test("toasts: at most five, the oldest go first; one can be closed", () => {
  toasts.splice(0);
  for (let index = 1; index <= 7; index++) toast(`message ${index}`, index === 7 ? "error" : "info", 0);
  assert.deepEqual(
    toasts.map((item) => item.message),
    ["message 3", "message 4", "message 5", "message 6", "message 7"],
  );
  assert.equal(toasts[4].level, "error");
  dismissToast(toasts[0].id);
  assert.equal(toasts.length, 4);
  toast(["title", "line 1", "line 2"], "warn", 0);
  assert.deepEqual(toasts[4].message, ["title", "line 1", "line 2"]);
  toasts.splice(0);
});

test("a confirmation: 取消 first; with safe cancel it is the prominent button and has the focus", async () => {
  dialogs.splice(0);
  const plain = confirmDialog({titleKey: "farm.delete_title", message: "Delete?", okKey: "btn.delete", danger: true});
  const safe = confirmDialog({title: "6★", message: "Sure?", okKey: "btn.enable", safe: "cancel"});
  assert.equal(dialogs.length, 2);
  assert.deepEqual(
    dialogs[0].buttons.map((button) => [button.key, button.value, Boolean(button.primary), Boolean(button.danger), Boolean(button.focus)]),
    [
      ["btn.cancel", false, false, false, false],
      ["btn.delete", true, false, true, false],
    ],
  );
  assert.deepEqual(
    dialogs[1].buttons.map((button) => [button.key, Boolean(button.primary), Boolean(button.focus)]),
    [
      ["btn.cancel", true, true],
      ["btn.enable", false, false],
    ],
  );
  assert.equal(dialogs[0].message, "Delete?");
  dialogClosed(dialogs[1].id, null); // Escape
  dialogClosed(dialogs[0].id, true);
  assert.equal(await plain, true);
  assert.equal(await safe, false);
  assert.equal(dialogs.length, 0);
});

test("a dialog without buttons gets one to confirm; closing an unknown dialog changes nothing", async () => {
  const opened = openDialog({title: "x", message: ""});
  assert.deepEqual(dialogs[0].buttons, [{key: "btn.confirm", value: true, primary: true}]);
  dialogClosed(-1, true);
  assert.equal(dialogs.length, 1);
  dialogClosed(dialogs[0].id, "value");
  assert.equal(await opened, "value");
});

test("the save indicator: failed over saving over saved, across the queue and the config", () => {
  setSaveState("queue", "pending");
  assert.deepEqual({...saveIndicator}, {shown: "saving", visible: true});
  setSaveState("config", "failed");
  setSaveState("queue", "saved");
  assert.equal(saveIndicator.shown, "failed");
  setSaveState("config", "saving");
  assert.equal(saveIndicator.shown, "saving");
  setSaveState("config", "saved");
  assert.equal(saveIndicator.shown, "saved");
});

test("a task's name: its own, else its type's label in the page's language, else the type", () => {
  catalog.tasks = {Fight: loadTask("Fight")};
  initI18n(strings, "zh");
  const task = {id: "a", type: "Fight", name: "", enabled: true, params: {}};
  assert.equal(taskLabel(task), "理智作战");
  initI18n(strings, "en");
  assert.equal(taskLabel(task), "Combat");
  assert.equal(taskLabel({...task, name: "Day"}), "Day");
  assert.equal(taskLabel({...task, type: "Nope"}), "Nope");
  catalog.tasks = {};
  initI18n(strings, "zh");
});

test("the keystroke that opened a dialog does not press its button", () => {
  // Enter on a list of choices opens the dialog and would press its focused button in the same stroke.
  assert.equal(isOpeningKeystroke(0, 0), true);
  assert.equal(isOpeningKeystroke(0, DIALOG_KEY_GRACE_MS - 1), true);
  // A press by the keyboard after the dialog could be seen, and any click of the mouse, count.
  assert.equal(isOpeningKeystroke(0, DIALOG_KEY_GRACE_MS), false);
  assert.equal(isOpeningKeystroke(1, 0), false);
  assert.equal(isOpeningKeystroke(2, 10), false);
});
