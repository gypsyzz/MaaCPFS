// The device rules of the page (src/lib/device.ts): the address's placeholder and the help line with the preset Waydroid, when
// 任务完成后 offers 退出容器, and the choices of 设置 → 容器.

import assert from "./assert";
import {test} from "vitest";

import {CONTAINER_PROBLEMS, addressPlaceholderKey, adminNoteKey, adminTagShown, configOption, connectionConfigs, containerChoices, emulatorPatch, extrasKind, gpuBackends, hasContainerSection, hasStartupSection, onThisMachine, postActionKey, postActions, presetChoices, presetHelpKey, recordingNoteKey, TOUCH_MODES, asksToLeaveMaaTouch, touchWarningKey} from "../src/lib/device";

test("with the preset Waydroid the page says that the address may stay empty", () => {
  assert.equal(addressPlaceholderKey("ADB"), "settings.connection.address_placeholder");
  assert.equal(addressPlaceholderKey("Waydroid"), "settings.connection.address_placeholder_waydroid");
  assert.equal(addressPlaceholderKey(undefined), "settings.connection.address_placeholder", "no config yet");
  assert.equal(presetHelpKey("ADB"), "settings.connection.preset_help");
  assert.equal(presetHelpKey("Waydroid"), "settings.connection.preset_help_waydroid");
});

test("退出容器 is offered when there is something to stop, in the order of the GUI", () => {
  assert.deepEqual(postActions("none", "ADB", null), ["none", "back_home", "exit_game"]);
  assert.deepEqual(postActions("none", "PC", null), ["none", "exit_game"], "no home screen to go back to");
  assert.deepEqual(postActions("back_home", "PlayCover", null), ["none", "back_home", "exit_game"], "a stored one stays");
  assert.deepEqual(postActions("none", "ADB", {configured: true}), ["none", "back_home", "exit_game", "exit_container"]);
  assert.deepEqual(postActions("exit_game", "Waydroid", null), ["none", "back_home", "exit_game", "exit_container"]);
});

test("a stored 退出容器 stays visible when there is nothing to stop", () => {
  assert.deepEqual(postActions("exit_container", "ADB", null), ["none", "back_home", "exit_game", "exit_container"]);
  assert.deepEqual(postActions("exit_game", "ADB", null), ["none", "back_home", "exit_game"]);
});

test("设置 → 容器 on Linux only: with a container in effect, or docker to choose one", () => {
  const inEffect = {configured: true};
  assert.deepEqual([[null, false], [null, true], [inEffect, false]].map(([container, available]) => hasContainerSection("linux", container, available as boolean)), [false, true, true]);
  for (const system of ["windows", "macos"]) assert.equal(hasContainerSection(system, inEffect, true), false, system);
});

const T = {"settings.container.none": "None", "settings.container.not_found": " (not found)"};
const tr = (key) => T[key] || key;
const ANSWER = {current: "android-1", containers: [{name: "android-2", running: false, address: "127.0.0.1:5556"}, {name: "android-1", running: true, address: ""}], problem: null};

test("the container select: none, the containers found with their address, the one in effect selected", () => {
  assert.deepEqual(containerChoices(ANSWER, null, tr), {
    options: [
      {value: "", label: "None"},
      {value: "android-2", label: "android-2 · 127.0.0.1:5556"},
      {value: "android-1", label: "android-1"},
    ],
    selected: "android-1",
    known: true,
    problem: null,
  });
  assert.equal(containerChoices(ANSWER, "android-2", tr).selected, "android-2", "the stored choice, also before the server's answer follows it");
  assert.equal(containerChoices(ANSWER, "", tr).selected, "", "none, whatever the default is");
  assert.equal(containerChoices({...ANSWER, current: ""}, null, tr).selected, "");
});

test("a container in effect that docker did not find stays, marked and selected", () => {
  const choices = containerChoices({...ANSWER, current: "gone-one"}, null, tr);
  assert.deepEqual(choices.options.at(-1), {value: "gone-one", label: "gone-one (not found)"});
  assert.equal(choices.selected, "gone-one");
  assert.equal(containerChoices(ANSWER, "gone-two", tr).options.at(-1)?.label, "gone-two (not found)");
  assert.equal(containerChoices(ANSWER, "android-2", tr).options.length, 3, "a listed one is not added twice");
});

