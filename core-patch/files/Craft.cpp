#include "CraftPlugin.h"

#include <algorithm>
#include <cctype>
#include <charconv>

#include "Config/Miscellaneous/ItemConfig.h"
#include "MaaCPFS.h"
#include "Controller/Controller.h"
#include "Task/Infrast/InfrastProcessingTask.h"
#include "Task/ProcessTask.h"
#include "Utils/Logger.hpp"
#include "Vision/Miscellaneous/MaterialSynthesisImageAnalyzer.h"
#include "Vision/RegionOCRer.h"

// The count logic: crafts N units of the opened material (depth 0), whatever the game's 需加工 number or 已满足 badge
// say, with ingredients crafted on the way. It is MaaCore's MaterialSynthesisTaskPlugin::synthesize_material (v6.23.5)
// with the changes of maa-webui's preloaded hook (DESIGN 7.1) written in:
//   - the game's number is not read: the plugin's own steps (operator choice, overload check) deal with one unit,
//     and the batch is made in the last step before 加工 (start_craft, raise_count), from what is read on the page;
//   - at depth 0 the recipe is done once N units are crafted; deeper, once it has made one batch, so entering an
//     ingredient's recipe crafts one batch of it and returns to the parent;
//   - the ingredients are made ready before each batch (prepare_ingredients): a grey 去查看 label ends the run, a
//     yellow 可加工 one is entered and one batch of it crafted one level down, until none is yellow;
//   - the look for 超负荷加工 before choosing an operator takes 2 looks; the last one before 加工 takes 2 only when the
//     page read morale left >= the cost of the unit, else 6;
//   - never a unit with the operator slot empty or overloaded;
//   - 库存合成 with bonus_only: never a unit while the page shows no byproduct bonus for the stationed operator
//     (bonus_shown). The operator kept from the recipe before is then replaced once by MaaCore's choice for this
//     recipe; with still no bonus the item ends (Stop::NoBonus);
//   - each batch of the opened material refills the operation budget, so a long run is not cut off while a loop
//     without progress still ends.

namespace
{
constexpr int MaxMaterialDepth = 8;
constexpr int MaxMaterialOperations = 64;
// An operator's morale is at most 24; a reading above that is a misreading.
constexpr int MoraleMax = 24;
// Failed page readings (each after one retry) after which the rest of the run crafts one unit per press.
constexpr int ReadingFailuresMax = 2;
// Units of one ingredient crafted for one unit of its parent before giving up: recipes need single-digit amounts, so
// an ingredient still short after this many is not getting closer.
constexpr int IngredientCraftsMax = 9;
// Looks for the screens after 开始加工 (获得物资, then the workshop page): MaaCore's own 4 were not always enough (2 of
// 56 crafts needed the last one on a device), so about 30 s, as maa-webui's longer waits.
constexpr int ObtainRetries = 40;
// 副产品产出概率 on a recipe page, at 1280x720: "0%" with the slot empty, "10%" with an operator whose skill does not
// apply to the recipe, and "10% +8%" with one whose skill does: the bonus is green (142, 193, 34), 230 to 270 such
// pixels on a device, none without a bonus. Only the part of the box where the bonus stands is looked at.
constexpr int BonusLeft = 848;
constexpr int BonusTop = 232;
constexpr int BonusWidth = 98;
constexpr int BonusHeight = 52;
constexpr int BonusPixelsMin = 40;
// Looks before the page counts as showing no bonus, and the wait between them: the number follows a change of operator
// or recipe a moment later.
constexpr int BonusLooks = 3;
// Looks at the recipe on the page before it counts as not recognised, or as another item than the expected one.
constexpr int RecipeLooks = 3;
// Popups closed in a row by close_popups: one can lie on another; more than these is not a popup left open.
constexpr int PopupCloses = 3;
constexpr unsigned BonusLookDelay = 400;

const std::string Prefix = "MiniGame@MaterialSynthesis@";
const std::string TaskWorkshop = Prefix + "Workshop";
const std::string TaskNoOperator = Prefix + "NoOperator";
const std::string TaskLowMood = Prefix + "LowMood";
const std::string TaskIncrease = Prefix + "Increase";
const std::string TaskDecrease = Prefix + "Decrease";
const std::string TaskHasParent = Prefix + "HasParent";
const std::string TaskObtain = Prefix + "Obtain";
const std::string TaskOpenOperatorList = Prefix + "OpenOperatorList";
const std::string TaskReturnFromOperatorList = Prefix + "ReturnFromOperatorList";

// Ours (Tasks.cpp).
const std::string TaskStart = "MaaCPFSSynthesisStart";
const std::string TaskFewest = "MaaCPFSSynthesisFewest";
const std::string ReadCount = "MaaCPFSSynthesisCount";
const std::string ReadMoraleCost = "MaaCPFSSynthesisMoraleCost";
const std::string ReadMoneyCost = "MaaCPFSSynthesisMoneyCost";
const std::string ReadMorale = "MaaCPFSSynthesisMorale";

std::string available_task(int ingredient)
{
    return Prefix + "Ingredient" + std::to_string(ingredient) + "Available";
}

std::string unavailable_task(int ingredient)
{
    return Prefix + "Ingredient" + std::to_string(ingredient) + "Unavailable";
}

// Where the ingredient labels sit on the page.
std::string position_name(int ingredient)
{
    switch (ingredient) {
    case 1:
        return "top";
    case 2:
        return "lower left";
    case 3:
        return "lower right";
    default:
        return "?";
    }
}

std::string depth_text(int depth)
{
    if (depth == 0) {
        return "depth 0 (the opened material)";
    }
    return "depth " + std::to_string(depth) + " (" + std::to_string(depth) + " level" + (depth == 1 ? "" : "s") +
           " below the opened material)";
}
}

