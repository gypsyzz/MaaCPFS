// A task's name in the list: its own name, else its type's label.

import {L} from "../lib/i18n.svelte";
import {taskSchema, type Task} from "./store.svelte";

export function taskLabel(task: Task): string {
  if (task.name) return task.name;
  const schema = taskSchema(task.type);
  return schema ? L(schema.label, task.type) : task.type;
}
