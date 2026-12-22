# Credits

MaaCrossPlatform is built on the work of the [MAA team](https://github.com/MaaAssistantArknights) and its contributors. It is not made by them.

| From | Commit | Files there | Used here | Licence |
|---|---|---|---|---|
| [maa-cli](https://github.com/MaaAssistantArknights/maa-cli) | `746071e` | `crates/maa-cli/src/run/callback/mod.rs` | `crates/maacpfs/src/lines.rs`: which callback gives which log line, and the wording (ported) | AGPL-3.0-only |
| | | `crates/maa-cli/src/run/callback/summary.rs` | `crates/maacpfs/src/summary.rs`: the summary of a run (ported) | |
| | | `crates/maa-cli/src/run/mod.rs`, `config/asst.rs`, `config/task/mod.rs` | `crates/maacpfs/src/worker.rs`, `prepare.rs`: the order of the calls, the resource folders, the params that depend on the client type | |
| [MaaAssistantArknights](https://github.com/MaaAssistantArknights/MaaAssistantArknights) | v6.23.5 | `include/AsstCaller.h`, `src/MaaCore/Common/AsstTypes.h`, `AsstMsg.h` | `crates/maacpfs-core/src/lib.rs`, `crates/maacpfs/src/protocol.rs`: the public interface of MaaCore | AGPL-3.0-only |
| | | `src/MaaCore/Task/MiniGame/MaterialSynthesisTaskPlugin.cpp`, `Task/Miscellaneous/OperProgressProcessTask.cpp`, `resource/tasks/` | `core-patch/files/Craft.cpp` (MaaCore's `synthesize_material` and its helpers, copied and changed), `DualChip.cpp` (modelled on `manufacture_dual_chip`, `record_factory_state`, `restore_factory_state`), `Tasks.cpp` (the regions and templates of MaaCore's tasks) | |
| | | `src/MaaCore/Controller/PlayToolsController.cpp` | `crates/maacpfs/src/server/playcover.rs`: the protocol of MaaTools (written again from it) | |
| [maa-webui](https://github.com/gypsyzz/maa-webui) | `db9bbbd` | `docs/DESIGN.md`, `maa_webui/runner.py` | the behaviour of a run: stop, pause, output | AGPL-3.0 |
| | `b6860ea` | `native/synthesis_count.c`, `stock_craft.c`, `dual_chip.c`, `synthesis_tasks.json`, `maa_webui/stock.py` | `core-patch/files/`: the crafting logic of maa-webui's preloaded hook, its tasks and the list search, ported to C++ | |
| | `c9ad2f5` (branch `add-user`) | `maa_webui/catalog/`, `store.py`, `guards.py`, `catalog.py`, `adduser.py`, `setup.py` | `crates/maacpfs/catalog/` as it is; `crates/maacpfs/src/server/`: the settings and the task list, the request guards, the catalog's loading, a user added by name, ported to Rust | |

MaaCore itself is not part of this repository; `core-patch/` holds only our changes to it.