asst::maacpfs::CraftPlugin::Result
    asst::maacpfs::CraftPlugin::craft_opened(int target, const std::string& expected, bool bonus_only)
{
    m_craft = Craft {};
    m_craft.target = target;
    m_craft.expected = expected;
    m_craft.bonus_only = bonus_only;
    m_craft.budget = MaxMaterialOperations;
    m_craft.budget_full = MaxMaterialOperations;
    CraftScope scope;
    return synthesize(0, 0);
}

asst::maacpfs::CraftPlugin::Result asst::maacpfs::CraftPlugin::synthesize(int depth, int position)
{
    if (need_exit()) {
        return Result::Cancelled;
    }
    if (m_craft.stop != Stop::None) {
        return m_craft.stop_result;
    }
    Frame frame;
    frame.depth = depth;
    frame.position = position;
    Result result = synthesize_frame(frame);
    if (m_craft.stop != Stop::None && result != Result::Cancelled) {
        result = m_craft.stop_result;
    }
    return result;
}

asst::maacpfs::CraftPlugin::Result asst::maacpfs::CraftPlugin::synthesize_frame(Frame& frame)
{
    const int depth = frame.depth;
    if (depth >= MaxMaterialDepth || m_craft.budget <= 0) {
        Log.warn("MaaCPFS | recursion limit reached", depth, m_craft.budget);
        return Result::InsufficientResources;
    }
    if (!detect_task(TaskWorkshop)) {
        return need_exit() ? Result::Cancelled : Result::NavigationFailed;
    }

    const auto first_material_id = recognize_material(depth == 0 ? m_craft.expected : std::string());
    if (!first_material_id) {
        return Result::Unsupported;
    }
    const std::string material_id = *first_material_id;
    if (depth == 0 && !m_craft.expected.empty() && material_id != m_craft.expected) {
        // 库存合成: never a unit of another material than the plan's item.
        say("WARN", "the opened recipe is " + material_id + ", not the planned " + m_craft.expected +
                        "; nothing is crafted here");
        return Result::Unsupported;
    }
    frame.item = material_id;
    const auto material_rarity = ItemData.get_item_rarity(material_id);
    if (!material_rarity) {
        Log.warn("MaaCPFS | material rarity is not in item config", material_id);
        return Result::Unsupported;
    }
    if (!m_craft.stack.emplace(material_id).second) {
        Log.warn("MaaCPFS | recipe cycle detected", material_id);
        return Result::InsufficientResources;
    }

    Result result = Result::Completed;
    while (!need_exit()) {
        if (m_craft.stop != Stop::None) {
            result = m_craft.stop_result;
            break;
        }
        if (depth == 0 ? m_craft.crafted >= m_craft.target : frame.made > 0) {
            break;
        }
        if (m_craft.budget <= 0) {
            result = Result::InsufficientResources;
            break;
        }
        --m_craft.budget;
        if (!detect_task(TaskWorkshop)) {
            result = Result::NavigationFailed;
            break;
        }
        const auto current_material_id = recognize_material(material_id);
        if (!current_material_id || *current_material_id != material_id) {
            result = Result::Unsupported;
            break;
        }

        if (prepare_ingredients(frame)) {
            result = ended();
            break;
        }
        // An ingredient that has run out and has no recipe of its own (源岩) carries no label, so nothing above saw it.
        // The page says it by its number of units, and 开始加工 is greyed out; pressed all the same, it does nothing.
        if (no_unit_possible()) {
            if (need_exit()) {
                result = Result::Cancelled;
                break;
            }
            stop_run(Stop::RunOut, Result::InsufficientResources, depth, 0);
            result = Result::InsufficientResources;
            break;
        }

        // The operator: MaaCore's own steps. Its look for an empty slot taps it, which opens the operator list.
        const bool operator_missing = run_task(TaskNoOperator, 0);
        const bool mood_insufficient = !operator_missing && run_task(TaskLowMood, 1);
        bool chosen = false;
        if (!m_operator_initialized || operator_missing || mood_insufficient) {
            result = select_operator(material_id, *material_rarity, operator_missing);
            if (result != Result::Completed) {
                break;
            }
            m_operator_initialized = true;
            chosen = true;
        }
        if (need_exit()) {
            result = Result::Cancelled;
            break;
        }

        // 仅在有对应加成干员时加工: the page says whether the stationed operator's skill applies to this recipe. One kept
        // from the recipe before is replaced once, by MaaCore's choice for this one; with still no bonus nothing is
        // crafted here.
        if (m_craft.bonus_only && !bonus_shown()) {
            bool fits = false;
            if (!chosen && !need_exit()) {
                say("INFO", "the stationed operator gives no byproduct bonus for [" + material_id +
                                "]; another one is chosen");
                result = select_operator(material_id, *material_rarity, false);
                if (result != Result::Completed) {
                    break;
                }
                fits = bonus_shown();
            }
            if (need_exit()) {
                result = Result::Cancelled;
                break;
            }
            if (!fits) {
                stop_run(Stop::NoBonus, Result::InsufficientResources, depth, frame.position);
                result = Result::InsufficientResources;
                break;
            }
        }

        // The last look for 超负荷加工 before 加工, for one unit, taken after any change of operator.
        read_unit(frame);
        if (run_task(TaskLowMood, overload_retry(frame, 1, 5))) {
            result = need_exit() ? Result::Cancelled : Result::OperatorUnavailable;
            break;
        }

        if (!start_craft(frame)) {
            result = m_craft.stop != Stop::None ? m_craft.stop_result
                     : need_exit()               ? Result::Cancelled
                                                 : Result::NavigationFailed;
            break;
        }
        if (depth == 0 ? m_craft.crafted >= m_craft.target : frame.made > 0) {
            break;
        }
        Log.info("MaaCPFS | continue current recipe", material_id, m_craft.budget);
    }

    m_craft.stack.erase(material_id);
    if (need_exit()) {
        return Result::Cancelled;
    }
    if (result != Result::Completed) {
        return result;
    }
    if (depth > 0) {
        Log.info("MaaCPFS | return to parent recipe", depth);
        if (!run_task(TaskHasParent)) {
            if (need_exit()) {
                return Result::Cancelled;
            }
            stop_run(Stop::NoParent, Result::NavigationFailed, depth, frame.position);
            return Result::NavigationFailed;
        }
        if (!detect_task(TaskWorkshop)) {
            return need_exit() ? Result::Cancelled : Result::NavigationFailed;
        }
    }
    return Result::Completed;
}

