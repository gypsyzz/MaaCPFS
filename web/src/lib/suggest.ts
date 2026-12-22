// The rows of a suggestion list (the ARIA combobox of the Fight stage field, DESIGN 6.4, and of the operator search,
// 6.5): which rows a typed text shows. The list itself is components/Suggest.svelte.

export interface SuggestRow {
  value: string;
  text?: string;
  end?: string;
  endTitle?: string;
  keys?: string[];
  [extra: string]: any;
}

// Rows whose value, text or `keys` (other names, not shown) contain `query` (any case); all of them for an empty
// query. The muted text at the end of a row (a stage's stock, an operator's class) is not looked at.
export function matchRows<T extends SuggestRow>(rows: T[], query: unknown): T[] {
  const needle = String(query || "").trim().toLowerCase();
  if (!needle) return rows;
  const has = (text: unknown) => typeof text === "string" && text.toLowerCase().includes(needle);
  return rows.filter((row) => has(row.value) || has(row.text) || (row.keys || []).some(has));
}
