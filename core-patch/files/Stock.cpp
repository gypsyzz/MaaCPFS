#include "CraftPlugin.h"

#include <algorithm>
#include <future>
#include <memory>

#include "Config/Miscellaneous/ItemConfig.h"
#include "Controller/Controller.h"
#include "Task/Infrast/InfrastProcessingTask.h"
#include "Task/Miscellaneous/DepotRecognitionTask.h"
#include "Task/ProcessTask.h"
#include "Tasks.h"
#include "Utils/Logger.hpp"
#include "Vision/Miscellaneous/DepotImageAnalyzer.h"

// 库存合成 (maa-webui DESIGN 7.2): a plan of items, each crafted in the workshop up to its target, then dual chips in a
// factory. The stock comes from MaaCore's own depot scan at the start of the run; the server sends the targets, the
// order and the recipes in params.maacpfs.stock (no plan handshake as with maa-webui's preloaded hook).
//   - the game's depot does not list an item the account has none of, so an item the scan did not find counts as 0. That
//     is only true of a whole scan (DepotScan), and not of an item that was found but whose number could not be read:
//     such a want is skipped with a warning;
//   - each want in the plan's order: need = target - stock at its turn (skipped when <= 0, at most 999); the item's
//     recipe is opened (enter_workshop, open_item) and must be recognised as the item; then the count logic (Craft.cpp)
//     crafts `need` units, ingredients on the way, with a fresh craft and the full operation budget, while the
//     operator cache and flag stay from item to item, so a rested operator already stationed goes on;
//   - every craft seen through at any depth changes the stock: the item + n, each ingredient - n * its amount;
//   - an item that completes, or whose ingredients run short, is followed by the next; no workshop operator with full
//     morale ends the plan as planned; a page that is not recognised (twice in a row) ends it as failed; Stop ends it;
//   - with bonus_only an item is crafted only while its page shows a byproduct bonus for the stationed operator
//     (Craft.cpp). When it shows none with MaaCore's choice for the item either, the item ends, and the other items of
//     its group (精英材料: gold, purple and elite; or 技巧概要) are not tried in this run: the skills apply to a whole
//     group, but for the few that apply to one material alone;
//   - after the workshop's items (any end but Stop; not when none was below its target, not in dry mode) the operator
//     is taken out of the workshop whatever their morale (vacate_workshop): the game's 干员休整, which the base shift
//     presses, moves only operators who are not in a work facility. It never changes the plan's result;
//   - then the dual chips (DualChip.cpp), also after the planned end for lack of workshop operators, never after a
//     failed end or Stop.
// Planned ends return Completed, so the queue's summary shows no error; only the failed end does not.

