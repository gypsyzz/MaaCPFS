#!/bin/sh
# Puts MaaCPFS's patch on an MAA source tree (docs/SPEC.md, section 9): our files into src/MaaCore/Task/MaaCPFS/, then
# the few changed lines in MAA's own files. MaaCore's build picks up the new files by itself (GLOB_RECURSE, so a build
# folder made before needs its configure step again). A change that does not apply stops here, before anything is
# built, and leaves MAA's files as they were.
#
# Usage: core-patch/apply.sh <MAA source folder>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
source=${1:?usage: apply.sh <MAA source folder>}
[ -f "$source/src/MaaCore/CMakeLists.txt" ] || { echo "apply.sh: $source is not an MAA source folder" >&2; exit 2; }
for patch in "$here"/patches/*.patch; do
    patch -p1 -N --dry-run -s -d "$source" -i "$patch" >/dev/null || { echo "apply.sh: $(basename "$patch") does not apply to $source" >&2; exit 1; }
done
for patch in "$here"/patches/*.patch; do
    patch -p1 -N -s -d "$source" -i "$patch"
done
mkdir -p "$source/src/MaaCore/Task/MaaCPFS"
cp "$here"/files/*.h "$here"/files/*.cpp "$source/src/MaaCore/Task/MaaCPFS/"
echo "MaaCPFS patch $(sed -n 's/.*PatchNumber = \([0-9]*\);.*/\1/p' "$here/files/MaaCPFS.h") applied to $source (written against $(cat "$here/base"))"
