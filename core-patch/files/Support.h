#pragma once

#include <string>
#include <vector>

#include <meojson/json.hpp>

#include "Common/AsstBattleDef.h"

// The support unit that 自动编队 borrows in an operator's place (BattleFormationTask::_run, the one group that is left
// without an operator). MaaCore compares a unit's 精英 stage, level, skill level and module with what a RequiredOper
// asks (add_support_unit_from_support_list, SupportList::select_skill and select_module), but fills in the name and the
// skill alone, so a unit of any stage and level is taken (MAA #16468). Here the 作业's requirement of the operator is
// filled in, and the search says in the log what it looks for and how it ended.
namespace asst::maacpfs
{
// `unit` with what the 作业 asks of `oper`. With 忽略干员属性要求 only the 精英 stage, as for the player's own operators.
battle::RequiredOper asked_of_support(battle::RequiredOper unit, const battle::OperUsage& oper, bool ignore_requirements);

// A line about the search, as the details of `info` (the task's basic_info_with_what("MaaCPFSLine")) and in MaaCore's
// log. `borrowed`: null before the search; afterwards the unit's name, empty when none was found.
json::value support_line(json::value info, const std::vector<battle::RequiredOper>& asked, const std::string* borrowed);
}