namespace
{
constexpr long NeedMax = 999;
constexpr long StockMax = 99999999;
// Swipes of the workshop's list before it is searched once more from the top: 290 to 330 px each on the device, and 11
// to 12 go from the top of 精英材料 to its end. Its end is not detected.
constexpr int SwipesMax = 16;
// Items in a row whose page was not recognised before the plan ends as failed.
constexpr int NavigationFailuresMax = 2;
// Tries of 清空 when the workshop's operator is taken out (a tap can be lost), and taps of the bottom left button to get
// from the facility view back to a recipe page (with the panel open the first one only closes it).
constexpr int ClearTries = 3;
constexpr int ReturnTaps = 3;
const std::string CatalystId = "32001";
// Looks at the depot's list in a row that show nothing further before it counts as its end.
constexpr int DepotEndLooks = 3;
// The way into the depot is MaaCore's own chain (DepotBegin). Looks for each of its steps: MaaCore's depot task has 20,
// and a step runner made from this plugin would have the plugin's 0, so a page that takes a moment to show ended the
// way in. And tries of the whole chain: its step that taps the depot's entry taps again when its next look still shows
// the main screen, and on a slow device the depot has opened by then, so the second tap hits the depot's 保险库 button,
// which lies where the entry was, and opens that page (seen on a device, 2026-12-28: the scan read that page, found
// nothing, and nothing was crafted). Run again, the chain gets back by itself: the page's back button is among its
// first steps (checked on a device from that page).
constexpr int DepotEnterRetries = 10;
constexpr int DepotEnterTries = 3;
// Scans in a run. One that read nothing was not looking at the depot's list; the game goes back to the main screen
// first, so that the way in starts anew and the list at its beginning, and the depot is scanned once more.
constexpr int DepotScanTries = 2;
constexpr int DepotLeaveTaps = 4;

const std::string TaskRecipePage = "MaaCPFSStockRecipePage";
const std::string TaskWorkshopFlag = "MaaCPFSStockWorkshopFlag";
const std::string TaskToBase = "MaaCPFSStock@InfrastBegin";
const std::string TaskBaseView = "MaaCPFSStockBaseView";
const std::string TaskBack = "MaaCPFSStockBack";
const std::string TaskReward = "MaaCPFSStockReward";
const std::string TaskBaseSwipe = "MaaCPFSStockBaseSwipe";
const std::string TaskProcessingTile = "MaaCPFSStockProcessingTile";
const std::string TaskProcessButton = "MaaCPFSStockProcessButton";
const std::string TaskNoOperator = "MaaCPFSStockNoOperator";
const std::string TaskStationedInfo = "MaaCPFSStockStationedInfo";
const std::string TaskClearRoom = "MaaCPFSStockClearRoom";
const std::string TaskOpenList = "MaaCPFSStockOpenList";
const std::string TaskCategoryTop = "MaaCPFSStockCategoryBase";
const std::string TaskCategoryElite = "MaaCPFSStockCategoryElite";
const std::string TaskCategorySkill = "MaaCPFSStockCategorySkill";
const std::string TaskListSwipe = "MaaCPFSStockListSwipe";

using asst::LoggerAux; // LogTraceFunction

// MaaCore's depot scan (v6.23.5) with its result for us and two changes:
//   - MaaCore takes the first page that shows nothing further for the end of the list. A swipe the game did not take
//     looks the same (seen on a device: the scan ended on its first page, with 26 of 97 kinds, as completed), so the list
//     is swiped on until DepotEndLooks looks in a row show nothing further;
//   - items whose number could not be read on any page are kept apart (unread).
class DepotScan final : public asst::DepotRecognitionTask
{
public:
    using DepotRecognitionTask::DepotRecognitionTask;
    virtual ~DepotScan() noexcept override = default;

    // Seen, but the number was not read on any page.
    std::set<std::string> unread() const
    {
        std::set<std::string> unread;
        for (const std::string& id : m_unread) {
            if (!m_all_items.contains(id)) {
                unread.emplace(id);
            }
        }
        return unread;
    }

    std::map<std::string, long> stock() const
    {
        std::map<std::string, long> stock;
        for (const auto& [id, info] : m_all_items) {
            stock[info.item_id.empty() ? id : info.item_id] = info.quantity;
        }
        return stock;
    }

protected:
    virtual bool _run() override
    {
        LogTraceFunction;

        m_invalid_templates = false;
        m_unread.clear();
        bool ret = scan_pages();
        if (need_exit()) {
            return false;
        }
        if (!m_invalid_templates) {
            ret &= analyze_basic_items();
        }
        if (m_invalid_templates) {
            asst::DepotImageAnalyzer::clear_cached_templates();
            return false;
        }
        callback_analyze_result(true);
        return ret;
    }

private:
    bool scan_pages()
    {
        LogTraceFunction;

        m_all_items.clear();
        size_t furthest = 0; // the place in the depot's order after the last item seen
        int looks = 0;       // in a row that showed nothing further
        while (!need_exit() && looks < DepotEndLooks) {
            asst::DepotImageAnalyzer analyzer(ctrler()->get_image());
            // The next page is swiped to while this one is read, as MaaCore does. The step is made here and only run
            // on the other thread: made there, both threads would read and write this task at the same time.
            auto swipe = std::make_unique<asst::ProcessTask>(*this, std::vector<std::string> { "DepotSlowlySwipeToTheRight" });
            auto swiping = std::async(std::launch::async, [swipe = std::move(swipe)]() { swipe->run(); });
            analyzer.analyze();
            swiping.wait();
            if (report_invalid_templates(analyzer)) {
                break;
            }
            for (const std::string& id : analyzer.get_unread_item_ids()) {
                m_unread.emplace(id);
            }
            auto items = analyzer.get_result();
            m_all_items.merge(std::move(items));
            if (analyzer.get_match_begin_pos() <= furthest) {
                ++looks;
                continue;
            }
            if (looks > 0) {
                Log.warn("MaaCPFS | the depot's list went on after", looks, "looks that showed nothing further");
            }
            furthest = analyzer.get_match_begin_pos();
            looks = 0;
            callback_analyze_result(false);
        }
        asst::DepotImageAnalyzer::clear_cached_templates();
        return !m_all_items.empty();
    }