// Gets the ingredients of the current recipe ready for one unit: a grey label ends the run; each yellow one is entered
// and one batch of it crafted one level down, until none is yellow. False when they are ready, true when the run ends
// (its reason is in m_craft, or Stop).
bool asst::maacpfs::CraftPlugin::prepare_ingredients(Frame& frame)
{
    int crafted[3] = { 0, 0, 0 };
    while (true) {
        if (need_exit()) {
            return true;
        }
        for (int ingredient = 1; ingredient <= 3; ++ingredient) {
            if (run_task(unavailable_task(ingredient), 0)) {
                if (need_exit()) {
                    return true;
                }
                // The label also carries an arrow and may open that ingredient's recipe; entering it is not done.
                stop_run(Stop::Grey, Result::InsufficientResources, frame.depth, ingredient);
                return true;
            }
        }
        int entered = 0;
        for (int ingredient = 1; ingredient <= 3 && entered == 0; ++ingredient) {
            if (run_task(available_task(ingredient), 0)) {
                entered = ingredient; // the label was tapped: the page is now that ingredient's recipe
            }
        }
        if (need_exit()) {
            return true;
        }
        if (entered == 0) {
            return false;
        }
        if (crafted[entered - 1] >= IngredientCraftsMax) {
            stop_run(
                Stop::NoProgress,
                Result::InsufficientResources,
                frame.depth,
                entered,
                "still short after " + std::to_string(IngredientCraftsMax) +
                    " batches of it were crafted for one unit of its parent");
            return true;
        }
        ++crafted[entered - 1];
        const Result result = synthesize(frame.depth + 1, entered);
        if (result != Result::Completed) {
            stop_run(Stop::Result, result, frame.depth, entered);
            return true;
        }
        // MaaCore's own check after an ingredient: back on this recipe.
        const auto parent = recognize_material(frame.item);
        if (!parent || *parent != frame.item) {
            if (need_exit()) {
                return true;
            }
            stop_run(Stop::NoParent, Result::NavigationFailed, frame.depth + 1, entered);
            return true;
        }
    }
}

