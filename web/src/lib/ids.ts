// Unique element ids for labels, lists and ARIA references.

let uid = 0;

export function nextId(prefix = "id"): string {
  uid += 1;
  return `${prefix}-${uid}`;
}