    std::set<std::string> m_unread;
};

const std::string* category_task(const std::string& kind)
{
    if (kind == "gold" || kind == "purple" || kind == "elite") {
        return &TaskCategoryElite;
    }
    if (kind == "skill") {
        return &TaskCategorySkill;
    }
    return nullptr;
}
}

bool asst::maacpfs::CraftPlugin::run_stock()
{
    say("INFO", "scanning the depot");
    auto stock = scan_depot();
    if (need_exit()) {
        return false;
    }
    if (!stock) {
        say("ERROR", "the depot scan did not complete; nothing is crafted");
        return false;
    }
    std::string shown;
    int below = 0;
    int known = 0;
    for (const Want& want : m_settings.wants) {
        if (unread(want.id)) {
            say("WARN", name_of(want.id) + " [" + want.id +
                            "] is in the depot, but its number could not be read; it is skipped");
            continue;
        }
        ++known;
        const long count = (*stock)[want.id];
        if (count < want.target) {
            ++below;
            shown += (shown.empty() ? "" : ", ") + name_of(want.id) + " " + std::to_string(count) + "/" +
                     std::to_string(want.target);
        }
    }
    if (below == 0) {
        say("INFO", "all " + items_text(known) + " are at or above their target");
    }
    else {
        say("INFO", std::to_string(below) + " of " + items_text(known) + " below their target: " + shown);
    }
    const Result result = run_plan(*stock);
    return result == Result::Completed;
}

std::optional<asst::maacpfs::CraftPlugin::Stock> asst::maacpfs::CraftPlugin::scan_depot()
{
    for (int round = 1; round <= DepotScanTries; ++round) {
        bool entered = false;
        for (int attempt = 1; attempt <= DepotEnterTries && !entered; ++attempt) {
            ProcessTask enter(*this, { "DepotBegin" });
            enter.set_retry_times(DepotEnterRetries);
            enter.set_ignore_error(true);
            entered = enter.run();
            if (need_exit()) {
                return std::nullopt;
            }
            if (!entered && attempt < DepotEnterTries) {
                say("WARN", "the depot's page did not show; trying again");
            }
        }
        if (!entered) {
            // The scan decides, as before: MaaCore's own depot task scans whatever the way in ended on.
            say("WARN", "the depot's page did not show in " + std::to_string(DepotEnterTries) + " tries");
        }
        DepotScan scan(m_callback, m_inst, m_task_chain);
        scan.set_task_id(m_task_id);
        scan.set_retry_times(0);
        if (scan.run() && !need_exit()) {
            m_unread = scan.unread();
            return scan.stock();
        }
        if (need_exit() || round == DepotScanTries) {
            break;
        }
        say("WARN", "the depot scan read nothing; back to the main screen and once more");
        for (int tap = 0; tap < DepotLeaveTaps && !need_exit() && run_task(TaskBack, 0); ++tap) {
        }
    }
    return std::nullopt;
}

bool asst::maacpfs::CraftPlugin::unread(const std::string& id) const
{
    return m_unread.contains(id);
}

// "37 items", or "36 other items" when a want's number could not be read, which its own line has said before.
std::string asst::maacpfs::CraftPlugin::items_text(int count) const
{
    const bool skipped =
        std::ranges::any_of(m_settings.wants, [this](const Want& want) { return unread(want.id); });
    return std::to_string(count) + (skipped ? " other items" : " items");
}

const asst::maacpfs::PlanItem* asst::maacpfs::CraftPlugin::plan_item(const std::string& id) const
{
    for (const PlanItem& item : m_settings.items) {
        if (item.id == id) {
            return &item;
        }
    }
    return nullptr;
}