// 加工: one batch, counted when MaaCore saw it through (the obtained-items screen and back to the workshop page), with
// the number read on the page. At depth 0 never more than N in all; deeper, one batch per recipe. Units still wanted
// are N minus the units crafted, at every depth: a recipe below depth 0 makes one batch and returns, so its parent's
// wish is the opened material's; and an ingredient is entered only while short for one unit of its parent (stock s <
// need q), so s + W units never exceed the q * W that W parent units need, as long as a craft yields one unit (MaaCore's
// plugin assumes the same). Never with an empty operator slot or with 超负荷加工 showing: the step before this is the
// overload look for one unit, a raised batch is checked again (raise_count), and the slot is looked at once more here
// (one screenshot; its tap on a match opens the operator list, and the run ends there).
bool asst::maacpfs::CraftPlugin::start_craft(Frame& frame)
{
    if (frame.depth == 0 ? m_craft.crafted >= m_craft.target : frame.made > 0) {
        say("ERROR", "refused to press 加工 at depth " + std::to_string(frame.depth) + ": more than " +
                         std::to_string(m_craft.target) + " in all");
        stop_run(Stop::Refused, Result::NavigationFailed, frame.depth, 0);
        return false;
    }
    if (run_task(TaskNoOperator, 0)) {
        if (!need_exit()) {
            stop_run(Stop::EmptySlot, Result::OperatorUnavailable, frame.depth, 0);
        }
        return false;
    }
    int units = 1;
    const Unit& unit = frame.unit;
    const int wanted = m_craft.target - m_craft.crafted;
    if (wanted > 1 && unit.valid && unit.morale_ok && m_craft.readings) {
        const int most = std::min(unit.morale / unit.cost1, wanted);
        if (most > 1) {
            units = raise_count(frame, most);
            if (units <= 0) {
                return false;
            }
        }
    }
    frame.unit.valid = false; // read again for the next unit
    if (need_exit() || !run_task(TaskStart, 3)) {
        return false;
    }
    // 获得物资, then the workshop page: MaaCore's own chain, looked for longer.
    if (!run_task(TaskObtain, ObtainRetries) || need_exit() || !detect_task(TaskWorkshop)) {
        return false;
    }
    crafted_units(frame, units);
    return true;
}

