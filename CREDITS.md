# Credits

MaaCPFS is built on the work of the [MAA team](https://github.com/MaaAssistantArknights) and its contributors. It is not made by them.

| From | Commit | Files there | Used here | Licence |
|---|---|---|---|---|
| [maa-cli](https://github.com/MaaAssistantArknights/maa-cli) | `746071e` | `crates/maa-cli/src/run/callback/mod.rs` | `crates/maacpfs/src/lines.rs`: which callback gives which log line, and the wording (ported) | AGPL-3.0-only |
| | | `crates/maa-cli/src/run/callback/summary.rs` | `crates/maacpfs/src/summary.rs`: the summary of a run (ported) | |
| | | `crates/maa-cli/src/run/mod.rs`, `config/asst.rs`, `config/task/mod.rs` | `crates/maacpfs/src/worker.rs`, `prepare.rs`: the order of the calls, the resource folders, the params that depend on the client type | |
| [MaaAssistantArknights](https://github.com/MaaAssistantArknights/MaaAssistantArknights) | v6.23.5 | `include/AsstCaller.h`, `src/MaaCore/Common/AsstTypes.h`, `AsstMsg.h` | `crates/maacpfs-core/src/lib.rs`, `crates/maacpfs/src/protocol.rs`: the public interface of MaaCore | AGPL-3.0-only |
| [maa-webui](https://github.com/gypsyzz/maa-webui) | `db9bbbd` | `docs/DESIGN.md`, `maa_webui/runner.py` | the behaviour of a run: stop, pause, output | AGPL-3.0 |

MaaCore itself is not part of this repository.
