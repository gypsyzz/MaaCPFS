"""The comparison test of SPEC 11: maa-webui as the reference, MaaCPFS against it, on copies of the same data.

Run it with maa-webui's own interpreter, which has its packages:

    <maa-webui>/.venv/bin/python tools/compare.py --maa-webui <checkout> --instance <data folder of one instance> \
        --maacpfs <maacpfs binary> --fake-core <libfake_maacore> --maa-data <maa-cli data> --maa-cache <maa-cli cache> \
        --work <empty scratch folder>

Nothing real is reached: maa-webui runs with its stand-ins for maa and adb, MaaCPFS with the stand-in MaaCore, both
without docker, Waydroid or the internet (every address is refused). MaaCore's installed resource and MaaResource are
read, never written. The instance's data is copied; the copy is what both servers change.

It compares (a) the answers of the paths of maa-webui's DESIGN section 8, (b) what each hands to MaaCore for the same
list on the same day: MaaCPFS's calls to the stand-in, and maa-webui's rendered maa-cli files given to `maacpfs run`
(M1's importer, which hands MaaCore what maa-cli does) with the same stand-in. The generated task files (c) are
compared by the Rust tests. Prints every difference; the exit code is the number of paths that differ.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

DEAD = "http://127.0.0.1:9"
SLUG = "cmp"


def call(base: str, method: str, path: str, body: Any = None) -> tuple[int, Any]:
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(base + path, data=data, method=method)
    if method not in ("GET", "HEAD"):
        request.add_header("X-MAA-WebUI", "1")
    if data is not None:
        request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            raw = response.read()
            status = response.status
    except urllib.error.HTTPError as error:
        raw, status = error.read(), error.code
    except urllib.error.URLError:
        return 0, None
    try:
        return status, json.loads(raw)
    except ValueError:
        return status, raw[:200].decode("utf-8", "replace")


def wait_idle(base: str, prefix: str, limit: float = 60) -> dict[str, Any]:
    deadline = time.monotonic() + limit
    while True:
        _, state = call(base, "GET", f"{prefix}/api/state")
        if isinstance(state, dict) and state["run"]["state"] == "idle":
            return state
        if time.monotonic() > deadline:
            raise RuntimeError(f"{base}{prefix}: the run did not end")
        time.sleep(0.2)


# What is different on purpose: the program's own version, names and links, the boot id, times, the installation.
VOLATILE = {"boot", "started_at", "ended_at", "fetched_at", "checked_at", "resume_at", "resume_in", "added"}


def normal(value: Any, roots: list[tuple[str, str]]) -> Any:
    if isinstance(value, dict):
        return {key: normal(item, roots) for key, item in value.items() if key not in VOLATILE}
    if isinstance(value, list):
        return [normal(item, roots) for item in value]
    if isinstance(value, str):
        for root, name in roots:
            value = value.replace(root, name)
        return value
    return value


def differences(a: Any, b: Any, where: str = "") -> list[str]:
    if isinstance(a, dict) and isinstance(b, dict):
        found = []
        for key in sorted(set(a) | set(b), key=str):
            if key not in b:
                found.append(f"{where}.{key}: only maa-webui has it ({json.dumps(a[key], ensure_ascii=False)[:160]})")
            elif key not in a:
                found.append(f"{where}.{key}: only MaaCPFS has it ({json.dumps(b[key], ensure_ascii=False)[:160]})")
            else:
                found.extend(differences(a[key], b[key], f"{where}.{key}"))
        return found
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return [f"{where}: {len(a)} items in maa-webui, {len(b)} in MaaCPFS"]
        found = []
        for index, (left, right) in enumerate(zip(a, b, strict=True)):
            found.extend(differences(left, right, f"{where}[{index}]"))
        return found
    if a != b:
        return [f"{where}: maa-webui {json.dumps(a, ensure_ascii=False)[:160]} | MaaCPFS {json.dumps(b, ensure_ascii=False)[:160]}"]
    return []


def link_resource(target: Path, maa_data: Path) -> None:
    target.mkdir(parents=True)
    (target / "resource").symlink_to(maa_data / "resource")


def prepare(args: argparse.Namespace) -> tuple[Path, Path, Path]:
    """The two data folders and the stand-in maa-cli data folder for `maacpfs run`."""
    work: Path = args.work
    work.mkdir(parents=True, exist_ok=False)
    reference = work / "maa-webui-data"
    shutil.copytree(args.instance, reference, ignore=shutil.ignore_patterns("logs", "state", "backup-*", "copilot", "webui_*", "stage_drops*"))
    (reference / "logs").mkdir()
    # MaaCPFS's data through its own `migrate`, from a checkout that names only this copy.
    checkout = work / "checkout"
    (checkout / "maa_webui").mkdir(parents=True)
    (checkout / "local.env").write_text(f"MAA_WEBUI_DATA={reference}\nMAA_WEBUI_SLUG={SLUG}\nMAA_WEBUI_NAME=compare\n", encoding="utf-8")
    data = work / "maacpfs-data"
    subprocess.run([args.maacpfs, "migrate", str(checkout), "--data", str(data)], check=True, capture_output=True, timeout=60)
    version = args.core_version
    core = data / "core" / version
    link_resource(core, args.maa_data)
    shutil.copy(args.fake_core, core / "libMaaCore.so")
    # The stand-in as the patched library as well: 库存合成 runs.
    shutil.copy(args.fake_core, core / "libMaaCore.maacpfs.so")
    (data / "core" / "current").write_text(version, encoding="utf-8")
    if (args.maa_data / "MaaResource" / "resource").is_dir():
        (data / "hot").symlink_to(args.maa_data / "MaaResource")
    changed = data / "cache" / "changed"
    if (args.maa_cache / "resource").is_dir():
        shutil.copytree(args.maa_cache / "resource", changed / "resource", ignore=shutil.ignore_patterns("*.etag"))
    changed.mkdir(parents=True, exist_ok=True)
    # Fetched just now: a run does not fetch them again (MaaCPFS ignores a time ahead of its clock).
    (changed / "checked.json").write_text(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}), encoding="utf-8")
    if (reference / "cache" / "activity.json").is_file():
        shutil.copy(reference / "cache" / "activity.json", data / "cache" / "StageActivityV2.json")
    settings = json.loads((data / "server.json").read_text(encoding="utf-8"))
    settings.update({"host": "127.0.0.1", "port": 0, "allowed_hosts": [], "activity_url": DEAD + "/activity.json", "copilot_url": DEAD, "stage_table_urls": [], "docker": str(work / "no-docker"), "waydroid": str(work / "no-waydroid"), "systemd_run": str(work / "no-systemd-run")})
    settings.pop("containers", None)
    settings["update_sources"] = {"maa_api": DEAD, "github_api": DEAD, "resource_zip": DEAD + "/main.zip", "resource_version": DEAD + "/version.json"}
    (data / "server.json").write_text(json.dumps(settings), encoding="utf-8")
    # maa-cli's data folder as `maacpfs run` reads it: the stand-in library beside the real resource.
    fake_maa_data = work / "fake-maa-data"
    link_resource(fake_maa_data, args.maa_data)
    (fake_maa_data / "lib").mkdir()
    shutil.copy(args.fake_core, fake_maa_data / "lib" / "libMaaCore.so")
    if (args.maa_data / "MaaResource").is_dir():
        (fake_maa_data / "MaaResource").symlink_to(args.maa_data / "MaaResource")
    return reference, data, fake_maa_data


def start_reference(args: argparse.Namespace, reference: Path, port: int) -> Any:
    sys.path.insert(0, str(args.maa_webui))
    sys.path.insert(0, str(args.maa_webui / "tests"))
    import uvicorn  # noqa: PLC0415
    from support import make_fake_adb, make_fake_maa  # noqa: PLC0415

    from maa_webui import installlock  # noqa: PLC0415
    from maa_webui.app import create_app  # noqa: PLC0415
    from maa_webui.settings import Settings  # noqa: PLC0415

    # Its installation lock is a file beside the real resource folder, shared with every running maa-webui instance of
    # the user: this copy takes one of its own, so it never holds up theirs (nor they it).
    own_lock = args.work / "maa-webui.lock"
    installlock.InstallLock.candidates = lambda self: [own_lock]
    assert installlock.InstallLock(args.maa_data / "resource").candidates() == [own_lock]

    bin_dir = args.work / "bin"
    bin_dir.mkdir()
    settings = Settings(
        host="127.0.0.1",
        port=port,
        data_dir=reference,
        maa_bin=str(make_fake_maa(bin_dir)),
        adb_bin=str(make_fake_adb(bin_dir)),
        resource_dir=args.maa_data / "resource",
        quick_resource_dir=args.maa_cache / "resource",
        catalog_dir=args.maa_webui / "maa_webui" / "catalog",
        activity_url=DEAD + "/activity.json",
        copilot_url=DEAD,
        stage_table_urls=(),
        shared_cache=args.work / "shared",
        waydroid_bin=str(args.work / "no-waydroid"),
        docker_bin=str(args.work / "no-docker"),
        systemd_run_bin=str(args.work / "no-systemd-run"),
        container="",
        start_scheduler=False,
        # The library folder of maa-cli's MaaCore (read, never loaded), so that 库存合成 is offered as with the real one.
        extra_env={"FAKE_MAA_SLEEP": "0.01", "FAKE_MAA_RECORD": str(args.work / "record.jsonl"), "FAKE_MAA_CORE_VERSION": args.core_version, "FAKE_MAA_LIBRARY_DIR": str(args.maa_data / "lib")},
    )
    server = uvicorn.Server(uvicorn.Config(create_app(settings), host="127.0.0.1", port=port, log_level="critical", access_log=False, lifespan="on"))
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    deadline = time.monotonic() + 15
    while not server.started:
        if time.monotonic() > deadline:
            raise RuntimeError("maa-webui did not start")
        time.sleep(0.05)
    return server


def free_port() -> int:
    import socket  # noqa: PLC0415

    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


PATCH_PARAMS: list[str] = []

# Differences that are meant, each with its reason; any other is a fault to fix or to write down here.
INTENDED = [
    (r"^/api/state\.capabilities:", "what MaaCPFS adds (SPEC 5.5)"),
    (r"^/api/state\.touch:", "touch input is always on in MaaCPFS, not a setting (SPEC 5.4)"),
    (r"(^/api/(state|about|webui)\.version|^/api/versions\.webui): ", "the program's own version"),
    (r"^/api/state\.(enabled|next_timer):", "migrate switches every timer off (SPEC 13)"),
    (r"^/api/(state|config\.config)\.container\.(stop|stop_at|stop_delay_minutes):", "the device is stopped only by 完成后, at once (SPEC 5.3)"),
    (r"^/api/niuza\.error:", "another HTTP library's wording of the same refused connection"),
    (r"^/api/versions\.maa_cli:", "there is no maa-cli (SPEC 3.3)"),
    (r"^/api/catalog\.i18n\.(zh|en)\.", "texts worded for MaaCPFS: no maa-cli, its own name"),
    (r"^/api/about\.", "the program's own links, none to maa-cli (versions.rs)"),
    (r"^POST /api/update: .*target must be one of hot-update, core, all", "the target cli is gone with maa-cli (SPEC 4.4)"),
    (r"^/api/webui\.enabled:", "MaaCPFS checks its own releases; this copy of maa-webui has no release address"),
    (r"^  only maa-webui: task Depot \{\}$", "库存合成 scans the depot inside the patched task (SPEC 9.5)"),
    (r"^/api/catalog\.tasks\.StockCraft\.(fields: 10 items in maa-webui, 13 in MaaCPFS$|defaults\.(bonus_only|custom|custom_items): only MaaCPFS has it|help\.(zh|en): )", "库存合成's boxes 仅在有对应加成干员时加工 and 自定义材料 are MaaCPFS's (SPEC 8)"),
    (r"^/api/options/stages\.options\[\d+\]\.(drops: 3 items in maa-webui, 1 in MaaCPFS$|tip\.(zh|en): maa-webui \"PR-[A-D]-1/2: )", "a chip stage shows the stock of what it drops only (SPEC 8)"),
]


def intended(line: str) -> str | None:
    return next((reason for pattern, reason in INTENDED if re.search(pattern, line)), None)


def report(found: list[str], limit: int = 12) -> int:
    """Prints the differences, the intended ones with their reason; returns how many are not intended."""
    faults = 0
    for line in found[:limit]:
        reason = intended(line.strip() if not line.startswith("  only") else line)
        print(f"    {line}" + (f"   [intended: {reason}]" if reason else ""))
        faults += reason is None
    faults += sum(intended(line.strip() if not line.startswith("  only") else line) is None for line in found[limit:])
    return faults

GET_PATHS = [
    "/api/state",
    "/api/config",
    "/api/queue",
    "/api/catalog",
    "/api/niuza",
    "/api/options/stages",
    "/api/options/operators",
    "/api/options/items",
    "/api/info/permits",
    "/api/containers",
    "/api/versions",
    "/api/about",
    "/api/webui",
    "/api/copilot/summary",
]


def calls_of(log: Path, roots: list[tuple[str, str]]) -> list[str]:
    """What reached the stand-in MaaCore: tasks with their params (keys sorted: their order means nothing to MaaCore),
    options and the connection, paths made alike."""
    kept = []
    for line in log.read_text(encoding="utf-8").splitlines() if log.is_file() else []:
        kind = line.split(" ", 1)[0]
        if kind not in ("task", "option", "static", "connect"):
            continue
        for root, name in roots:
            line = line.replace(root, name)
        if kind == "task":
            _, task_type, params = line.split(" ", 2)
            parsed = json.loads(params)
            # 库存合成's plan: maa-webui's hook gets it over its pipe, MaaCPFS in the task (SPEC 9); compared on its own.
            if parsed.pop("maacpfs", None) is not None:
                PATCH_PARAMS.append(task_type)
            line = f"task {task_type} {json.dumps(parsed, ensure_ascii=False, sort_keys=True)}"
        kept.append(line)
    return kept


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    for name in ("maa-webui", "instance", "maacpfs", "fake-core", "maa-data", "maa-cache", "work"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--core-version", default="v6.23.5")
    args = parser.parse_args()
    reference, data, fake_maa_data = prepare(args)
    ports = (free_port(), free_port())
    settings = json.loads((data / "server.json").read_text(encoding="utf-8"))
    settings["port"] = ports[1]
    (data / "server.json").write_text(json.dumps(settings), encoding="utf-8")
    old = start_reference(args, reference, ports[0])
    new = subprocess.Popen([str(args.maacpfs), "serve", "--data", str(data)], stdout=subprocess.DEVNULL, stderr=(args.work / "maacpfs.err").open("w"))
    failed = 0
    try:
        bases = (f"http://127.0.0.1:{ports[0]}", f"http://127.0.0.1:{ports[1]}")
        prefixes = ("", f"/{SLUG}")
        deadline = time.monotonic() + 15
        while call(bases[1], "GET", f"/{SLUG}/api/state")[0] != 200:
            if time.monotonic() > deadline:
                raise RuntimeError("MaaCPFS did not start")
            time.sleep(0.1)
        # The plan files of 自定义基建配置 are in maa-cli's config folder there and in files/infrast/ here (SPEC 4.2).
        roots = [(str(reference / "maa" / "infrast"), "<infrast>"), (str(data / "profiles" / SLUG / "files" / "infrast"), "<infrast>"), (str(reference), "<data>"), (str(data / "profiles" / SLUG), "<data>"), (str(data), "<root>")]

        print("(a) the answers of every path")
        for path in GET_PATHS:
            answers = [call(base, "GET", prefix + path) for base, prefix in zip(bases, prefixes, strict=True)]
            found = differences(normal(answers[0][1], roots), normal(answers[1][1], roots), path)
            if answers[0][0] != answers[1][0]:
                found.insert(0, f"{path}: status {answers[0][0]} | {answers[1][0]}")
            print(f"  {path}: {'same' if not found else f'{len(found)} differences'}")
            failed += bool(report(found))

        # Changes: the same bodies must give the same documents, revisions included, and the same refusals.
        print("(a) changes")
        config = [call(base, "GET", prefix + "/api/config")[1] for base, prefix in zip(bases, prefixes, strict=True)]
        bodies = [
            ("PUT", "/api/config", lambda rev: {"config": {"ui": {"theme": "dark"}}, "rev": rev}),
            ("PUT", "/api/config", lambda rev: {"config": {"timers": {"items": "x"}}, "rev": rev}),
            ("PUT", "/api/config", lambda _rev: {"config": {"ui": {"theme": "light"}}, "rev": "stale"}),
            ("POST", "/api/run", lambda _rev: {"kind": "nothing"}),
            # A refused target only: an update would start a run (`cli` is gone from MaaCPFS, SPEC 4.4).
            ("POST", "/api/update", lambda _rev: {"target": "nothing"}),
        ]
        for method, path, body in bodies:
            answers = []
            for (base, prefix), doc in zip(zip(bases, prefixes, strict=True), config, strict=True):
                # MaaCPFS saves with POST only (SPEC 4.3); maa-webui's own way is PUT.
                status, answer = call(base, "POST" if base == bases[1] else method, prefix + path, body(doc.get("rev")))
                answers.append((status, normal(answer, roots)))
                if status == 200 and path == "/api/config":
                    doc["rev"] = answer["rev"]
            found = differences(answers[0], answers[1], f"{method} {path}")
            print(f"  {method} {path} {json.dumps(body('…'), ensure_ascii=False)[:70]}: {'same' if not found else f'{len(found)} differences'}")
            failed += bool(report(found, 8))

        print("(b) what reaches MaaCore for the same list")
        for base, prefix in zip(bases, prefixes, strict=True):
            wait_idle(base, prefix)
        # Never the files of an earlier run: the ones rendered now only.
        for stale in (reference / "maa" / "tasks" / "run.json", reference / "maa" / "profiles" / "default.json"):
            stale.unlink(missing_ok=True)
        for base, prefix in zip(bases, prefixes, strict=True):
            status, answer = call(base, "POST", prefix + "/api/run", {"kind": "queue"})
            if status != 200:
                print(f"    {base}: the run did not start: {status} {answer}")
                failed += 1
        for base, prefix in zip(bases, prefixes, strict=True):
            wait_idle(base, prefix)
        state = args.work / "replay-state"
        subprocess.run([str(args.maacpfs), "run", "--maa-config", str(reference / "maa"), "--maa-data", str(fake_maa_data), "--maa-cache", str(args.maa_cache), "--state", str(state)], check=False, capture_output=True, timeout=120)
        old_calls = calls_of(state / "calls.log", roots + [(str(reference / "maa"), "<config>"), (str(state), "<state>")])
        new_calls = calls_of(data / "profiles" / SLUG / "state" / "calls.log", roots + [(str(data / "profiles" / SLUG / "state"), "<state>")])
        found = [f"  only maa-webui: {line[:300]}" for line in old_calls if line not in new_calls] + [f"  only MaaCPFS:   {line[:300]}" for line in new_calls if line not in old_calls]
        old_tasks = [line.split(" ", 2)[1] for line in old_calls if line.startswith("task ")]
        new_tasks = [line.split(" ", 2)[1] for line in new_calls if line.startswith("task ")]
        print(f"  tasks: maa-webui {old_tasks}")
        print(f"         MaaCPFS   {new_tasks}")
        print(f"  {len(old_calls)} calls | {len(new_calls)} calls: {'same' if not found else f'{len(found)} differences'}")
        if PATCH_PARAMS:
            print(f"  (set aside as intended: params.maacpfs of {len(PATCH_PARAMS)} task(s), 库存合成's plan for the patch)")
        failed += bool(report(found, len(found)))
    finally:
        new.terminate()
        new.wait(10)
        old.should_exit = True
    return failed


if __name__ == "__main__":
    raise SystemExit(main())