void asst::maacpfs::CraftPlugin::crafted_units(Frame& frame, int units)
{
    const std::string item = frame.item.empty() ? "?" : frame.item;
    follow_stock(frame.item, units);
    const json::value crafted = json::object {
        { "item", item },
        { "units", units },
        { "depth", frame.depth },
    };
    if (frame.depth == 0) {
        m_craft.crafted += units;
        m_craft.budget = m_craft.budget_full;
        say("INFO",
            "crafted " + std::to_string(units) + " [" + item + "] (" + std::to_string(m_craft.crafted) + "/" +
                std::to_string(m_craft.target) + ")",
            crafted);
        return;
    }
    frame.made += units;
    if (frame.position > 0) {
        say("INFO",
            "crafted " + std::to_string(units) + " [" + item + "] of the " + position_name(frame.position) +
                " ingredient (depth " + std::to_string(frame.depth) + ")",
            crafted);
    }
    else {
        say("INFO",
            "crafted " + std::to_string(units) + " [" + item + "] ingredient" + (units == 1 ? "" : "s") + " (depth " +
                std::to_string(frame.depth) + ")",
            crafted);
    }
}

asst::maacpfs::CraftPlugin::Result asst::maacpfs::CraftPlugin::select_operator(
    const std::string& material_id,
    int material_rarity,
    bool operator_missing)
{
    if (!operator_missing && !run_task(TaskOpenOperatorList)) {
        return need_exit() ? Result::Cancelled : Result::NavigationFailed;
    }
    bool operator_changed = false;
    if (m_processing->select_operator(material_id, material_rarity, operator_changed)) {
        return Result::Completed;
    }
    if (need_exit()) {
        return Result::Cancelled;
    }
    if (!return_to_workshop()) {
        return Result::NavigationFailed;
    }
    return operator_missing ? Result::OperatorUnavailable : Result::Completed;
}

// Whether the recipe page shows a byproduct bonus for the stationed operator: enough pixels of the bonus's green where
// it stands. The game decides it, so no list of skills is needed, and a skill MaaCore does not know counts too.
bool asst::maacpfs::CraftPlugin::bonus_shown()
{
    for (int look = 0; look < BonusLooks && !need_exit(); ++look) {
        if (look > 0 && !sleep(BonusLookDelay)) {
            return false;
        }
        const cv::Mat image = ctrler()->get_image();
        const cv::Rect box = cv::Rect(BonusLeft, BonusTop, BonusWidth, BonusHeight) & cv::Rect(0, 0, image.cols, image.rows);
        int green = 0;
        if (image.type() == CV_8UC3) {
            for (int y = box.y; y < box.y + box.height; ++y) {
                const cv::Vec3b* row = image.ptr<cv::Vec3b>(y);
                for (int x = box.x; x < box.x + box.width; ++x) {
                    const int blue = row[x][0];
                    const int high = row[x][1];
                    const int red = row[x][2];
                    green += high > 150 && high - red > 40 && high - blue > 60 ? 1 : 0;
                }
            }
        }
        Log.info("MaaCPFS | byproduct bonus pixels", green, "look", look);
        if (green >= BonusPixelsMin) {
            return true;
        }
    }
    return false;
}

// Whether the page says that not one unit can be crafted: 加工份数 reads 0, twice. It reads 1 whenever a unit can be
// crafted, with or without an operator; 0 stands there when an ingredient is short, also one without a label (seen on
// a device, 2026-12-28: 源岩 at 0/3, the start button greyed out but still matched by its template, and the press
// waited for a result that could not come).
bool asst::maacpfs::CraftPlugin::no_unit_possible()
{
    for (int look = 0; look < 2; ++look) {
        if (look > 0 && !sleep(BonusLookDelay)) {
            return false;
        }
        int count = -1;
        if (need_exit() || !read_value(ReadCount, count) || count != 0) {
            return false;
        }
    }
    return true;
}

bool asst::maacpfs::CraftPlugin::return_to_workshop()
{
    for (int attempt = 0; attempt < 3 && !need_exit(); ++attempt) {
        if (detect_task(TaskWorkshop)) {
            return true;
        }
        if (!run_task(TaskReturnFromOperatorList, 0)) {
            return false;
        }
    }
    return detect_task(TaskWorkshop);
}