long asst::maacpfs::CraftPlugin::need_of(const Want& want, const Stock& stock) const
{
    if (unread(want.id)) {
        return 0;
    }
    const auto found = stock.find(want.id);
    const long need = want.target - (found == stock.end() ? 0 : found->second);
    return std::min(need, NeedMax);
}

// A craft of `units` of `item` was seen through (any depth): the stock follows it.
void asst::maacpfs::CraftPlugin::follow_stock(const std::string& item, int units)
{
    if (m_stock == nullptr || units <= 0) {
        return;
    }
    const PlanItem* made = plan_item(item);
    if (made == nullptr) {
        say("WARN", "crafted " + std::to_string(units) + " [" + (item.empty() ? "?" : item) +
                        "], which the plan does not list; its stock is not followed");
        return;
    }
    Stock& stock = *m_stock;
    stock[made->id] = std::min(stock[made->id] + units, StockMax);
    for (const Ingredient& ingredient : made->recipe) {
        stock[ingredient.id] = std::max(stock[ingredient.id] - static_cast<long>(units) * ingredient.amount, 0L);
    }
}

asst::maacpfs::CraftPlugin::Result asst::maacpfs::CraftPlugin::run_plan(Stock& stock)
{
    int workshop_wants = 0;
    int pending = 0;
    std::vector<ChipClass> chips;
    for (const Want& want : m_settings.wants) {
        if (!m_settings.dry && unread(want.id)) {
            continue;
        }
        const PlanItem* item = plan_item(want.id);
        if (item->kind != "dualchip") {
            ++workshop_wants;
            pending += need_of(want, stock) > 0 ? 1 : 0;
            continue;
        }
        ChipClass chip;
        chip.id = item->id;
        chip.target = want.target;
        for (const Ingredient& ingredient : item->recipe) {
            if (ingredient.id == CatalystId) {
                chip.catalyst = ingredient.id;
                chip.catalyst_each = ingredient.amount;
            }
            else {
                chip.pack = ingredient.id;
                chip.packs_each = ingredient.amount;
            }
        }
        chips.emplace_back(std::move(chip));
    }

    if (m_settings.dry) {
        if (workshop_wants > 0) {
            dry_workshop();
        }
        if (need_exit()) {
            return Result::Cancelled;
        }
        if (!chips.empty() && dry_chips(chips) == ChipEnd::Cancelled) {
            return Result::Cancelled;
        }
        return need_exit() ? Result::Cancelled : Result::Completed;
    }
    if (pending == 0 && chips.empty()) {
        say("INFO", "nothing to craft: all " + items_text(workshop_wants) + " are at or above their target");
        return Result::Completed;
    }

    if (pending > 0) {
        int reached = 0;
        int below = 0;
        bool from_scratch = false;
        const PlanEnd end = run_workshop(stock, reached, below, from_scratch);
        const std::string counted =
            std::to_string(reached) + " of " + std::to_string(below) + " items below their target reached it";
        switch (end) {
        case PlanEnd::Done:
            say("INFO", "done: " + counted);
            break;
        case PlanEnd::NoOperator:
            say("INFO", "stopped: " + counted + "; no workshop operator with full morale is left");
            break;
        case PlanEnd::Failed:
            say("WARN", "stopped: " + counted + "; the workshop's pages were not recognised twice in a row");
            from_scratch = true;
            break;
        case PlanEnd::Cancelled:
            say("WARN", "cancelled: " + counted);
            return Result::Cancelled;
        }
        // Whatever the end (but Stop), the operator leaves the workshop, so the base shift can send them to rest; this
        // never changes the run's result. Before the dual chips, which start from the base view.
        std::string why;
        switch (vacate_workshop(from_scratch, why)) {
        case Vacate::Empty:
            break;
        case Vacate::TakenOut:
            say("INFO", "the operator was taken out of the workshop, so the next base shift can send them to a dormitory");
            break;
        case Vacate::Failed:
            say("WARN", "could not make sure that no operator is left in the workshop (" + why +
                            "); one left there is not sent to a dormitory by the base shift");
            break;
        case Vacate::Stopped:
            return Result::Cancelled;
        }
        if (end == PlanEnd::Failed) {
            return Result::NavigationFailed;
        }
    }
    else if (workshop_wants > 0) {
        say("INFO", "nothing to craft in the workshop: all " + items_text(workshop_wants) +
                        " are at or above their target");
    }

    if (!chips.empty()) {
        switch (dual_chips(stock, chips, false)) {
        case ChipEnd::Done:
            break;
        case ChipEnd::Failed:
            return Result::NavigationFailed;
        case ChipEnd::Cancelled:
            return Result::Cancelled;
        }
    }
    return Result::Completed;
}

