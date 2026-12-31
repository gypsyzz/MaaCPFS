# The patch to MaaCore

MaaCrossPlatform's crafting functions (合成数量 and 库存合成, with 双芯片), its look before a task, 紫票商店 (the
purchases in 情报凭证区) and what 自动编队 asks of a borrowed support unit are code inside MaaCore.
This folder holds that code and the few lines it changes in MAA's own files, to be put on each MAA release and built with
MAA's own build setup. The design is in `docs/SPEC.md`, section 9; what each published patch number brought, and the
level, are in `docs/maa-patches.en.md` (Chinese: `docs/maa-patches.md`).

| Part | Content |
|---|---|
| `files/` | our C++ files, copied to `src/MaaCore/Task/MaaCPFS/` of MAA's source |
| `patches/maacore.patch` | 67 added lines in `CustomTask.cpp`, `InfrastAbstractTask.cpp`, `BattleFormationTask.cpp` and `DepotImageAnalyzer` |
| `base` | the MAA release the patch was last written against; it may be one of MAA's pre-releases |
| `apply.sh` | puts both on an MAA source folder |
| `may-publish.sh` | whether a library with this patch number may be published |

Our code runs only for a `Custom` task with `MiniGame@MaterialSynthesis@Begin` whose params carry `maacpfs`. Of the
other tasks, MAA's own crafting included, two differ: 仓库识别, where `files/DepotLabels.cpp` checks where it reads the
numbers, and 自动编队 of 自动战斗, where `files/Support.cpp` asks of a borrowed support unit what the 作业 asks. The library exports `AsstMaaCPFSPatch()`, the number of
the patch, which MAA's own library does not have. The number is `PatchNumber` in `files/MaaCPFS.h`: raise it with every change
that is published, and set it back to 1 when `base` moves to another MAA release. Move `base` before the first library for
that release is published: the updater takes the highest number of a release, so a library published for it with the old
number would hide the ones numbered from 1. `may-publish.sh`, which `core.yml` runs before it builds anything to publish,
refuses that, and a number lower than one already published.

The library also exports `AsstMaaCPFSLevel()`, what it can do: `FeatureLevel` in `files/MaaCPFS.h`, a number that only
grows and is never set back, also not when `base` moves. Raise it with every change that the program has to know
about: the program asks it before it uses something that not every library of ours has. The libraries for MAA v6.23.5
had no such function, and for them the level is their patch number, 1 to 5; patch 1 for v6.24.0-beta.1, the first
with the function, has 6.

`base` is also the MaaCore the program installs while MAA's stable release is older than it, as it is when `base` is
one of MAA's pre-releases; the program follows no later pre-release by itself (`docs/logic/updates.md`, U4).

## Building it on Linux (x86-64)

As `.github/workflows/core.yml` does, with Python 3, CMake 3.28 or later and Ninja (MAA's dependency package brings
its own compiler):

```sh
git clone --depth 1 --branch "$(cat core-patch/base)" https://github.com/MaaAssistantArknights/MaaAssistantArknights maa
git -C maa submodule update --init --depth 1 src/MaaUtils
core-patch/apply.sh maa
cd maa
python3 tools/maadeps-download.py x64-linux
cmake --preset linux-publish-x64 -DMAA_HASH_VERSION="$(cat ../core-patch/base)" -DINSTALL_RESOURCE=OFF -DINSTALL_PYTHON=OFF
cmake --build --preset linux-publish-x64 --target MaaCore
cmake --install build --config RelWithDebInfo --prefix install
```

`install/libMaaCore.so` then takes the place of the one in MAA's package of the same release; MAA's other libraries
stay as they are. `maacpfs core install/libMaaCore.so` shows its version and the patch number.

## Credits

`files/Craft.cpp` carries MaaCore's `MaterialSynthesisTaskPlugin::synthesize_material` and its helpers, and
`files/DualChip.cpp` follows MaaCore's `OperProgressProcessTask`, both from MaaAssistantArknights (AGPL-3.0).