// Page readings --------------------------------------------------------------------------------------------------

void asst::maacpfs::CraftPlugin::reading_failed()
{
    if (++m_craft.reading_failures >= ReadingFailuresMax && m_craft.readings) {
        m_craft.readings = false;
        say("WARN", "the page's numbers could not be read " + std::to_string(ReadingFailuresMax) +
                        " times; one unit per press of 加工 from now on");
    }
}

bool asst::maacpfs::CraftPlugin::read_value(const std::string& task_name, int& value)
{
    const auto number = read_number(task_name);
    if (!number) {
        return false;
    }
    value = *number;
    return true;
}

// Before the last overload look of a unit: the number (must be 1), its morale and 龙门币 cost, and the operator's
// morale; each read once more when missing or out of range.
void asst::maacpfs::CraftPlugin::read_unit(Frame& frame)
{
    Unit& unit = frame.unit;
    unit = Unit {};
    if (!m_craft.readings) {
        return;
    }
    for (int attempt = 0; attempt < 2 && !unit.valid; ++attempt) {
        int count = 0;
        int cost = 0;
        if (read_value(ReadCount, count) && count == 1 && read_value(ReadMoraleCost, cost) && cost >= 1 &&
            cost <= MoraleMax) {
            int money = 0;
            unit.cost1 = cost;
            unit.money1 = read_value(ReadMoneyCost, money) && money > 0 ? money : 0;
            unit.valid = true;
        }
    }
    if (!unit.valid) {
        reading_failed();
        return;
    }
    for (int attempt = 0; attempt < 2 && !unit.morale_ok; ++attempt) {
        int morale = 0;
        if (read_value(ReadMorale, morale) && morale >= 0 && morale <= MoraleMax) {
            unit.morale = morale;
            unit.morale_ok = true;
        }
    }
    if (!unit.morale_ok) {
        reading_failed();
    }
}

// The number on the page, accepted only when it is from 1 to `most` and the morale cost read at it is the cost of one
// unit times it (or the 龙门币 cost is, when that is not 0); read once more, else -1. Never guessed.
int asst::maacpfs::CraftPlugin::confirmed_count(Frame& frame, int most)
{
    for (int attempt = 0; attempt < 2; ++attempt) {
        int count = 0;
        int cost = 0;
        int money = 0;
        if (!read_value(ReadCount, count) || count < 1 || count > most) {
            continue;
        }
        if (read_value(ReadMoraleCost, cost) && cost == frame.unit.cost1 * count) {
            return count;
        }
        if (frame.unit.money1 > 0 && read_value(ReadMoneyCost, money) && money == frame.unit.money1 * count) {
            return count;
        }
    }
    reading_failed();
    return -1;
}

// Back to one unit after a reading that did not fit, so the number on the page is not known: 最少, then one unit must
// be read and confirmed, or the run ends without crafting.
int asst::maacpfs::CraftPlugin::back_to_one(Frame& frame)
{
    run_task(TaskFewest, 0);
    if (need_exit()) {
        return 0;
    }
    if (confirmed_count(frame, 1) == 1) {
        say("INFO", "the number on the page did not read back as expected; back to one unit (depth " +
                        std::to_string(frame.depth) + ")");
        return 1;
    }
    stop_run(Stop::Unreadable, Result::NavigationFailed, frame.depth, 0);
    return 0;
}

// The overload look for `count` units: 2 looks when the page read morale left >= their cost, else 6.
int asst::maacpfs::CraftPlugin::overload_retry(const Frame& frame, int count, int retry_times) const
{
    const Unit& unit = frame.unit;
    if (unit.valid && unit.morale_ok && unit.morale >= unit.cost1 * count && retry_times > 1) {
        return 1;
    }
    return std::max(retry_times, 5);
}

