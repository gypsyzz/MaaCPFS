// The page's copy of the queue against a change the server made to it by itself: the next base plan after a base shift
// (DESIGN 9.6), an Infrast task's plan_index; 使用源石 (`stone`) back to 0 once a run has taken it; and the goals of
// 干员培养 (`plans`) that a run has reached. Each changes the queue's rev. The page keeps `base`, the server's tasks at its
// rev, so it can tell such a change from its own unsaved edits.

import {clone, deletePath, getPath, hasPath, isObject, jsonEqual} from "./paths";

const KEYS = ["plan_index", "stone", "plans"];

export interface ServerChange {
  id: string;
  key: string;
  value: unknown;
}

function without(task) {
  if (!isObject(task.params) || !KEYS.some((key) => hasPath(task.params, key))) return task;
  const params = {...task.params};
  for (const key of KEYS) delete params[key];
  return {...task, params};
}

function same(left, right, key: string) {
  return hasPath(left, `params.${key}`) === hasPath(right, `params.${key}`) && jsonEqual(getPath(left, `params.${key}`), getPath(right, `params.${key}`));
}

// What to change in `local` (the page's tasks: base plus unsaved edits) when `server` differs from `base` only in those
// params: the server's value (undefined: none) for each one the page has not changed itself; the page's own edits win.
// null when the server changed anything else: a real conflict.
export function serverChanges(base, local, server): ServerChange[] | null {
  if (!Array.isArray(base) || !Array.isArray(server) || base.length !== server.length) return null;
  const changes: ServerChange[] = [];
  for (let index = 0; index < base.length; index++) {
    const before = base[index];
    const after = server[index];
    if (!isObject(before) || !isObject(after) || before.id !== after.id || !jsonEqual(without(before), without(after))) return null;
    const mine = (Array.isArray(local) ? local : []).find((task) => isObject(task) && task.id === after.id);
    for (const key of KEYS) {
      if (!same(before, after, key) && mine && same(mine, before, key)) changes.push({id: after.id, key, value: getPath(after, `params.${key}`)});
    }
  }
  return changes;
}

// Make the changes in place, so the objects the views hold stay the page's tasks.
export function applyChanges(tasks, changes: ServerChange[]) {
  for (const {id, key, value} of changes) {
    const task = tasks.find((item) => isObject(item) && item.id === id);
    if (!task) continue;
    if (!isObject(task.params)) task.params = {};
    if (value === undefined) deletePath(task.params, key);
    else task.params[key] = clone(value);
  }
}
