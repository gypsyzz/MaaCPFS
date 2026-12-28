// What the page has been told of each 作业, by its id: the server's summary, or null when the server has no file for it
// (the row then says that it is missing). The three entries of 自动战斗 share it, for the page's life, so a rebuilt entry
// shows them again. `stamp` counts every change, for the rows and for what asks the server.

const known = new Map<number, any>();
let stamp = $state(0);

export const summaries = {
  get stamp(): number {
    return stamp;
  },

  of(id: number): any {
    return known.get(id);
  },

  // Those of `ids` that the server has not been asked for yet.
  unknown(ids: number[]): number[] {
    return ids.filter((id) => !known.has(id));
  },

  // The server's answer for `ids`: its summaries, null for an id it names none for.
  take(ids: number[], items: Record<string, any> | null | undefined) {
    for (const id of ids) known.set(id, items ? (items[String(id)] ?? null) : null);
    stamp += 1;
  },

  // Summaries that came with another answer (a 作业 that was just loaded).
  put(items: Record<string, any> | null | undefined) {
    for (const [id, summary] of Object.entries(items || {})) known.set(Number(id), summary);
    stamp += 1;
  },

  // A start fetches again the files the server had lost: what was missing is asked for again, and is no longer shown
  // as missing until the page is loaded anew. True when there was any.
  forgetMissing(): boolean {
    let any = false;
    for (const [id, summary] of known) {
      if (summary === null) {
        known.delete(id);
        any = true;
      }
    }
    if (any) stamp += 1;
    return any;
  },

  // For the tests.
  clear() {
    known.clear();
    stamp += 1;
  },
};
