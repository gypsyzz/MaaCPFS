#!/bin/sh
# Whether a library with the patch as it is here may be published for an MAA release: prints its number, or says why not.
# The updater takes the highest number in the release maacore-<tag> (docs/SPEC.md, 9.4), and the numbers start at 1 again
# with every MAA release. So a library is published only for the release in `base`, where the number has been set back,
# and never with a lower number than one that is there already: nobody would get it.
#
# Usage: core-patch/may-publish.sh <MAA release tag> < names of the files in the release maacore-<tag>, one per line
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tag=${1:?usage: may-publish.sh <MAA release tag>}
base=$(cat "$here/base")
patch=$(sed -n 's/.*PatchNumber = \([0-9]*\);.*/\1/p' "$here/files/MaaCPFS.h")
case "$patch" in '' | *[!0-9]* | 0*) echo "may-publish.sh: no patch number in files/MaaCPFS.h" >&2; exit 1 ;; esac
if [ "$tag" != "$base" ]; then
    echo "may-publish.sh: the patch is numbered for MAA $base, not for $tag: put $tag into core-patch/base and set PatchNumber back to 1 first" >&2
    exit 1
fi
# Read on its own first: a list that cannot be read must stop here, not count as an empty one.
published=$(cat)
newest=$(printf '%s\n' "$published" | sed -n 's/^MaaCore-.*-patch\([0-9][0-9]*\)-maacpfs-.*\.gz$/\1/p' | sort -n | tail -n 1)
if [ "$patch" -lt "${newest:-0}" ]; then
    echo "may-publish.sh: patch $newest is published for $tag already, and nobody would get patch $patch: raise PatchNumber above $newest" >&2
    exit 1
fi
echo "$patch"
