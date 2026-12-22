#!/usr/bin/env bash
# Installs MaaCPFS for this user without the app (SPEC 12): the program into ~/.local/bin and a systemd user unit
# that keeps the server running. MaaCore is not in the package: the first update under 设置 → 软件更新 installs it.
#
#   ./install.sh               install or replace, enable and start the service
#   ./install.sh --no-service  install the program only
#   ./install.sh --uninstall   stop and remove the service and the program; the data folder stays
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin_dir="${HOME}/.local/bin"
unit_dir="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
data_dir="${XDG_DATA_HOME:-${HOME}/.local/share}/maacpfs"
service=yes

case "${1:-}" in
  --no-service) service=no ;;
  --uninstall)
    if command -v systemctl > /dev/null; then
      systemctl --user disable --now maacpfs.service 2> /dev/null || true
    fi
    rm -f "${unit_dir}/maacpfs.service" "${bin_dir}/maacpfs" "${bin_dir}/maacpfs.old" "${bin_dir}/.maacpfs-install"
    command -v systemctl > /dev/null && systemctl --user daemon-reload || true
    echo "MaaCPFS removed. Its data stays in ${data_dir}."
    exit 0
    ;;
  "") ;;
  *) echo "usage: $0 [--no-service | --uninstall]" >&2; exit 2 ;;
esac

[ -x "${here}/maacpfs" ] || { echo "maacpfs is not beside this script" >&2; exit 1; }
"${here}/maacpfs" --version > /dev/null || { echo "maacpfs does not run on this machine" >&2; exit 1; }

mkdir -p "${bin_dir}"
# Replace through a new file, so that a running server keeps the program it started with until it restarts.
install -m 0755 "${here}/maacpfs" "${bin_dir}/maacpfs.new"
mv -f "${bin_dir}/maacpfs.new" "${bin_dir}/maacpfs"
# How it was installed: the program may update itself from its releases (SPEC 12).
echo "tarball" > "${bin_dir}/.maacpfs-install"
echo "installed $("${bin_dir}/maacpfs" --version) in ${bin_dir}"

if [ "${service}" = yes ]; then
  if ! command -v systemctl > /dev/null || ! systemctl --user show-environment > /dev/null 2>&1; then
    echo "no systemd user manager here: start it with '${bin_dir}/maacpfs serve'"
    exit 0
  fi
  mkdir -p "${unit_dir}"
  install -m 0644 "${here}/maacpfs.service" "${unit_dir}/maacpfs.service"
  systemctl --user daemon-reload
  systemctl --user enable maacpfs.service > /dev/null
  systemctl --user restart maacpfs.service
  echo "the service maacpfs.service runs; the page is at http://127.0.0.1:6001/ (maacpfs config show for its settings)"
  if command -v loginctl > /dev/null && [ "$(loginctl show-user "$(id -un)" -p Linger --value 2> /dev/null || true)" != yes ]; then
    echo "it runs while you are logged in; to keep it running without a login: loginctl enable-linger $(id -un)"
  fi
fi
