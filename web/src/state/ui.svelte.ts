// Toasts, modal dialogs (native <dialog>, drawn by components/Dialogs.svelte) and the saved / failed indicator of the
// top bar. Plain state: no DOM here, so the stores that use it also run in the tests.

import type {Component} from "svelte";

// Toasts ------------------------------------------------------------------------------------------------------

export type Level = "info" | "warn" | "error";

export interface ToastItem {
  id: number;
  level: Level;
  // A text, or a title and lines (an import's warnings).
  message: string | string[];
}

export const toasts: ToastItem[] = $state([]);
let toastId = 0;

export function dismissToast(id: number) {
  const index = toasts.findIndex((item) => item.id === id);
  if (index >= 0) toasts.splice(index, 1);
}

export function toast(message: string | string[], level: Level = "info", timeout?: number) {
  toastId += 1;
  const id = toastId;
  toasts.push({id, level, message});
  const ms = timeout ?? (level === "error" ? 9000 : level === "warn" ? 7000 : 3500);
  if (ms > 0) setTimeout(() => dismissToast(id), ms);
  while (toasts.length > 5) toasts.shift();
}

// Dialogs ------------------------------------------------------------------------------------------------------

export interface DialogButton {
  key: string;
  value?: unknown;
  primary?: boolean;
  danger?: boolean;
  // May be async; returning false keeps the dialog open (e.g. to show an error inside it), anything else but
  // undefined is the dialog's result.
  action?: () => unknown;
  // The button that has the focus when the dialog opens (else an element of the body with `autofocus`).
  focus?: boolean;
}

export interface DialogSpec {
  id: number;
  title?: string;
  titleKey?: string;
  // The body: a plain message, or a component that gets `props` and `close(value)`.
  message?: string;
  body?: Component<any>;
  props?: Record<string, unknown>;
  buttons: DialogButton[];
  wide?: boolean;
  resolve: (value: unknown) => void;
}

export const dialogs: DialogSpec[] = $state([]);
let dialogId = 0;

export function openDialog(spec: Omit<DialogSpec, "id" | "resolve" | "buttons"> & {buttons?: DialogButton[]}): Promise<any> {
  return new Promise((resolve) => {
    dialogId += 1;
    const id = dialogId;
    dialogs.push({...spec, id, buttons: spec.buttons || [{key: "btn.confirm", value: true, primary: true}], resolve});
  });
}

// How long after a dialog has opened a press of one of its buttons by the keyboard does not count yet.
export const DIALOG_KEY_GRACE_MS = 250;

// Whether a click on a dialog's button is the keystroke that opened the dialog: Enter on a list of choices changes the
// choice at once, the dialog opens with the focus on its button, and the same keystroke then presses that button, so
// that the dialog was gone before it could be read. `detail` is the click event's (0 for one made by the keyboard).
export function isOpeningKeystroke(detail: number, sinceOpenedMs: number): boolean {
  return detail === 0 && sinceOpenedMs < DIALOG_KEY_GRACE_MS;
}

// Called by the dialog once it has closed.
export function dialogClosed(id: number, result: unknown) {
  const index = dialogs.findIndex((item) => item.id === id);
  if (index < 0) return;
  const [spec] = dialogs.splice(index, 1);
  spec.resolve(result);
}

// `safe`: which button is the safe default. "ok" (the default): the confirming button is the prominent one. "cancel":
// 取消 is, and has the focus when the dialog opens, so Enter and Escape both cancel; the confirming button is plain.
export async function confirmDialog({title, titleKey, message, okKey = "btn.confirm", danger = false, safe = "ok"}: {title?: string; titleKey?: string; message: string; okKey?: string; danger?: boolean; safe?: "ok" | "cancel"}): Promise<boolean> {
  const cancelFirst = safe === "cancel";
  const buttons: DialogButton[] = [
    {key: "btn.cancel", value: false, primary: cancelFirst, focus: cancelFirst},
    {key: okKey, value: true, primary: !cancelFirst && !danger, danger},
  ];
  const value = await openDialog({title, titleKey, message, buttons});
  return value === true;
}

// Saved / failed indicator in the top bar --------------------------------------------------------------------------

export type SaveState = "pending" | "saving" | "saved" | "failed";

export const saveIndicator = $state({shown: "saved" as "saving" | "saved" | "failed", visible: false});
const saving = new Map<string, SaveState>();
let saveTimer: ReturnType<typeof setTimeout> | undefined;

// Per document (queue / config).
export function setSaveState(doc: string, state: SaveState) {
  saving.set(doc, state);
  const states = [...saving.values()];
  const shown = states.includes("failed") ? "failed" : states.includes("saving") || states.includes("pending") ? "saving" : "saved";
  saveIndicator.shown = shown;
  saveIndicator.visible = true;
  clearTimeout(saveTimer);
  if (shown === "saved") saveTimer = setTimeout(() => (saveIndicator.visible = false), 2500);
}

// What is typed into pasteDialog, and what is wrong with it.
export interface Pasted {
  text: string;
  error: string;
}

export function pasted(): Pasted {
  const typed: Pasted = $state({text: "", error: ""});
  return typed;
}