// Raises the selection from one unit towards `most` (> 1) before 加工 and returns the number on the page, confirmed by
// reading; 0 when the run must end without crafting. + beyond what the ingredients cover does nothing (a 材料不足
// toast), so fewer than asked is normal. When 超负荷加工 shows, the selection goes down until it is gone.
int asst::maacpfs::CraftPlugin::raise_count(Frame& frame, int most)
{
    int presses = 0;
    while (presses < most - 1 && !need_exit() && run_task(TaskIncrease, 0)) {
        ++presses;
    }
    if (need_exit()) {
        return 0;
    }
    int count = confirmed_count(frame, most);
    if (count < 0) {
        return back_to_one(frame);
    }
    while (!need_exit() && run_task(TaskLowMood, overload_retry(frame, count, 5))) {
        if (need_exit()) {
            return 0;
        }
        if (count <= 1) {
            stop_run(Stop::Overload, Result::OperatorUnavailable, frame.depth, 0);
            return 0;
        }
        run_task(TaskDecrease, 2);
        const int lower = confirmed_count(frame, count - 1);
        if (lower < 0) {
            return back_to_one(frame);
        }
        count = lower;
    }
    return need_exit() ? 0 : count;
}

// Ends -------------------------------------------------------------------------------------------------------------

// Ends the craft with `result`; the first reason is kept.
void asst::maacpfs::CraftPlugin::stop_run(Stop reason, Result result, int depth, int position, std::string detail)
{
    if (m_craft.stop != Stop::None) {
        return;
    }
    m_craft.stop = reason;
    m_craft.stop_result = result;
    m_craft.stop_depth = depth;
    m_craft.stop_position = position;
    m_craft.stop_detail = std::move(detail);
}

asst::maacpfs::CraftPlugin::Result asst::maacpfs::CraftPlugin::ended() const
{
    if (need_exit()) {
        return Result::Cancelled;
    }
    return m_craft.stop != Stop::None ? m_craft.stop_result : Result::NavigationFailed;
}

void asst::maacpfs::CraftPlugin::say_stop_detail()
{
    const std::string where = depth_text(m_craft.stop_depth);
    const std::string position = position_name(m_craft.stop_position);
    switch (m_craft.stop) {
    case Stop::Grey:
        say("WARN", where + ": the " + position +
                        " ingredient is short and the game offers 去查看 (View) for it, not 可加工 (Craftable); "
                        "stopped without crafting more at this depth");
        break;
    case Stop::NoProgress:
        say("WARN", where + ": the " + position + " ingredient is " + m_craft.stop_detail);
        break;
    case Stop::NoParent:
        say("WARN", where + ": could not return to the parent recipe (no return arrow found) after crafting the " +
                        position + " ingredient");
        break;
    case Stop::EmptySlot:
        say("WARN", where + ": the workshop operator slot was empty right before 加工; nothing is crafted without an "
                            "operator");
        break;
    case Stop::Unreadable:
        say("WARN", where + ": after + the number on the page could not be read back, nor confirmed back at one "
                            "unit; nothing more is crafted");
        break;
    case Stop::Overload:
        say("WARN", where + ": 超负荷加工 still showed with one unit selected right before 加工; nothing is crafted "
                            "overloaded");
        break;
    case Stop::RunOut:
        say("WARN", where + ": 加工份数 reads 0, so an ingredient has run out and the game offers nothing for it; "
                            "stopped without crafting more at this depth");
        break;
    case Stop::None:
    case Stop::Result:
    case Stop::Refused:
    case Stop::NoBonus:
        break;
    }
}

std::string asst::maacpfs::CraftPlugin::end_reason(Result result) const
{
    switch (m_craft.stop) {
    case Stop::Grey:
        return "an ingredient is short and the game does not offer to craft it";
    case Stop::NoProgress:
        return "an ingredient stayed short";
    case Stop::NoParent:
        return "could not return to the parent recipe";
    case Stop::EmptySlot:
        return "no workshop operator with full morale is left (the slot is empty)";
    case Stop::Unreadable:
        return "the number on the page could not be read";
    case Stop::Overload:
        return "no workshop operator with full morale is left (overloaded)";
    case Stop::Refused:
        return "refused a step that would craft more than asked";
    case Stop::NoBonus:
        return "no workshop operator with a byproduct bonus for it has full morale";
    case Stop::RunOut:
        return "an ingredient has run out and cannot be crafted";
    case Stop::None:
    case Stop::Result:
        break;
    }
    switch (result) {
    case Result::Completed:
        return {};
    case Result::InsufficientResources:
        if (m_craft.budget <= 0) {
            return "operation limit (" + std::to_string(m_craft.budget_full) +
                   " steps without finishing a unit of the opened material)";
        }
        return "insufficient ingredients or a processing limit (recipe depth or a recipe cycle)";
    case Result::OperatorUnavailable:
        return "no workshop operator with full morale is left";
    case Result::Unsupported:
        return "unsupported (material or page not recognised)";
    case Result::NavigationFailed:
        return "the workshop page was not recognised";
    case Result::Cancelled:
        return "cancelled";
    }
    return "an unknown result";
}

