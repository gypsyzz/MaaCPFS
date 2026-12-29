// What the page offers for the device (DESIGN 9.2, 9.5, 11): the texts of the connection rows that depend on the preset, the choices
// of 完成后 and those of 设置 → 容器. Kept apart from the views so that the tests can check them without a browser.

export const POST_ACTIONS = ["none", "back_home", "exit_game", "exit_container"];

// Waydroid's address may stay empty: the server then looks it up (`waydroid status`). One that is filled in is used as it is.
export function addressPlaceholderKey(preset) {
  if (preset === "PlayCover") return "settings.connection.address_placeholder_playcover";
  return preset === "Waydroid" ? "settings.connection.address_placeholder_waydroid" : "settings.connection.address_placeholder";
}

// Whether the page is open on the computer the server runs on. Programs and folders are settable only there; the server
// refuses them from elsewhere (SPEC 4.3), this only greys the fields.
export function onThisMachine(hostname: string) {
  return hostname === "localhost" || hostname === "[::1]" || /^127(\.\d+){3}$/.test(hostname);
}

// What the page says of the PC client when MaaCPFS runs without administrator rights: null when it has them or needs none
// (the server's capabilities.elevation). From another device nobody can answer Windows' question for them.
export function adminNoteKey(elevation: string | null, owner: boolean) {
  if (elevation !== "can" && elevation !== "cannot") return null;
  if (!owner) return "settings.window.admin_elsewhere";
  return elevation === "can" ? "settings.window.need_admin" : "settings.window.admin_by_hand";
}

// The top bar's mark that MaaCPFS runs as administrator, as the title of MAA's window has it. Only for the rights it has: without
// them nothing is marked, and the PC client's rows say what is missing. The app's window says it in its title bar when the
// server is the app's own (`ADMIN_IN_TITLE`), so the page leaves it out there.
export function adminTagShown(elevation: string | null, inTitle: boolean) {
  return elevation === "has" && !inTitle;
}

// The preset's help line.
export function presetHelpKey(preset: string, system = "linux") {
  if (preset === "PC") return "settings.connection.preset_help_pc";
  if (preset === "PlayCover") return "settings.connection.preset_help_playcover";
  if (system === "windows") return "settings.connection.preset_help_windows";
  if (system === "macos") return "settings.connection.preset_help_macos";
  return preset === "Waydroid" ? "settings.connection.preset_help_waydroid" : "settings.connection.preset_help";
}

// The presets per system (SPEC 5.1), the recommended first: Waydroid on Linux, the game's Windows client (PC) on Windows,
// the iOS game under PlayCover on a Mac; a stored one stays.
export function presetChoices(system, current) {
  const list = system === "windows" ? ["ADB", "PC"] : system === "macos" ? ["PlayCover", "ADB"] : ["ADB", "Waydroid"];
  return current && !list.includes(current) ? [...list, current] : list;
}

// MaaCore's methods for the game's window, the ones that work first (the server's emulator::*_METHODS).
export const WINDOW_METHODS = {screencap: [2, 16, 32, 8], mouse: [1024, 64, 1, 256], keyboard: [2, 4, 1]};

// How MaaCore takes PlayCover's picture (the server's playcover::SCREENCAPS), the one that needs no permission first.
export const PLAYCOVER_SCREENCAPS = ["MacBGR", "MacSCK", "Compatible"];

// The line under 系统屏幕捕捉 while macOS does not let MaaCPFS record the screen: null when it may, or need not. macOS asks
// on the Mac itself only.
export function recordingNoteKey(allowed: boolean | null, screencap: string, owner: boolean) {
  if (allowed !== false || screencap !== "MacSCK") return null;
  return owner ? "settings.playcover.not_allowed" : "settings.playcover.not_allowed_elsewhere";
}

// Whether 设置 → 启动设置 is there: for an emulator of this computer, on Windows and on a Mac (SPEC 5.3), and for the game's
// Windows client, on Windows.
export function hasStartupSection(system: string, preset: string) {
  return system === "windows" || (system === "macos" && preset !== "PC" && preset !== "PlayCover");
}

// Whether 设置 → 容器 is there (DESIGN 9.2): with a container in effect, or docker to choose one; on Linux only (the user's
// choice, 2026-12-23: elsewhere an emulator, the PC client or PlayCover is the device).
export function hasContainerSection(system: string, container: unknown, available: boolean) {
  return system !== "windows" && system !== "macos" && Boolean(container || available);
}

// 完成后: 退出 容器 only when there is something to stop, a configured container (`container`, from /api/state) or the
// preset Waydroid; 返回主屏幕 only for Android. A stored value stays in the list, so the select shows what is saved.
export function postActions(current, preset, container) {
  const fits = (value: string) => {
    if (value === "exit_container") return Boolean(container) || preset === "Waydroid";
    if (value === "back_home") return preset !== "PC" && preset !== "PlayCover";
    return true;
  };
  return POST_ACTIONS.filter((value) => fits(value) || current === value);
}

// 设置 → 容器 (DESIGN 9.2): why docker could not be asked (GET /api/containers `problem`), each with its line under the select.
export const CONTAINER_PROBLEMS = ["missing", "denied", "daemon", "failed"];

function problemOf(answer) {
  return answer && CONTAINER_PROBLEMS.includes(answer.problem) ? answer.problem : null;
}

