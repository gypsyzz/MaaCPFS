#include "MaaCPFS.h"

#include <array>
#include <cmath>
#include <set>

#include "AsstPort.h"
#include "Config/Miscellaneous/ItemConfig.h"
#include "CraftPlugin.h"
#include "Task/Infrast/InfrastProcessingTask.h"
#include "Tasks.h"
#include "Utils/Logger.hpp"

extern "C" uint32_t ASSTAPI AsstMaaCPFSPatch();

uint32_t ASSTAPI AsstMaaCPFSPatch()
{
    return asst::maacpfs::PatchNumber;
}

extern "C" uint32_t ASSTAPI AsstMaaCPFSLevel();

uint32_t ASSTAPI AsstMaaCPFSLevel()
{
    return asst::maacpfs::FeatureLevel;
}

// params.maacpfs of a Custom task with MiniGame@MaterialSynthesis@Begin, checked strictly: anything that does not fit
// refuses the task, never guessed.
//   {"count": N}                    合成数量: N units of the opened material, 1 to 999
//   {"clear": true}                 the look before a task (since patch 5): on a page without a back arrow, the X of
//                                   a popup left open is tapped; nothing else is done and nothing is crafted
//   {"shop": {                      情报凭证区 of 凭证交易所 (since level 6): everything in stock is bought, the most
//       "skip": ["<part of a name>", ...],   of each; not the items whose name holds one of these (up to 32, optional)
//       "dry": false                optional, for checks on a device: opened and read, nothing bought
//   }}
//   {"stock": {                     库存合成
//       "items": {"<id>": {"kind": "gold" | "purple" | "elite" | "skill" | "dualchip" | "other",
//                          "recipe": {"<ingredient id>": <amount>, ...}}, ...},
//                                   every item the wants reach through recipes; up to 4 ingredients of 1 to 99, each an
//                                   item too; a dualchip's recipe is its 芯片组 and 芯片助剂 (32001). gold, purple and
//                                   elite (a 精英材料 below purple, since patch 4; a library before it refuses the
//                                   name) are all found in the workshop's 精英材料 list and treated alike
//       "wants": [{"id": "<id>", "target": <1 to 9999>}, ...],
//                                   in the order to craft; gold, purple, elite, skill or dualchip, each once
//       "bonus_only": false,        optional: a unit is crafted only while the recipe page shows a byproduct bonus
//                                   for the stationed operator (since patch 4; a library before it refuses the key)
//       "dry": false,               optional, for checks on a device: opened and recognised, nothing crafted
//       "factory_waits": [<ms a unit>, <ms more>]
//                                   optional, for tests: the wait for dual chips instead of 1000 and 3000
//   }}
namespace
{
constexpr size_t ItemsMax = 160;
constexpr size_t WantsMax = 64;
constexpr size_t IngredientsMax = 4;
constexpr size_t SkipsMax = 32;
constexpr std::array<std::string_view, 8> DualChips { "3213", "3223", "3233", "3243", "3253", "3263", "3273", "3283" };

std::optional<int> whole(const json::value& value, int least, int most)
{
    if (!value.is_number()) {
        return std::nullopt;
    }
    const double number = value.as_double();
    if (number != std::floor(number) || number < least || number > most) {
        return std::nullopt;
    }
    return static_cast<int>(number);
}

bool is_id(const std::string& id)
{
    if (id.empty() || id.size() > 15) {
        return false;
    }
    for (const char character : id) {
        const bool fits = (character >= '0' && character <= '9') || (character >= 'A' && character <= 'Z') ||
                          (character >= 'a' && character <= 'z') || character == '_';
        if (!fits) {
            return false;
        }
    }
    return true;
}

bool only_keys(const json::object& object, std::set<std::string> keys, std::string& problem, std::string_view where)
{
    for (const auto& [key, value] : object) {
        if (!keys.contains(key)) {
            problem = std::string(where) + " has an unknown key " + key;
            return false;
        }
    }
    return true;
}

std::optional<asst::maacpfs::CraftSettings> read_stock(const json::value& value, std::string& problem)
{
    using namespace asst::maacpfs;
    CraftSettings settings;
    if (!value.is_object()) {
        problem = "stock is not an object";
        return std::nullopt;
    }
    const json::object& stock = value.as_object();
    if (!only_keys(stock, { "items", "wants", "bonus_only", "dry", "factory_waits" }, problem, "stock")) {
        return std::nullopt;
    }
    if (!stock.contains("items") || !stock.at("items").is_object()) {
        problem = "stock.items is not an object";
        return std::nullopt;
    }
    const json::object& items = stock.at("items").as_object();
    if (items.empty() || items.size() > ItemsMax) {
        problem = "stock.items has no items or too many";
        return std::nullopt;
    }
    static const std::set<std::string> Kinds { "gold", "purple", "elite", "skill", "dualchip", "other" };
    for (const auto& [id, item_value] : items) {
        const std::string where = "stock.items." + id;
        if (!is_id(id) || !item_value.is_object()) {
            problem = where + " is not an item";
            return std::nullopt;
        }
        const json::object& item = item_value.as_object();
        if (!only_keys(item, { "kind", "recipe" }, problem, where)) {
            return std::nullopt;
        }
        PlanItem planned;
        planned.id = id;
        if (!item.contains("kind") || !item.at("kind").is_string() || !Kinds.contains(item.at("kind").as_string())) {
            problem = where + ".kind is not one of gold, purple, elite, skill, dualchip, other";
            return std::nullopt;
        }
        planned.kind = item.at("kind").as_string();
        if (item.contains("recipe")) {
            if (!item.at("recipe").is_object() || item.at("recipe").as_object().size() > IngredientsMax) {
                problem = where + ".recipe is not an object of up to 4 ingredients";
                return std::nullopt;
            }
            for (const auto& [ingredient, amount] : item.at("recipe").as_object()) {
                const auto count = whole(amount, 1, 99);
                if (!is_id(ingredient) || !items.contains(ingredient) || !count) {
                    problem = where + ".recipe." + ingredient + " is not an item of the plan with an amount of 1 to 99";
                    return std::nullopt;
                }
                planned.recipe.push_back({ ingredient, *count });
            }
        }
        if (planned.kind == "dualchip") {
            const bool known = std::find(DualChips.begin(), DualChips.end(), id) != DualChips.end();
            const bool catalyst = std::any_of(planned.recipe.begin(), planned.recipe.end(), [](const Ingredient& part) {
                return part.id == "32001";
            });
            if (!known || planned.recipe.size() != 2 || !catalyst) {
                problem = where + " is not a dual chip with a recipe of its 芯片组 and 32001";
                return std::nullopt;
            }
        }
        settings.items.push_back(std::move(planned));
    }
    if (!stock.contains("wants") || !stock.at("wants").is_array()) {
        problem = "stock.wants is not an array";
        return std::nullopt;
    }
    const json::array& wants = stock.at("wants").as_array();
    if (wants.empty() || wants.size() > WantsMax) {
        problem = "stock.wants has no wants or too many";
        return std::nullopt;
    }
    std::set<std::string> wanted;
    for (const json::value& want_value : wants) {
        if (!want_value.is_object() || !want_value.contains("id") || !want_value.at("id").is_string() ||
            !want_value.contains("target")) {
            problem = "a want is not {id, target}";
            return std::nullopt;
        }
        if (!only_keys(want_value.as_object(), { "id", "target" }, problem, "a want")) {
            return std::nullopt;
        }
        const std::string id = want_value.at("id").as_string();
        const auto target = whole(want_value.at("target"), 1, 9999);
        const auto item = std::find_if(settings.items.begin(), settings.items.end(), [&](const PlanItem& planned) {
            return planned.id == id;
        });
        if (item == settings.items.end() || item->kind == "other" || !target || !wanted.insert(id).second) {
            problem = "the want " + id + " is not a gold, purple, elite, skill or dualchip item of the plan, once, "
                                         "with a target of 1 to 9999";
            return std::nullopt;
        }
        settings.wants.push_back({ id, *target });
    }
    if (stock.contains("bonus_only")) {
        if (!stock.at("bonus_only").is_boolean()) {
            problem = "stock.bonus_only is not true or false";
            return std::nullopt;
        }
        settings.bonus_only = stock.at("bonus_only").as_boolean();
    }
    if (stock.contains("dry")) {
        if (!stock.at("dry").is_boolean()) {
            problem = "stock.dry is not true or false";
            return std::nullopt;
        }
        settings.dry = stock.at("dry").as_boolean();
    }
    if (stock.contains("factory_waits")) {
        const json::value& waits = stock.at("factory_waits");
        const auto unit = waits.is_array() && waits.as_array().size() == 2 ? whole(waits.as_array()[0], 0, 600000)
                                                                            : std::nullopt;
        const auto margin = unit ? whole(waits.as_array()[1], 0, 600000) : std::nullopt;
        if (!unit || !margin) {
            problem = "stock.factory_waits is not [ms a unit, ms more]";
            return std::nullopt;
        }
        settings.factory_unit_ms = *unit;
        settings.factory_margin_ms = *margin;
    }
    return settings;
}

std::optional<asst::maacpfs::CraftSettings> read_shop(const json::value& value, std::string& problem)
{
    asst::maacpfs::CraftSettings settings;
    settings.shop.on = true;
    if (!value.is_object() || !only_keys(value.as_object(), { "skip", "dry" }, problem, "shop")) {
        problem = problem.empty() ? "shop is not an object" : problem;
        return std::nullopt;
    }
    const json::object& shop = value.as_object();
    if (shop.contains("skip")) {
        if (!shop.at("skip").is_array() || shop.at("skip").as_array().size() > SkipsMax) {
            problem = "shop.skip is not a list of up to 32 names";
            return std::nullopt;
        }
        for (const json::value& word : shop.at("skip").as_array()) {
            if (!word.is_string() || word.as_string().empty() || word.as_string().size() > 60) {
                problem = "shop.skip holds something that is no name";
                return std::nullopt;
            }
            settings.shop.skip.push_back(word.as_string());
        }
    }
    if (shop.contains("dry")) {
        if (!shop.at("dry").is_boolean()) {
            problem = "shop.dry is not true or false";
            return std::nullopt;
        }
        settings.shop.dry = shop.at("dry").as_boolean();
    }
    return settings;
}

std::optional<asst::maacpfs::CraftSettings> read_settings(const json::value& value, std::string& problem)
{
    if (!value.is_object()) {
        problem = "not an object";
        return std::nullopt;
    }
    const json::object& object = value.as_object();
    if (!only_keys(object, { "count", "stock", "clear", "shop" }, problem, "params.maacpfs")) {
        return std::nullopt;
    }
    if (object.size() != 1) {
        problem = "needs one of count, stock, clear and shop";
        return std::nullopt;
    }
    if (object.contains("shop")) {
        return read_shop(object.at("shop"), problem);
    }
    if (object.contains("clear")) {
        if (!object.at("clear").is_boolean() || !object.at("clear").as_boolean()) {
            problem = "clear is not true";
            return std::nullopt;
        }
        asst::maacpfs::CraftSettings settings;
        settings.clear = true;
        return settings;
    }
    if (object.contains("count")) {
        const auto count = whole(object.at("count"), 1, 999);
        if (!count) {
            problem = "count is not a whole number from 1 to 999";
            return std::nullopt;
        }
        asst::maacpfs::CraftSettings settings;
        settings.count = *count;
        return settings;
    }
    return read_stock(object.at("stock"), problem);
}
}

