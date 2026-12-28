// The log: one EventSource on /api/log/stream for the whole page. Reconnects with backoff and resumes after the last
// seen `seq`, so nothing is lost or shown twice. A new `boot` (server restarted, seq starts again at 1) clears the log
// and takes it from the beginning. The panels that show it (components/LogPanel.svelte) register as views.

import {at} from "./prefix";

export const MAX_LINES = 3000;

// The server sends a `ping` every 15 s: a stream silent for longer than this is dead, though no error came.
export const SILENT_MS = 40000;

export interface LogLine {
  seq: number;
  ts?: string;
  level?: string;
  text?: string;
}

export interface LogViewLike {
  push(line: LogLine): void;
  reset(): void;
}

type Handler = ((data?: any) => void) | null;

function parse(text: string): any {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

export class LogStore {
  onState: Handler;
  lines: LogLine[] = [];
  lastSeq = 0;
  boot: string | null = null;
  views = new Set<LogViewLike>();
  source: EventSource | null = null;
  retryMs = 1000;
  retryTimer: ReturnType<typeof setTimeout> | undefined;
  connected = false;
  heardAt = 0;
  statusListeners = new Set<(connected: boolean) => void>();
  // The other events of the stream (DESIGN 8), each set by the page.
  onEnabled: Handler = null;
  onDepot: Handler = null;
  onStages: Handler = null;
  onQueue: Handler = null;
  onPermits: Handler = null;
  onToolbox: Handler = null;
  onSetupHint: Handler = null;
  onPower: Handler = null;
  onTimerSoon: ((notice: any) => void) | null = null;
  onDeviceWarning: ((warning: any) => void) | null = null;
  onWebui: Handler = null;
  onVersions: Handler = null;

  constructor(onState: Handler = null) {
    this.onState = onState;
  }

  connect() {
    clearTimeout(this.retryTimer);
    if (this.source) this.source.close();
    const params = new URLSearchParams({after: String(this.lastSeq)});
    if (this.boot) params.set("boot", this.boot);
    const source = new EventSource(at(`/api/log/stream?${params}`));
    this.source = source;
    this.heardAt = Date.now();
    source.addEventListener("ping", () => this.heard());
    source.addEventListener("hello", (event) => {
      this.heard();
      this.hello(parse((event as MessageEvent).data));
    });
    source.addEventListener("line", (event) => {
      this.heard();
      this.retryMs = 1000;
      this.add(parse((event as MessageEvent).data));
    });
    source.addEventListener("state", (event) => {
      this.heard();
      this.setConnected(true);
      this.retryMs = 1000;
      const run = parse((event as MessageEvent).data);
      if (run && this.onState) this.onState(run);
    });
    // The timer switch changed (DESIGN 12.4), here or from the user selector.
    source.addEventListener("enabled", () => this.onEnabled && this.onEnabled());
    // The depot stock changed (DESIGN 9.4): a scan has completed or a battle has dropped something.
    source.addEventListener("depot", () => this.onDepot && this.onDepot());
    // The stage table's drops have arrived (DESIGN 6.4).
    source.addEventListener("stages", () => this.onStages && this.onStages());
    // The list has changed on the server: another page saved it, or the server moved a base plan on (DESIGN 9.6, 7.4).
    source.addEventListener("queue", () => this.onQueue && this.onQueue());
    // A Recruit task has read the recruitment permits (DESIGN 9.7): the new number and when.
    source.addEventListener("permits", (event) => this.onPermits && this.onPermits(parse((event as MessageEvent).data)));
    // 识别 has a new result: 公招识别, 干员识别 or 仓库识别.
    source.addEventListener("toolbox", () => this.onToolbox && this.onToolbox());
    // The first-visit hint has ended: a device has answered, or it was dismissed on another page (DESIGN 11).
    source.addEventListener("setup_hint", () => this.onSetupHint && this.onSetupHint());
    // 睡眠 or 关机 is about to follow a list, or no longer.
    source.addEventListener("power", () => this.onPower && this.onPower());
    // A timer starts in a few minutes (`timers.notify`): its number, time and the minutes.
    source.addEventListener("timer_soon", (event) => this.onTimerSoon && this.onTimerSoon(parse((event as MessageEvent).data)));
    // A run has found settings of the game that MaaCore cannot work with.
    source.addEventListener("device_warning", (event) => this.onDeviceWarning && this.onDeviceWarning(parse((event as MessageEvent).data)));
    // The label of the top row may have changed: a new release, a failed automatic MAA update (DESIGN 13, 10).
    source.addEventListener("webui", () => this.onWebui && this.onWebui());
    // The MAA installation has changed (an update here or for another profile): versions to load again (DESIGN 10).
    source.addEventListener("versions", () => this.onVersions && this.onVersions());
    source.addEventListener("open", () => this.setConnected(true));
    source.addEventListener("error", () => {
      // Reconnect ourselves (with backoff and `after`) instead of relying on the browser's fixed retry.
      if (this.source !== source) return;
      source.close();
      this.source = null;
      this.setConnected(false);
      this.retryTimer = setTimeout(() => this.connect(), this.retryMs);
      this.retryMs = Math.min(this.retryMs * 2, 30000);
    });
  }

  heard() {
    this.heardAt = Date.now();
  }

  // Asked every few seconds and when the page is shown again: a silent stream is taken as lost and opened anew, which
  // brings the lines and the state missed.
  check(now = Date.now()) {
    if (!this.source || now - this.heardAt <= SILENT_MS) return;
    this.setConnected(false);
    this.connect();
  }

  setConnected(value: boolean) {
    if (this.connected === value) return;
    this.connected = value;
    for (const listener of this.statusListeners) listener(value);
  }

  hello(info: any) {
    if (!info || typeof info.boot !== "string") return;
    if (this.boot && info.boot !== this.boot) {
      // Another server process: its seq started again at 1, and the stream (asked with our old boot) sends the log
      // from the beginning.
      this.lines = [];
      this.lastSeq = 0;
      for (const view of this.views) view.reset();
    }
    this.boot = info.boot;
  }

  add(line: any) {
    if (!line || typeof line.seq !== "number" || line.seq <= this.lastSeq) return;
    this.lastSeq = line.seq;
    this.lines.push(line);
    if (this.lines.length > MAX_LINES) this.lines.splice(0, this.lines.length - MAX_LINES);
    for (const view of this.views) view.push(line);
  }
}

// "2026-12-15T07:03:09+08:00" -> "07:03:09" (the server's local time, as in maa's own log).
export function timeOf(ts: unknown): string {
  const match = typeof ts === "string" ? ts.match(/T(\d{2}:\d{2}:\d{2})/) : null;
  return match ? match[1] : "";
}

// "2026-12-28T04:02:00+08:00" -> "2026-12-28 04:02 UTC+8": a timer's start as the program's computer has it, with that
// clock's zone. The timers go by that clock, and the page may be open in another zone. A no-break space keeps the zone
// on the line of its time.
export function zonedTime(ts: unknown): string {
  const match = typeof ts === "string" ? ts.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})(?::\d{2}(?:\.\d+)?)?(Z|[+-]\d{2}:\d{2})$/) : null;
  if (!match) return typeof ts === "string" ? ts : "";
  const [, date, time, zone] = match;
  const [hours, minutes] = zone === "Z" ? ["+00", "00"] : zone.split(":");
  const whole = `${hours[0]}${Number(hours.slice(1))}`;
  return `${date} ${time}\u00a0UTC${minutes === "00" ? whole : `${whole}:${minutes}`}`;
}

export function levelOf(line: LogLine): "info" | "warn" | "error" | "debug" {
  return line.level === "warn" || line.level === "error" || line.level === "debug" ? line.level : "info";
}
