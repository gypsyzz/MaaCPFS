// Five views switched in place; each has its own URL through the History API (DESIGN 11). The URLs carry the
// profile's prefix (/second/farm, DESIGN 12.5). The rules, without the DOM; the tabs are in components/App.svelte.

import {within} from "./prefix";

export type View = "farm" | "battle" | "niuza" | "toolbox" | "settings";

// `/` shows 一键长草 too.
export const VIEW_PATHS: Record<View, string> = {farm: "/farm", battle: "/battle", niuza: "/niuza", toolbox: "/toolbox", settings: "/settings"};
export const VIEWS = Object.keys(VIEW_PATHS) as View[];

export function isView(value: unknown): value is View {
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(VIEW_PATHS, value);
}

// Views that show the side column (log and screenshot panel); 设置 does not.
export function hasSideColumn(view: unknown): boolean {
  return isView(view) && view !== "settings";
}

export function viewOfPath(pathname: string, prefix = ""): View {
  const path = within(pathname, prefix).replace(/\/+$/, "") || "/";
  return VIEWS.find((view) => VIEW_PATHS[view] === path) || "farm";
}

// The address of a view, as the browser shows it.
export function viewHref(view: View, prefix = ""): string {
  return prefix + VIEW_PATHS[view];
}
