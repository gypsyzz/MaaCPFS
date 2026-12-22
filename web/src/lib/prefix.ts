// Where this profile's page is served (DESIGN 12.5): under /<slug>. Every URL the front end builds goes through `at`:
// the API, the event stream, the screenshot, the tabs.

// The server puts the prefix into the page (data-prefix); anything else than /<slug> counts as none.
const PREFIX_RE = /^\/[a-z0-9][a-z0-9_-]{0,31}$/;

export function cleanPrefix(value: unknown): string {
  return typeof value === "string" && PREFIX_RE.test(value) ? value : "";
}

export const PREFIX = typeof document === "undefined" || !document.body ? "" : cleanPrefix(document.body.dataset.prefix);

// 多用户模式 (data-multi): off, there is one user, and the page shows no name and no way back to the user selector.
export const MULTI = typeof document === "undefined" || !document.body ? true : document.body.dataset.multi !== "false";

// An absolute path of this profile (`/api/state`, `/farm`) as the browser has to ask for it.
export function at(path: string, prefix = PREFIX): string {
  return prefix + path;
}

// The path inside this profile (`/farm`) of a path the browser shows (`/second/farm`).
export function within(pathname: string, prefix = PREFIX): string {
  if (!prefix) return pathname;
  if (pathname === prefix) return "/";
  return pathname.startsWith(`${prefix}/`) ? pathname.slice(prefix.length) : pathname;
}

// localStorage key of a setting that belongs to one profile. Every profile has the same origin, and so the same
// storage: the key carries the slug. Without a prefix it is the plain name.
export function storageKey(name: string, prefix = PREFIX): string {
  return prefix ? `${name}@${prefix.slice(1)}` : name;
}