test("before the list has arrived, and when docker could not be asked", () => {
  assert.deepEqual(containerChoices(null, null, tr), {options: [{value: "", label: "None"}], selected: "", known: false, problem: null}, "the default is not known yet");
  assert.deepEqual(containerChoices(null, "android-2", tr).options, [{value: "", label: "None"}, {value: "android-2", label: "android-2"}], "not marked as not found before docker was asked");
  assert.ok(containerChoices(null, "android-2", tr).known);
  for (const problem of CONTAINER_PROBLEMS) {
    const choices = containerChoices({current: "android-1", containers: [], problem}, null, tr);
    assert.equal(choices.problem, `settings.container.problem.${problem}`);
    assert.deepEqual(choices.options.at(-1), {value: "android-1", label: "android-1"}, "docker was not asked: not marked as not found");
  }
  assert.equal(containerChoices({...ANSWER, problem: "other"}, null, tr).problem, null);
  assert.equal(containerChoices({current: "", containers: [{name: ""}, null, {address: "x"}], problem: null}, null, tr).options.length, 1, "entries without a name are left out");
});

test("the connection configs per system, a stored one kept", () => {
  assert.deepEqual(connectionConfigs("macos", ""), ["CompatMac", "Compatible", "ARPS"]);
  assert.ok(connectionConfigs("windows", "").includes("MuMuEmulator12"));
  assert.deepEqual(connectionConfigs("linux", "Mine"), ["General", "CompatPOSIXShell", "Waydroid", "ARPS", "Mine"]);
  assert.deepEqual(connectionConfigs("freebsd", ""), ["General", "CompatPOSIXShell", "Waydroid", "ARPS"]);
});

test("the screenshot extras only on Windows, by the config", () => {
  assert.equal(extrasKind("windows", "MuMuEmulator12"), "mumu");
  assert.equal(extrasKind("windows", "LDPlayer"), "ld");
  assert.equal(extrasKind("windows", "General"), null);
  assert.equal(extrasKind("linux", "MuMuEmulator12"), null);
});

test("a found emulator fills in the connection and its install folder", () => {
  const mumu = {name: "MuMu", config: "MuMuEmulator12", adb: "C:\\MuMu\\nx_main\\adb.exe", install: "C:\\MuMu", addresses: ["127.0.0.1:16384"]};
  assert.deepEqual(emulatorPatch(mumu, "127.0.0.1:16384"), {connection: {preset: "ADB", address: "127.0.0.1:16384", config: "MuMuEmulator12", adb_path: "C:\\MuMu\\nx_main\\adb.exe"}, emulator: {mumu_path: "C:\\MuMu"}});
  assert.deepEqual(emulatorPatch({name: "Nox", config: "Nox", adb: null, install: null}, "127.0.0.1:62001"), {connection: {preset: "ADB", address: "127.0.0.1:62001", config: "Nox"}});
  // MuMu on ARM: the number of the instance goes along, as its address changes.
  const arm = {name: "MuMu (ARM)", config: "MuMuArm", adb: null, install: null, instance: 0};
  assert.deepEqual(emulatorPatch(arm, "172.28.1.5:5555"), {connection: {preset: "ADB", address: "172.28.1.5:5555", config: "MuMuArm"}, emulator: {mumu_arm: {index: 0, address: "172.28.1.5:5555"}}});
  assert.deepEqual(emulatorPatch({...arm, instance: null}, "172.28.1.5:5555").emulator, {mumu_arm: null});
});

test("the presets per system: Waydroid on Linux, the game's Windows client on Windows", () => {
  assert.deepEqual(presetChoices("linux", "ADB"), ["ADB", "Waydroid"]);
  assert.deepEqual(presetChoices("windows", "ADB"), ["ADB", "PC"]);
  assert.deepEqual(presetChoices("windows", "Waydroid"), ["ADB", "PC", "Waydroid"]);
  assert.equal(presetHelpKey("PC", "windows"), "settings.connection.preset_help_pc");
  assert.equal(presetHelpKey("ADB", "windows"), "settings.connection.preset_help_windows");
  assert.deepEqual(presetChoices("macos", "ADB"), ["PlayCover", "ADB"]);
  assert.equal(presetHelpKey("ADB", "macos"), "settings.connection.preset_help_macos");
  assert.equal(presetHelpKey("PlayCover", "macos"), "settings.connection.preset_help_playcover");
  assert.equal(addressPlaceholderKey("PlayCover"), "settings.connection.address_placeholder_playcover");
  assert.deepEqual([["windows", "ADB"], ["macos", "ADB"], ["macos", "PlayCover"], ["windows", "PC"], ["linux", "ADB"]].map(([system, preset]) => hasStartupSection(system, preset)), [true, true, false, true, false]);
});

