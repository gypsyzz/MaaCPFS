#pragma once

#include <cstdint>
#include <string>

#include "Task/ProcessTask.h"

// MaaCPFS's part of MaaCore (docs/SPEC.md, section 9 of the MaaCPFS repository): 合成数量 (crafting a number of the
// opened material), 库存合成 (crafting items up to their targets, dual chips in a factory), the look before a task
// that closes a popup left open, the purchases in 情报凭证区 of 凭证交易所, and what a borrowed support unit is asked
// (Support.h). It lives in this folder; MaaCore's own files change in four places only:
//   - CustomTask::register_task_plugins gives MiniGame@MaterialSynthesis@Begin to our plugin when the task's params
//     carry `maacpfs` (claims_crafting, register_crafting); without it MaaCore's own plugin runs as before;
//   - InfrastAbstractTask::read_facility_number passes its reading through room_label;
//   - DepotImageAnalyzer keeps the items it recognised but could not read the number of (get_unread_item_ids), which it
//     otherwise only leaves out of its result, and reads a number again whose box is out of line with the others of the
//     page (DepotLabels.h);
//   - BattleFormationTask::_run asks of the support unit it borrows what the 作业 asks of the operator
//     (asked_of_support), and says what it looks for and how the search ended (support_line).
namespace asst::maacpfs
{
// The number of this patch, which the exported AsstMaaCPFSPatch gives. MaaCore as MAA publishes it has no such
// function, which tells the MaaCPFS worker that the crafting functions are not there.
inline constexpr uint32_t PatchNumber = 1;

// What this library can do, as a number that only grows and never starts again with a new MAA release, which the
// exported AsstMaaCPFSLevel gives: the program asks it before it uses something that not every library of ours has.
// The libraries for MAA v6.23.5 had no such function; for them it is their patch number, 1 to 5. Raise it with every
// change that the program has to know about.
inline constexpr uint32_t FeatureLevel = 6;

// A Custom task's entry that our crafting takes: MiniGame@MaterialSynthesis@Begin with params.maacpfs.
bool claims_crafting(const std::string& task_name, const json::value& params);

// Registers our plugin on the Custom task. False, with the reason in the log, when params.maacpfs makes no sense: the
// task is then refused, never run as MaaCore's own crafting instead.
bool register_crafting(ProcessTask& task, const json::value& params);

// What the Custom task is told to run in place of a crafting that register_crafting refused: a name no resource has,
// so that CustomTask::set_params fails on it ("task not found") as it does on any unknown task.
inline constexpr const char* RefusedTask = "MaaCPFS-Refused";

// While one of our crafts runs, a reading of the label above an operator card that is no room of the base comes back
// empty, which is MaaCore's own "not stationed"; otherwise the reading as it is. See Rooms.cpp.
std::string room_label(std::string label);

// Marks the thread as running one of our crafts while it exists (room_label).
class CraftScope
{
public:
    CraftScope();
    ~CraftScope();
    CraftScope(const CraftScope&) = delete;
    CraftScope& operator=(const CraftScope&) = delete;
};
}