// MaaCore's plugin helpers ---------------------------------------------------------------------------------------

bool asst::maacpfs::CraftPlugin::run_task(const std::string& task_name, int retry_times)
{
    ProcessTask task(*this, { task_name });
    task.set_retry_times(retry_times);
    return task.run();
}

int asst::maacpfs::CraftPlugin::close_popups()
{
    static const std::string Back = "MaaCPFSClearBack";
    static const std::string Nothing = "MaaCPFSClearNothing";
    int closed = 0;
    while (closed < PopupCloses && !need_exit()) {
        // One picture, the first that fits: the last one always does, so the look itself never fails.
        ProcessTask look(
            *this,
            { Back, "MaaCPFSClearClose", "MaaCPFSClearCloseTexas", "MaaCPFSClearCloseSpecialAccess", Nothing });
        look.set_retry_times(0);
        if (!look.run()) {
            break;
        }
        const std::string& found = look.get_last_task_name();
        if (found == Back || found == Nothing) {
            break;
        }
        ++closed;
    }
    if (closed == 1) {
        say("INFO", "closed a popup that was left open");
    }
    else if (closed > 1) {
        say("INFO", "closed " + std::to_string(closed) + " popups that were left open");
    }
    return closed;
}

bool asst::maacpfs::CraftPlugin::run_clear()
{
    close_popups();
    return true;
}

bool asst::maacpfs::CraftPlugin::detect_task(const std::string& task_name)
{
    return run_task(task_name, 5);
}

std::optional<int> asst::maacpfs::CraftPlugin::read_number(const std::string& task_name)
{
    RegionOCRer analyzer(ctrler()->get_image());
    analyzer.set_task_info(task_name);
    analyzer.set_use_raw(true);
    if (!analyzer.analyze()) {
        return std::nullopt;
    }

    std::string digits;
    for (const unsigned char character : analyzer.get_result().text) {
        if (std::isdigit(character)) {
            digits.push_back(static_cast<char>(character));
        }
        else if (!digits.empty()) {
            break;
        }
    }
    if (digits.empty()) {
        return std::nullopt;
    }

    int value = 0;
    const auto [ptr, error] = std::from_chars(digits.data(), digits.data() + digits.size(), value);
    if (error != std::errc {} || ptr != digits.data() + digits.size()) {
        return std::nullopt;
    }
    return value;
}

// The item of the recipe on the page, by MaaCore's own analyzer. One look can miss: the match of a recipe's icon is not
// far above its threshold (0.62 to 0.64 for 固源岩 on a device) and the page may still be settling, and a miss ends the
// item for the run. So up to RecipeLooks looks, until the page is recognised as `expected`, or as anything when no
// item is expected; what the last look gave otherwise.
std::optional<std::string> asst::maacpfs::CraftPlugin::recognize_material(const std::string& expected)
{
    std::optional<std::string> seen;
    for (int look = 0; look < RecipeLooks && !need_exit(); ++look) {
        if (look > 0) {
            Log.info("MaaCPFS | the recipe was not recognised as expected; look", look + 1, expected);
            if (!sleep(BonusLookDelay)) {
                break;
            }
        }
        MaterialSynthesisImageAnalyzer analyzer(ctrler()->get_image());
        if (!analyzer.analyze()) {
            continue;
        }
        seen = analyzer.get_result().templ_name;
        if (expected.empty() || *seen == expected) {
            return seen;
        }
    }
    return seen;
}
