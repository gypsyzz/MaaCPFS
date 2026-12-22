// HTTP client for DESIGN section 8. Every non-GET request carries X-MAA-WebUI: 1, and Content-Type: application/json
// when it has a body. Errors become ApiError with the server's `error` and `field`. Paths are the profile's own
// (`/api/state`); under a prefix they get it (DESIGN 12.5), unless asked at the root (`root`: /api/session, the
// login). The user selector has no prefix: it asks at the root.
//
// A 401 with the code `login` (SPEC 7: the session has ended, or the password changed) sends the page to the login,
// which comes back to this address afterwards: here, for every request of the page and the selector.

import {t} from "./i18n.svelte";
import {isLoginAsked, loginHref} from "./login";
import {PREFIX, at} from "./prefix";

export const OWN_HEADER = "X-MAA-WebUI";

export class ApiError extends Error {
  status: number;
  field: string | null;
  body: any;

  constructor(status: number, message: string, field: string | null = null, body: any = null) {
    super(message);
    this.status = status;
    this.field = field;
    this.body = body;
  }
}

export interface RequestOptions {
  // The path as it is, without the profile's prefix.
  root?: boolean;
  // More headers (the local settings' token).
  headers?: Record<string, string>;
}

let leaving = false;

// The server asks for the password: to the login page, once (the requests still under way end as they would).
export function followLogin(status: number, body: unknown): boolean {
  if (!isLoginAsked(status, body)) return false;
  if (!leaving && typeof location !== "undefined") {
    leaving = true;
    location.replace(loginHref(location));
  }
  return true;
}

export async function request(method: string, path: string, body?: unknown, options: RequestOptions = {}): Promise<any> {
  const init: RequestInit & {headers: Record<string, string>} = {method, headers: {...options.headers}, cache: "no-store", credentials: "same-origin"};
  if (method !== "GET" && method !== "HEAD") init.headers[OWN_HEADER] = "1";
  if (body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
    // Lets a save started while the page is being closed finish (browsers cap keepalive bodies at 64 KiB).
    if (new TextEncoder().encode(init.body as string).length < 60000) init.keepalive = true;
  }
  let response: Response;
  try {
    response = await fetch(at(path, options.root ? "" : PREFIX), init);
  } catch {
    throw new ApiError(0, t("msg.network_error"));
  }
  const text = await response.text().catch(() => "");
  let data: any = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = null;
    }
  }
  if (!response.ok) {
    followLogin(response.status, data);
    const message = data && typeof data.error === "string" ? data.error : `HTTP ${response.status}`;
    throw new ApiError(response.status, message, data && typeof data.field === "string" ? data.field : null, data);
  }
  return data;
}

export const get = (path: string) => request("GET", path);
export const put = (path: string, body: unknown) => request("PUT", path, body);
export const post = (path: string, body?: unknown) => request("POST", path, body);

// Error text for the user: the server's message, prefixed with the field path when there is one.
export function errorText(error: unknown): string {
  if (!(error instanceof ApiError)) return String((error && (error as Error).message) || error);
  return error.field && !error.message.includes(error.field) ? `${error.message} (${error.field})` : error.message;
}
