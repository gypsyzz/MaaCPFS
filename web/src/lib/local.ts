// The local settings at /local/ (SPEC 4.3, 6), without the DOM: the token the app puts into the address, the
// addresses other devices open the page at, what a field shows and what a change of it sends (PUT
// /local/api/settings, where null takes a key away: its default), and the wait through a restart of the server.

export const TOKEN_KEY = "maacpfs.local-token";
const TOKEN_RE = /^[0-9a-fA-F]{64}$/;

export interface Where {
  pathname: string;
  search: string;
  hash: string;
}

export interface TokenStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

// `#token=<64 hex>`, as the app opens the page; anything else is no token.
export function tokenFromHash(hash: string): string | null {
  const token = new URLSearchParams(String(hash || "").replace(/^#/, "")).get("token");
  return token && TOKEN_RE.test(token) ? token : null;
}

// The address without the token in its fragment (anything else there kept).
export function addressWithoutToken(where: Where): string {
  const params = new URLSearchParams(where.hash.replace(/^#/, ""));
  params.delete("token");
  const rest = params.toString();
  return where.pathname + where.search + (rest ? `#${rest}` : "");
}

// The token of this tab: from the fragment (kept in `storage`, the tab's own, and taken out of the address at once with
// `replace`), else the one kept before (a reload); null when there is none.
export function takeToken(where: Where, storage: TokenStorage, replace: (address: string) => void): string | null {
  const given = tokenFromHash(where.hash);
  if (/(^#|&)token=/.test(where.hash)) replace(addressWithoutToken(where));
  if (given) {
    try {
      storage.setItem(TOKEN_KEY, given);
    } catch {
      // Without storage the token lasts as long as the page.
    }
    return given;
  }
  let kept: string | null = null;
  try {
    kept = storage.getItem(TOKEN_KEY);
  } catch {
    kept = null;
  }
  return kept && TOKEN_RE.test(kept) ? kept : null;
}

// Remote access ------------------------------------------------------------------------------------------------------

export const REMOTE_HOST = "0.0.0.0";
export const LOCAL_HOST = "127.0.0.1";

export function isLoopbackHost(host: unknown): boolean {
  if (typeof host !== "string") return false;
  const name = host.replace(/^\[|\]$/g, "").toLowerCase();
  return name === "localhost" || name === "::1" || /^127\.\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(name);
}

// The switch 让其他设备打开此页面: on while `host` is not this machine's own (0.0.0.0, or an address set by `maacpfs
// config`). Without a host the server listens on 127.0.0.1.
export function remoteOn(settings: any): boolean {
  const host = settings && typeof settings.host === "string" && settings.host ? settings.host : LOCAL_HOST;
  return !isLoopbackHost(host);
}

export function pageUrl(address: string, port: number): string {
  return `http://${address.includes(":") ? `[${address}]` : address}:${port}/`;
}

// The addresses another device opens: every LAN address of this machine when the server listens on all of them, else
// the one it listens on.
export function remoteUrls(settings: any, addresses: unknown, port: number): string[] {
  if (!remoteOn(settings)) return [];
  const host = String(settings.host);
  const all = host === REMOTE_HOST || host === "::" || host === "[::]";
  const list = all ? (Array.isArray(addresses) ? addresses : []) : [host.replace(/^\[|\]$/g, "")];
  return list.filter((address) => typeof address === "string" && address !== "").map((address) => pageUrl(address, port));
}

// Fields --------------------------------------------------------------------------------------------------------------

export const PORT_MIN = 1024;
export const PORT_MAX = 65535;
export const PASSWORD_MIN = 4;
export const PASSWORD_MAX = 256;

// The port typed, or null when it is not a whole number from 1024 to 65535.
export function portValue(text: string): number | null {
  if (!/^\s*\d{1,5}\s*$/.test(text)) return null;
  const port = Number(text);
  return port >= PORT_MIN && port <= PORT_MAX ? port : null;
}

// A program, a name or an address: null (the default) when empty.
export function optionalText(text: string): string | null {
  const value = text.trim();
  return value === "" ? null : value;
}

// A list as one text: one item per line.
export function listText(value: unknown): string {
  return Array.isArray(value) ? value.filter((item) => typeof item === "string").join("\n") : "";
}

// A list typed one item per line (spaces and commas also part them): null (the default) when empty.
export function listValue(text: string): string[] | null {
  const items = text.split(/[\s,]+/).filter(Boolean);
  return items.length ? items : null;
}

// What is wrong with a new password typed twice: "" (nothing), "length" (4 to 256 characters) or "mismatch".
export function passwordProblem(first: string, second: string): "" | "length" | "mismatch" {
  const length = [...first].length;
  if (length < PASSWORD_MIN || length > PASSWORD_MAX) return "length";
  return first === second ? "" : "mismatch";
}

// A Docker container name as the server takes it: 2 to 128 letters, digits, `_`, `.` and `-`, the first a letter or a
// digit. Empty (none) is fine too.
export function containerNameUsable(text: string): boolean {
  const name = text.trim();
  return name === "" || /^[A-Za-z0-9][A-Za-z0-9_.-]{1,127}$/.test(name);
}

// `containers` (profile -> Docker container name) from one field per profile: empty fields are left out, entries of
// profiles without a field (removed ones) kept as they are; nothing left is null (none).
export function containersValue(fields: Record<string, string>, before: unknown): Record<string, string> | null {
  const result: Record<string, string> = {};
  if (before && typeof before === "object" && !Array.isArray(before)) {
    for (const [slug, name] of Object.entries(before)) if (!(slug in fields) && typeof name === "string") result[slug] = name;
  }
  for (const [slug, name] of Object.entries(fields)) {
    const value = name.trim();
    if (value) result[slug] = value;
  }
  return Object.keys(result).length ? result : null;
}

// The settings after a change was taken: the server's answer holds only what server.json has, so the values shown
// before stay for the keys it lacks, and a key sent as null is gone (its default is shown).
export function nextSettings(previous: Record<string, unknown>, sent: Record<string, unknown>, stored: unknown): Record<string, unknown> {
  const next: Record<string, unknown> = {...previous, ...(stored && typeof stored === "object" ? (stored as Record<string, unknown>) : {})};
  for (const [key, value] of Object.entries(sent)) {
    if (value === null) delete next[key];
    else if (!(stored && typeof stored === "object" && key in (stored as object))) next[key] = value;
  }
  return next;
}

// Restart --------------------------------------------------------------------------------------------------------------

export interface WaitOptions {
  sleep: (ms: number) => Promise<unknown>;
  now: () => number;
  // Until the server has gone: it may also come back between two asks, so after this long an answer counts.
  downWithin?: number;
  // How long to wait in all.
  upWithin?: number;
  every?: number;
}

// After POST /local/api/restart: true once the server answers `ask` again, false when it has not within `upWithin`.
// First it has to go away (it still answers while it ends its runs and requests).
export async function waitForRestart(ask: () => Promise<unknown>, {sleep, now, downWithin = 4000, upWithin = 30000, every = 500}: WaitOptions): Promise<boolean> {
  const start = now();
  let down = false;
  while (now() - start < upWithin) {
    let answered = true;
    try {
      await ask();
    } catch {
      answered = false;
    }
    if (!answered) down = true;
    else if (down || now() - start >= downWithin) return true;
    await sleep(every);
  }
  return false;
}