// `from_scratch` tells at the end whether the next step must start from the base view (the last item failed).
asst::maacpfs::CraftPlugin::PlanEnd
    asst::maacpfs::CraftPlugin::run_workshop(Stock& stock, int& reached, int& below, bool& from_scratch_out)
{
    int failures = 0;
    bool from_scratch = false;
    // bonus_only: the groups for which no operator with a byproduct bonus is left (技巧概要; 精英材料).
    bool skill_spent = false;
    bool elite_spent = false;
    for (const Want& want : m_settings.wants) {
        const PlanItem& item = *plan_item(want.id);
        const long need = need_of(want, stock);
        if (need <= 0 || item.kind == "dualchip") {
            continue;
        }
        ++below;
        const bool skill_group = item.kind == "skill";
        if (skill_group ? skill_spent : elite_spent) {
            continue;
        }
        if (need_exit()) {
            return PlanEnd::Cancelled;
        }
        const std::string label = name_of(item.id) + " [" + item.id + "]";
        say("INFO", label + ": " + std::to_string(stock[item.id]) + " of " + std::to_string(want.target) +
                        ", crafting " + std::to_string(need));
        std::string why;
        const Open opened = open_item(item, from_scratch, why);
        if (opened == Open::Stopped) {
            return PlanEnd::Cancelled;
        }
        if (opened == Open::Failed) {
            say("WARN", label + ": " + why + "; nothing crafted, the next item starts from the base");
            from_scratch = true;
            if (++failures >= NavigationFailuresMax) {
                return PlanEnd::Failed;
            }
            continue;
        }
        m_stock = &stock;
        const Result result = craft_opened(static_cast<int>(need), item.id, m_settings.bonus_only);
        m_stock = nullptr;
        const int crafted = m_craft.crafted;
        const std::string reason = end_reason(result);
        if (result != Result::Cancelled) {
            say_stop_detail();
        }
        const std::string made = "crafted " + std::to_string(crafted) + " of " + std::to_string(need);
        if (result == Result::InsufficientResources && m_craft.stop == Stop::NoBonus) {
            // As planned, like the end for lack of operators, but for this group alone.
            failures = 0;
            from_scratch = false;
            (skill_group ? skill_spent : elite_spent) = true;
            if (skill_group) {
                say("INFO", label + ": " + made + "; " + reason + "; the other 技巧概要 items are not tried");
            }
            else {
                say("INFO", label + ": " + made + "; " + reason + "; the other 精英材料 items are not tried");
            }
            continue;
        }
        switch (result) {
        case Result::Completed:
            ++reached;
            failures = 0;
            from_scratch = false;
            say("INFO", label + ": reached " + std::to_string(want.target) + " (crafted " + std::to_string(crafted) +
                            ")");
            break;
        case Result::Cancelled:
            say("WARN", label + ": cancelled after " + std::to_string(crafted) + " of " + std::to_string(need));
            return PlanEnd::Cancelled;
        case Result::OperatorUnavailable:
            say("INFO", label + ": " + made + "; " + reason);
            return PlanEnd::NoOperator;
        case Result::InsufficientResources:
            failures = 0;
            from_scratch = false;
            say("WARN", label + ": " + made + "; " + reason + "; on to the next item");
            break;
        default:
            from_scratch = true;
            say("WARN", label + ": " + made + "; " + reason + "; the next item starts from the base");
            if (++failures >= NavigationFailuresMax) {
                return PlanEnd::Failed;
            }
            break;
        }
    }
    from_scratch_out = from_scratch;
    return PlanEnd::Done;
}