test("PlayCover's screen capture without the permission of macOS", () => {
  assert.equal(recordingNoteKey(false, "MacSCK", true), "settings.playcover.not_allowed");
  assert.equal(recordingNoteKey(false, "MacSCK", false), "settings.playcover.not_allowed_elsewhere");
  for (const [allowed, screencap] of [[true, "MacSCK"], [false, "MacBGR"], [null, "MacSCK"]] as [boolean | null, string][]) assert.equal(recordingNoteKey(allowed, screencap, true), null);
});

test("programs and folders are settable on the computer itself only", () => {
  for (const name of ["localhost", "127.0.0.1", "127.0.1.1", "[::1]"]) assert.equal(onThisMachine(name), true, name);
  for (const name of ["192.168.1.121", "maa.example", "127.0.0.1.example.com"]) assert.equal(onThisMachine(name), false, name);
});

test("the words of MAA's GUI for the connection configs and for 完成后", () => {
  assert.deepEqual(configOption("LDPlayer"), {value: "LDPlayer", key: "settings.connection.config.LDPlayer"});
  assert.deepEqual(configOption("CompatPOSIXShell"), {value: "CompatPOSIXShell", text: "CompatPOSIXShell"});
  assert.equal(postActionKey("exit_container", "windows", "adb"), "post_action.exit_emulator");
  assert.equal(postActionKey("exit_container", "macos", "adb"), "post_action.exit_emulator");
  assert.equal(postActionKey("exit_container", "linux", "adb"), "post_action.exit_container");
  assert.equal(postActionKey("exit_game", "windows", "window"), "post_action.exit_pc");
  assert.equal(postActionKey("exit_game", "windows", "adb"), "post_action.exit_game");
});

test("the PC client without administrator rights: what helps where the page is open", () => {
  assert.equal(adminNoteKey("has", true), null);
  assert.equal(adminNoteKey(null, false), null);
  assert.equal(adminNoteKey("can", true), "settings.window.need_admin");
  assert.equal(adminNoteKey("cannot", true), "settings.window.admin_by_hand");
  for (const elevation of ["can", "cannot"]) assert.equal(adminNoteKey(elevation, false), "settings.window.admin_elsewhere");
});

test("what a phone and each system can use", () => {
  assert.deepEqual(TOUCH_MODES, ["ADB", "MiniTouch", "MaaTouch"]);
  assert.equal(touchWarningKey("ADB", ""), "settings.connection.touch_adb_warning");
  assert.equal(touchWarningKey("MaaTouch", "LDPlayer"), "settings.connection.touch_ld_warning");
  for (const [mode, name] of [["MaaTouch", ""], ["MaaTouch", "MuMuEmulator12"], ["MiniTouch", "LDPlayer"]]) assert.equal(touchWarningKey(mode, name), null);
  assert.ok(asksToLeaveMaaTouch("", "LDPlayer", "MaaTouch"));
  assert.ok(!asksToLeaveMaaTouch("LDPlayer", "LDPlayer", "MaaTouch") && !asksToLeaveMaaTouch("", "LDPlayer", "MiniTouch") && !asksToLeaveMaaTouch("", "Nox", "MaaTouch"));
  assert.deepEqual(gpuBackends("linux", "auto"), ["auto", "webgpu"]);
  assert.deepEqual(gpuBackends("linux", "directml"), ["auto", "directml", "webgpu"]);
  assert.deepEqual(gpuBackends("windows", "auto"), ["auto", "directml", "webgpu"]);
});

test("the top bar marks administrator rights, unless the app's title bar does", () => {
  assert.equal(adminTagShown("has", false), true, "a browser, on this computer or another");
  assert.equal(adminTagShown("has", true), false, "the app's own window: its title says it");
  for (const elevation of ["can", "cannot", null]) assert.equal(adminTagShown(elevation, false), false, `${elevation}: nothing to mark`);
});
