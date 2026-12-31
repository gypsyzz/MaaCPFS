#include "Support.h"

#include <algorithm>

#include "Utils/Logger.hpp"

asst::battle::RequiredOper
    asst::maacpfs::asked_of_support(battle::RequiredOper unit, const battle::OperUsage& oper, bool ignore_requirements)
{
    const battle::OperatorRequirements& asked = oper.requirements;
    unit.elite = std::clamp(asked.elite, 0, 2);
    if (ignore_requirements) {
        return unit;
    }
    unit.level = std::clamp(asked.level, 0, 90);
    if (unit.skill != 0) {
        unit.skill_level = std::clamp(asked.skill_level, 0, 10);
    }
    // The 作业's numbers are OperModule's: 0 no module, 1 to 5 the modules; -1 asks for none in particular.
    if (asked.module >= 0 && asked.module <= 5) {
        unit.module = static_cast<battle::OperModule>(asked.module);
    }
    return unit;
}

json::value asst::maacpfs::support_line(
    json::value info,
    const std::vector<battle::RequiredOper>& asked,
    const std::string* borrowed)
{
    std::string text = "support unit: ";
    std::string level = "INFO";
    if (borrowed == nullptr) {
        // MaaCore looks for the first three of a group.
        std::string names;
        for (const battle::RequiredOper& unit : asked | std::views::take(3)) {
            names += (names.empty() ? "" : " / ") + unit.name;
            if (unit.elite > 0 || unit.level > 0) {
                names += " 精" + std::to_string(unit.elite);
            }
            if (unit.level > 0) {
                names += " Lv." + std::to_string(unit.level);
            }
        }
        text += "looking for " + (names.empty() ? std::string("any") : names);
    }
    else if (borrowed->empty()) {
        level = "WARN";
        text += "none that meets the 作业 was found, also after refreshing the list";
    }
    else {
        text += *borrowed + " borrowed";
    }

    if (level == "WARN") {
        Log.warn("MaaCPFS |", text);
    }
    else {
        Log.info("MaaCPFS |", text);
    }
    info["details"] = json::object {
        { "level", level },
        { "text", text },
    };
    return info;
}