// Dry mode: every workshop want opened and recognised, whatever the stock; nothing crafted.
void asst::maacpfs::CraftPlugin::dry_workshop()
{
    int opened = 0;
    int looked = 0;
    bool from_scratch = false;
    for (const Want& want : m_settings.wants) {
        const PlanItem& item = *plan_item(want.id);
        if (item.kind == "dualchip") {
            continue;
        }
        ++looked;
        const std::string label = name_of(item.id) + " [" + item.id + "]";
        std::string why;
        const Open outcome = open_item(item, from_scratch, why);
        if (outcome == Open::Stopped) {
            say("WARN", "dry run: cancelled at " + label);
            return;
        }
        if (outcome == Open::Done) {
            ++opened;
            // With bonus_only also what the page shows for whoever is stationed; no operator is chosen in dry mode.
            const std::string bonus = !m_settings.bonus_only ? ""
                                      : bonus_shown()        ? "; the page shows a byproduct bonus"
                                                             : "; the page shows no byproduct bonus";
            say("INFO", "dry run: " + label + ": found, opened and recognised" + bonus);
        }
        else {
            say("WARN", "dry run: " + label + ": " + why);
        }
        from_scratch = outcome != Open::Done;
    }
    say("INFO", "dry run: " + std::to_string(opened) + " of " + std::to_string(looked) +
                    " items found, opened and recognised; nothing was crafted");
}

// Navigation ----------------------------------------------------------------------------------------------------

// The base view, made sure of by looking at its 进驻总览 button. From inside a facility the back arrow goes one level up
// each time (the navigation bar's 基建 there stops at the facility's own view); from anywhere else (the main menu, a
// dialog) MaaCore's own InfrastBegin chain, which under our prefix ends on the base view without collecting. A 获得物资
// screen that came too late for the craft is closed first: nothing else here gets past it.
bool asst::maacpfs::CraftPlugin::to_base()
{
    for (int step = 0; step < 6; ++step) {
        if (need_exit()) {
            return false;
        }
        if (run_task(TaskBaseView, 1)) {
            return !need_exit();
        }
        if (!run_task(TaskBack, 0) && !run_task(TaskReward, 0)) {
            run_task(TaskToBase, 10);
        }
    }
    return !need_exit() && run_task(TaskBaseView, 1);
}

// The facility view of the workshop: its title flag without the recipe page's + button.
bool asst::maacpfs::CraftPlugin::facility_view()
{
    return run_task(TaskWorkshopFlag, 2) && !run_task(TaskRecipePage, 0);
}

// To a recipe page of the workshop: the page shown when it is one (unless the last item failed), else the base view,
// the workshop's tile looked for first and the view swiped to the right only when it is not there (the view keeps its
// scroll, so never a fixed position), its facility view by the title flag, then the bottom left button. Another facility
// that opened is left at once with the back arrow.
bool asst::maacpfs::CraftPlugin::enter_workshop(bool from_scratch)
{
    if (!from_scratch && run_task(TaskRecipePage, 1)) {
        return !need_exit();
    }
    for (int attempt = 0; attempt < 3; ++attempt) {
        if (!to_base()) {
            return false;
        }
        bool tapped = false;
        for (int swipe = 0; swipe < 3 && !tapped && !need_exit(); ++swipe) {
            if (swipe > 0) {
                run_task(TaskBaseSwipe, 0);
            }
            tapped = run_task(TaskProcessingTile, 1);
        }
        if (need_exit()) {
            return false;
        }
        if (!tapped) {
            continue;
        }
        if (facility_view()) {
            run_task(TaskProcessButton, 0);
            if (run_task(TaskRecipePage, 3)) {
                return !need_exit();
            }
        }
        else if (!run_task(TaskBaseView, 0)) {
            run_task(TaskBack, 1); // not the workshop: out again
        }
    }
    return false;
}

