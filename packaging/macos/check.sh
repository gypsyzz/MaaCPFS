#!/bin/bash
# The app from the .dmg on a real Mac, for release.yml: opened as a user opens it, its server asked, MAA's package
# installed through it (about 200 MB), MaaCore loaded by the app's program, and its OCR test. Pictures and logs go to check/.
# It installs into /Applications and writes ~/Library/Application Support/MaaCPFS, so only for a machine of GitHub's.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on GitHub's machines" >&2; exit 1; }
mkdir -p check
volume="$(hdiutil attach -nobrowse "$1" | awk -F'\t' '/\/Volumes\//{print $NF}')"
ls -la "$volume"
ditto "$volume/MaaCPFS.app" /Applications/MaaCPFS.app
hdiutil detach "$volume"
open /Applications/MaaCPFS.app
base=http://127.0.0.1:6001
data="$HOME/Library/Application Support/MaaCPFS"
finish() {
  screencapture -x check/screen.png || true
  cp -R "$data/profiles" "$data/cache/webui_update.log" check/ 2>/dev/null || true
  log show --last 10m --predicate 'process == "MaaCPFS"' --style compact 2>/dev/null | tail -300 > check/system.log || true
}
trap finish EXIT
for _ in $(seq 60); do curl -sf "$base/api/session" > /dev/null && break; sleep 1; done
slug="$(curl -sf "$base/api/instances" | python3 -c 'import json, sys; print(json.load(sys.stdin)[0]["slug"])' || true)"
if [ -z "$slug" ]; then curl -s -o /dev/null "$base/"; slug="$(curl -sf "$base/api/instances" | python3 -c 'import json, sys; print(json.load(sys.stdin)[0]["slug"])')"; fi
echo "the profile: $slug"
curl -sf "$base/$slug/api/state" | python3 -m json.tool | tee check/state.json
sleep 5
screencapture -x check/start.png || true
post() { curl -s -X POST -H 'X-MAA-WebUI: 1' -H 'Content-Type: application/json' -d "$2" "$base/$slug$1"; }
post /api/update '{"target": "all"}'; echo
for _ in $(seq 120); do
  sleep 5
  [ "$(curl -sf "$base/$slug/api/state" | python3 -c 'import json, sys; print(json.load(sys.stdin)["run"]["state"])')" = idle ] && break
done
curl -sf "$base/$slug/api/versions" | python3 -m json.tool | tee check/versions.json
library="$(find "$data/core" -name libMaaCore.dylib | head -n 1)"
ls -la "$(dirname "$library")"
"/Applications/MaaCPFS.app/Contents/MacOS/MaaCPFS" core "$library"
# A run without a game: MaaCore starts in the worker, takes the resources, and says that nothing answers there.
rev="$(curl -sf "$base/$slug/api/config" | python3 -c 'import json, sys; print(json.dumps(json.load(sys.stdin)["rev"]))')"
curl -sf -X POST -H 'X-MAA-WebUI: 1' -H 'Content-Type: application/json' -d "{\"rev\": $rev, \"config\": {\"connection\": {\"preset\": \"ADB\", \"address\": \"127.0.0.1:5999\"}}}" "$base/$slug/api/config" > /dev/null
post /api/run '{"kind": "queue"}'; echo
for _ in $(seq 60); do
  sleep 2
  [ "$(curl -sf "$base/$slug/api/state" | python3 -c 'import json, sys; print(json.load(sys.stdin)["run"]["state"])')" = idle ] && break
done
curl -sf "$base/$slug/api/log" | python3 -c 'import json, sys; print("\n".join(line["level"] + " " + line["text"] for line in json.load(sys.stdin)["lines"]))' | tee check/log.txt
# MaaCore's own check of its text recognition (设置 → 测试 OCR 兼容性), in the process of its own that the server starts:
# the pictures are read on the CPU and the process ends as it says. A MaaCore from before the check has none.
post /api/ocr-test '{}' | python3 -m json.tool | tee check/ocr-test.json
verdict="$(python3 -c 'import json; print(json.load(open("check/ocr-test.json"))["verdict"])')"
case "$verdict" in passed | not_available) ;; *) echo "the OCR test ended as: $verdict" >&2; exit 1 ;; esac
pgrep -fl MaaCPFS