// The container select: 无, each Android container docker found (`name · address`), then the one in effect when it was
// not found, marked so (unmarked when docker could not be asked: nothing was looked for then). `answer`: GET
// /api/containers, null until it has arrived; `stored`: config container.name, null for the server's default, which
// only the answer names. `selected` is the one in effect; `known` whether that is known yet; `problem` the key of the
// line under the select, or null.
export function containerChoices(answer, stored, t): {options: {value: string; label: string}[]; selected: string; known: boolean; problem: string | null} {
  const listed = answer && Array.isArray(answer.containers) ? answer.containers.filter((item) => item && typeof item.name === "string" && item.name) : [];
  const known = typeof stored === "string" || Boolean(answer && typeof answer.current === "string");
  const selected = typeof stored === "string" ? stored : known ? answer.current : "";
  const options = [{value: "", label: t("settings.container.none")}];
  for (const item of listed) options.push({value: item.name, label: item.address ? `${item.name} · ${item.address}` : item.name});
  if (selected && !listed.some((item) => item.name === selected)) options.push({value: selected, label: answer && !problemOf(answer) ? `${selected}${t("settings.container.not_found")}` : selected});
  const problem = problemOf(answer) ? `settings.container.problem.${answer.problem}` : null;
  return {options, selected, known, problem};
}

// MaaCore's connection configs offered per system, as MAA's GUIs offer them (SPEC 5.2); "" lets the server choose by the
// preset. A stored value that is not in the list stays offered, so the select shows what is saved.
export const CONNECTION_CONFIGS = {
  windows: ["General", "BlueStacks", "MuMuEmulator12", "MuMuArm", "LDPlayer", "Androws", "AVD", "Nox", "XYAZ", "WSA", "Compatible", "SecondResolution", "GeneralWithoutScreencapErr", "ARPS"],
  macos: ["CompatMac", "Compatible", "ARPS"],
  linux: ["General", "CompatPOSIXShell", "Waydroid", "ARPS"],
};

export function connectionConfigs(system, current) {
  const list = CONNECTION_CONFIGS[system] || CONNECTION_CONFIGS.linux;
  return current && !list.includes(current) ? [...list, current] : list;
}

// MAA's GUI has names for these; the others show MaaCore's own.
const NAMED_CONFIGS = ["ARPS", "General", "BlueStacks", "MuMuEmulator12", "MuMuArm", "LDPlayer", "Androws", "AVD", "Nox", "XYAZ", "WSA", "Compatible", "SecondResolution", "GeneralWithoutScreencapErr"];

export function configOption(name: string) {
  return NAMED_CONFIGS.includes(name) ? {value: name, key: `settings.connection.config.${name}`} : {value: name, text: name};
}

// The touch modes of the settings. (MAA took MaaFwAdb out with v6.24.0-beta.1; the server puts MaaTouch in its place.)
export const TOUCH_MODES = ["ADB", "MiniTouch", "MaaTouch"];

// MAA's warning when a touch mode is chosen, as a key of the page's texts, or null: ADB Input at any time, MaaTouch
// with 雷电模拟器 (swipes take far longer there than they should).
export function touchWarningKey(mode: string, configName: string) {
  if (mode === "ADB") return "settings.connection.touch_adb_warning";
  return mode === "MaaTouch" && configName === "LDPlayer" ? "settings.connection.touch_ld_warning" : null;
}

// Whether choosing this connection config asks to leave MaaTouch for Minitouch: 雷电模拟器 chosen by hand while
// MaaTouch is set.
export function asksToLeaveMaaTouch(before: string, next: string, mode: unknown) {
  return next === "LDPlayer" && before !== next && mode === "MaaTouch";
}

// 推理后端: DirectML is part of Windows; a stored one stays offered.
export function gpuBackends(system: string, current: string) {
  return ["auto", "directml", "webgpu"].filter((backend) => backend !== "directml" || system === "windows" || current === backend);
}

// The words for one choice of 完成后, as MAA's GUI has them: the emulator on Windows and a Mac, the PC client as itself.
export function postActionKey(value: string, system: string, kind: string) {
  if (value === "exit_container" && (system === "windows" || system === "macos")) return "post_action.exit_emulator";
  if (value === "exit_game" && kind === "window") return "post_action.exit_pc";
  return `post_action.${value}`;
}

// The screenshot extras the connection config has (Windows only): MuMu's, LDPlayer's, or none.
export function extrasKind(system, config) {
  if (system !== "windows") return null;
  return config === "MuMuEmulator12" ? "mumu" : config === "LDPlayer" ? "ld" : null;
}

// One emulator of GET /api/emulators, with the address chosen, as a config patch: the preset, the address, its own adb,
// its config, and the install folder its extras ask for. MuMu on ARM has another address after each start: the number of
// its instance goes with the address, so that the server follows that instance and not another user's.
export function emulatorPatch(found, address) {
  const connection: Record<string, string> = {preset: "ADB", address, config: found.config};
  if (found.adb) connection.adb_path = found.adb;
  const patch: Record<string, Record<string, unknown>> = {connection};
  if (found.install && found.config === "MuMuEmulator12") patch.emulator = {mumu_path: found.install};
  if (found.install && found.config === "LDPlayer") patch.emulator = {ld_path: found.install};
  if (found.config === "MuMuArm") patch.emulator = {mumu_arm: typeof found.instance === "number" ? {index: found.instance, address} : null};
  return patch;
}
