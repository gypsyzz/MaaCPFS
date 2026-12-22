MaaCrossPlatform without the app (Linux)

  ./install.sh               installs maacpfs into ~/.local/bin and starts the systemd user unit maacpfs.service
  ./install.sh --no-service  the program only; start it with: maacpfs serve
  ./install.sh --uninstall   removes both; the data folder (~/.local/share/maacpfs) stays

The page: http://127.0.0.1:6001/ . MaaCore is installed by the first update under 设置 → 更新设置.
Settings without the app: maacpfs config show | set <key> <value> | password
Moving from maa-webui: maacpfs migrate <maa-webui folder>

Source, documentation and releases: https://github.com/gypsyzz/MaaCPFS