bool asst::maacpfs::claims_crafting(const std::string& task_name, const json::value& params)
{
    return task_name == "MiniGame@MaterialSynthesis@Begin" && params.is_object() && params.contains("maacpfs");
}

bool asst::maacpfs::register_crafting(ProcessTask& task, const json::value& params)
{
    std::string problem;
    auto settings = read_settings(params.at("maacpfs"), problem);
    if (!settings) {
        Log.error("MaaCPFS | params.maacpfs refused:", problem);
        return false;
    }
    task.register_plugin<CraftPlugin>(std::move(*settings))->set_retry_times(0);
    return true;
}

// The plugin -----------------------------------------------------------------------------------------------------

asst::maacpfs::CraftPlugin::CraftPlugin(
    const AsstCallback& callback,
    Assistant* inst,
    std::string_view task_chain,
    CraftSettings settings) :
    AbstractTaskPlugin(callback, inst, task_chain),
    m_settings(std::move(settings)),
    m_prefix(
        m_settings.shop.on ? "certificate shop"
        : m_settings.clear ? "before the task"
        : m_settings.count > 0 ? "synthesis count"
                               : "stock crafting")
{
}

bool asst::maacpfs::CraftPlugin::verify(AsstMsg msg, const json::value& details) const
{
    if (msg != AsstMsg::SubTaskStart || details.get("subtask", std::string()) != "ProcessTask") {
        return false;
    }
    return details.get("details", "task", "") == "MiniGame@MaterialSynthesis@Begin";
}

