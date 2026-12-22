#pragma once

#include <string>
#include <utility>
#include <vector>

namespace asst::maacpfs
{
// Adds our tasks to MaaCore's task data: the page readings and the navigation (Tasks.cpp), and for each item of
// `items` (its id and its name as the client shows it) the task that finds its row in the workshop's list
// (find_task_name). One lazy_parse, after which MaaCore builds its tasks again on their next use, as its own roguelike
// code does. They use MaaCore's own templates only. False when MaaCore refused them (see its log).
bool add_tasks(const std::vector<std::pair<std::string, std::string>>& items);

std::string find_task_name(const std::string& id);
}