// Opens the item's recipe from a recipe page: the list (it opens on 基建材料), the item's category, its name in the list
// (an OCR task per item that taps its icon, Tasks.cpp), swiping up when it is not on screen, then once more from the
// top. The recipe page must show and MaaCore must recognise the item there. `why` says what failed.
asst::maacpfs::CraftPlugin::Open
    asst::maacpfs::CraftPlugin::open_item(const PlanItem& item, bool from_scratch, std::string& why)
{
    if (!enter_workshop(from_scratch)) {
        why = "the workshop's recipe page was not reached";
        return need_exit() ? Open::Stopped : Open::Failed;
    }
    const std::string* category = category_task(item.kind);
    if (category == nullptr || ItemData.get_item_name(item.id).empty()) {
        why = category == nullptr ? "not an item of the workshop's list" : "its name is not known";
        return Open::Failed;
    }
    const std::string find = find_task_name(item.id);
    run_task(TaskOpenList, 0);
    bool found = false;
    for (int pass = 0; pass < 2 && !found; ++pass) {
        if (pass > 0) {
            run_task(TaskCategoryTop, 0); // another category and back: the list starts at its top again
        }
        run_task(*category, 0);
        for (int swipe = 0; !found; ++swipe) {
            if (need_exit()) {
                return Open::Stopped;
            }
            if (run_task(find, 0)) {
                found = true;
            }
            else if (swipe >= SwipesMax) {
                break;
            }
            else {
                run_task(TaskListSwipe, 0);
            }
        }
    }
    if (need_exit()) {
        return Open::Stopped;
    }
    if (!found) {
        why = "not found in the workshop's list";
        return Open::Failed;
    }
    if (!run_task(TaskRecipePage, 3) || need_exit()) {
        why = "its recipe page did not open";
        return need_exit() ? Open::Stopped : Open::Failed;
    }
    const auto id = recognize_material(item.id);
    if (!id) {
        why = "the opened recipe was not recognised";
        return need_exit() ? Open::Stopped : Open::Failed;
    }
    if (*id != item.id) {
        why = "the opened recipe was recognised as " + *id;
        return need_exit() ? Open::Stopped : Open::Failed;
    }
    return Open::Done;
}

// One try of 清空 from a recipe page: the back arrow to the facility view, 进驻信息 opens the panel on the right, 清空
// empties the room, then the bottom left button until a recipe page shows: with the panel open its first tap only
// closes the panel. True when it ends on a recipe page, which also means the panel is closed.
bool asst::maacpfs::CraftPlugin::clear_room()
{
    run_task(TaskBack, 0);
    if (need_exit() || !facility_view()) {
        return false;
    }
    run_task(TaskStationedInfo, 0);
    // With the panel closed, 清空's place is the top bar's 龙门币 count: tapped only in the workshop's view (its title
    // still matches with the panel open) right after 进驻信息.
    if (need_exit() || !facility_view()) {
        return false;
    }
    run_task(TaskClearRoom, 0);
    for (int tap = 0; tap < ReturnTaps && !need_exit() && facility_view(); ++tap) {
        run_task(TaskProcessButton, 0);
        if (run_task(TaskRecipePage, 2)) {
            return !need_exit();
        }
    }
    return false;
}

// Takes the operator out of the workshop when its crafting is over, whatever their morale. The recipe page's operator
// slot tells (MaaCore's template for an empty slot, no text). Each try starts from a recipe page, which also proves
// the panel closed: the game remembers it open when the room is left, and enter_workshop's one tap on the bottom left
// button would then only close it.
asst::maacpfs::CraftPlugin::Vacate asst::maacpfs::CraftPlugin::vacate_workshop(bool from_scratch, std::string& why)
{
    for (int tries = 0;; ++tries) {
        if (need_exit()) {
            return Vacate::Stopped;
        }
        if (!enter_workshop(from_scratch)) {
            why = "the workshop's recipe page was not reached";
            return need_exit() ? Vacate::Stopped : Vacate::Failed;
        }
        if (run_task(TaskNoOperator, 1)) {
            if (need_exit()) {
                return Vacate::Stopped;
            }
            return tries == 0 ? Vacate::Empty : Vacate::TakenOut;
        }
        if (tries == ClearTries) {
            why = "the operator slot was not empty after " + std::to_string(ClearTries) + " tries of 清空";
            return need_exit() ? Vacate::Stopped : Vacate::Failed;
        }
        from_scratch = !clear_room();
    }
}