bool asst::maacpfs::CraftPlugin::_run()
{
    LogTraceFunction;
    if (need_exit()) {
        return false;
    }
    std::vector<std::pair<std::string, std::string>> finds;
    for (const Want& want : m_settings.wants) {
        const PlanItem* item = plan_item(want.id);
        const std::string& name = ItemData.get_item_name(want.id);
        if (item != nullptr && item->kind != "dualchip" && !name.empty()) {
            finds.emplace_back(want.id, name);
        }
    }
    if (!add_tasks(finds)) {
        if (m_settings.shop.on) {
            say("ERROR", "MaaCore refused MaaCPFS's tasks (see its log); nothing is bought");
        }
        else if (!m_settings.clear) {
            say("ERROR", "MaaCore refused MaaCPFS's tasks (see its log); nothing is crafted");
        }
        return false;
    }
    if (m_settings.clear) {
        return run_clear();
    }
    if (m_settings.shop.on) {
        return run_shop();
    }
    InfrastProcessingTask processing(m_callback, m_inst, m_task_chain);
    processing.set_task_id(m_task_id);
    m_processing = &processing;
    m_operator_initialized = false;
    const bool done = m_settings.count > 0 ? run_count() : run_stock();
    m_processing = nullptr;
    return done;
}

bool asst::maacpfs::CraftPlugin::run_count()
{
    const int target = m_settings.count;
    say("INFO", "crafting " + std::to_string(target) + " of the opened material, in batches read back from the page");
    if (!detect_task("MiniGame@MaterialSynthesis@Workshop")) {
        if (need_exit()) {
            say("WARN", "cancelled after 0/" + std::to_string(target));
            return false;
        }
        say("WARN", "stopped after 0/" + std::to_string(target) + ": the workshop page was not recognised");
        return false;
    }
    const Result result = craft_opened(target, {});
    const std::string done = std::to_string(m_craft.crafted) + "/" + std::to_string(target);
    if (result == Result::Cancelled || need_exit()) {
        say("WARN", "cancelled after " + done);
        return false;
    }
    say_stop_detail();
    const std::string reason = end_reason(result);
    if (reason.empty()) {
        say("INFO", "done: crafted " + done);
    }
    else {
        say("WARN", "stopped after " + done + ": " + reason);
    }
    return result == Result::Completed;
}

// Lines ----------------------------------------------------------------------------------------------------------

void asst::maacpfs::CraftPlugin::say(std::string_view level, const std::string& text, json::value crafted)
{
    const std::string line = m_prefix + ": " + text;
    if (level == "ERROR") {
        Log.error("MaaCPFS |", line);
    }
    else if (level == "WARN") {
        Log.warn("MaaCPFS |", line);
    }
    else {
        Log.info("MaaCPFS |", line);
    }
    json::object details {
        { "level", std::string(level) },
        { "text", line },
    };
    if (!crafted.is_null()) {
        details["crafted"] = std::move(crafted);
    }
    json::value info = basic_info_with_what("MaaCPFSLine");
    info["details"] = std::move(details);
    callback(AsstMsg::SubTaskExtraInfo, info);
}

std::string asst::maacpfs::CraftPlugin::name_of(const std::string& id) const
{
    const std::string& name = ItemData.get_item_name(id);
    return name.empty() ? id : name;
}

bool asst::maacpfs::CraftPlugin::wait_ms(long milliseconds)
{
    return sleep(static_cast<unsigned>(std::max(milliseconds, 0L))) && !need_exit();
}
