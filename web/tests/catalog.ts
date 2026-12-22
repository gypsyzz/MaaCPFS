// The catalog the tests use: the server's own (crates/maacpfs/catalog: task schemas, 牛杂 entries, UI strings), which
// it serves through GET /api/catalog; the page has none built in.

import en from "../../crates/maacpfs/catalog/i18n/en.json";
import zh from "../../crates/maacpfs/catalog/i18n/zh.json";
import minigamesFile from "../../crates/maacpfs/catalog/minigames.json";

const TASKS = import.meta.glob("../../crates/maacpfs/catalog/tasks/*.json", {eager: true, import: "default"}) as Record<string, any>;

export const strings: {zh: Record<string, string>; en: Record<string, string>} = {zh, en};

// A fresh copy each time, as reading the file was.
export function loadTask(name: string): any {
  const schema = TASKS[`../../crates/maacpfs/catalog/tasks/${name}.json`];
  if (schema === undefined) throw new Error(`no task schema ${name} in the fixture`);
  return structuredClone(schema);
}

export const order: string[] = loadTask("_order");
export const minigames: any = structuredClone(minigamesFile);
