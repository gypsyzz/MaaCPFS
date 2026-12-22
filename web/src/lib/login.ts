// The password of the remote page (SPEC 7), without the DOM: where the page goes when the server asks for a login,
// where the login page goes afterwards, what it says when the password is refused, and when 退出登录 is shown.

export interface Where {
  pathname: string;
  search: string;
}

// Without a session every API request gets 401 with the code `login` (the page itself got a 302 to /login).
export function isLoginAsked(status: number, body: any): boolean {
  return status === 401 && Boolean(body) && typeof body === "object" && body.code === "login";
}

// The login page, coming back to `where` (its path and query) afterwards.
export function loginHref(where: Where): string {
  return `/login?next=${encodeURIComponent(where.pathname + where.search)}`;
}

// Where the login page goes after a login: a path of this server, `/` for anything else (the server has checked it
// already; this is the page's own guard).
export function safeNext(next: unknown): string {
  if (typeof next !== "string" || !next.startsWith("/") || next.startsWith("//") || next.includes("\\") || next.startsWith("/login") || next.length > 512) return "/";
  return /[\u0000-\u001f\u007f]/.test(next) ? "/" : next;
}

// The line under the password field after a refused login: the page's own words for a wrong password, too many
// attempts (in whole minutes, at least one) and no answer at all; else the server's message.
export function loginErrorText(error: any, t: (key: string, vars?: Record<string, unknown>) => string): string {
  const status = error && typeof error.status === "number" ? error.status : -1;
  const body = (error && error.body) || {};
  if (status === 0) return t("msg.network_error");
  if (status === 429 || body.code === "too_many") {
    const seconds = Number(body.retry_in);
    return t("login.too_many", {minutes: Math.max(1, Math.ceil((Number.isFinite(seconds) ? seconds : 60) / 60))});
  }
  if (status === 401 || body.code === "wrong_password") return t("login.wrong");
  return String((error && error.message) || error);
}

// 退出登录 is shown to a browser that had to log in: a password is set and this is not the server's own machine.
export function logoutShown(session: any): boolean {
  return Boolean(session) && session.password === true && session.local !== true;
}
