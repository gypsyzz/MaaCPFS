#pragma once

#include <map>
#include <optional>
#include <set>
#include <string>
#include <unordered_set>
#include <vector>

#include "Common/AsstTypes.h"
#include "Task/AbstractTaskPlugin.h"

namespace asst
{
class InfrastProcessingTask;
}

namespace asst::maacpfs
{
struct Ingredient
{
    std::string id;
    int amount = 0;
};

// An item of a 库存合成 plan: every item the wants reach through recipes. Kind: gold, purple, skill (crafted in the
// workshop, which list category to open), dualchip (made in a factory) or other (an ingredient only).
struct PlanItem
{
    std::string id;
    std::string kind;
    std::vector<Ingredient> recipe;
};

struct Want
{
    std::string id;
    int target = 0;
};

// 情报凭证区 of 凭证交易所 (Shop.cpp): everything in stock is bought but what `skip` names.
struct ShopSettings
{
    bool on = false;
    std::vector<std::string> skip; // parts of the names of items that are not bought
    bool dry = false;              // checks on a device: everything opened and read, nothing bought
};

// What params.maacpfs asks for, checked by register_crafting.
struct CraftSettings
{
    int count = 0; // 合成数量: units of the opened material, 1 to 999; 0 for 库存合成
    // The look before a task and nothing else: a popup left open is closed (close_popups)
    bool clear = false;
    std::vector<PlanItem> items;
    std::vector<Want> wants; // in the order to craft
    bool dry = false;        // checks on a device: everything opened and recognised, nothing crafted or changed
    // 库存合成: a unit is crafted only while the recipe page shows a byproduct bonus for the stationed operator
    bool bonus_only = false;
    int factory_unit_ms = 1000;
    int factory_margin_ms = 3000;
    ShopSettings shop;
};

// MiniGame@MaterialSynthesis@Begin of a Custom task with params.maacpfs, in place of MaaCore's own plugin. Its count
// logic is MaaCore's synthesize_material with the steps that maa-webui's preloaded hook changed (maa-webui DESIGN 7.1,
// 7.2) written in.
class CraftPlugin final : public AbstractTaskPlugin
{
public:
    CraftPlugin(const AsstCallback& callback, Assistant* inst, std::string_view task_chain, CraftSettings settings);
    virtual ~CraftPlugin() override = default;

    virtual bool verify(AsstMsg msg, const json::value& details) const override;

protected:
    virtual bool _run() override;

private:
    // MaterialSynthesisTaskPlugin::Result, with the same meaning.
    enum class Result
    {
        Completed,
        InsufficientResources,
        OperatorUnavailable,
        Unsupported,
        NavigationFailed,
        Cancelled,
    };

    // Why our code ended a craft (said once it is over).
    enum class Stop
    {
        None,
        Result,     // a nested recipe ended with a result other than Completed
        Grey,       // a short ingredient is labelled 去查看
        NoProgress, // an ingredient stayed short after IngredientCraftsMax batches of it
        NoParent,   // the return arrow to the parent recipe was not found, or led elsewhere
        Refused,    // a step would have crafted more than asked
        EmptySlot,  // the workshop operator slot was empty right before 加工
        Unreadable, // after + the number on the page could not be read back, nor confirmed back at one
        Overload,   // 超负荷加工 still showed with one unit selected right before 加工
        NoBonus,    // bonus_only: the page shows no byproduct bonus, also with the operator MaaCore chose for the recipe
        RunOut,     // 加工份数 reads 0: an ingredient has run out and the page offers nothing for it
    };

    // The page read at a number of 1, before the last overload look of a unit: valid for that unit only.
    struct Unit
    {
        bool valid = false; // count 1 and its morale cost read
        int cost1 = 0;      // morale cost of one unit
        int money1 = 0;     // 龙门币 cost of one unit, 0 when none or not read
        bool morale_ok = false;
        int morale = 0; // the stationed operator's morale left
    };

    // One recipe being crafted (MaaCore's synthesize_material call).
    struct Frame
    {
        int depth = 0;
        int position = 0; // the parent's ingredient this recipe was entered from (1 to 3), 0 at depth 0
        int made = 0;     // units this recipe crafted
        std::string item; // its id, as recognize_material gave it
        Unit unit;
    };

    // One craft of the opened material: 合成数量's whole run, or one item of 库存合成.
    struct Craft
    {
        int target = 0;  // units of the opened material wanted
        int crafted = 0; // units of it crafted
        int budget = 0;  // MaaCore's operation budget, refilled by every batch of the opened material
        int budget_full = 0;
        Stop stop = Stop::None;
        Result stop_result = Result::Completed;
        int stop_depth = 0;
        int stop_position = 0;
        std::string stop_detail;
        bool readings = true; // the page's numbers are read; off after ReadingFailuresMax failures
        int reading_failures = 0;
        std::unordered_set<std::string> stack;
        std::string expected; // 库存合成: the item the opened recipe must be
        bool bonus_only = false; // 库存合成: no unit while the page shows no byproduct bonus
    };

    // 库存合成: the stock as the depot scan found it, followed while crafting.
    using Stock = std::map<std::string, long>;

    enum class PlanEnd
    {
        Done,       // every want had its turn
        NoOperator, // no workshop operator with full morale is left: planned
        Failed,     // pages not recognised twice in a row
        Cancelled,
    };

    enum class Open
    {
        Done,
        Failed,
        Stopped,
    };

    enum class Vacate
    {
        Empty, // the slot was empty already
        TakenOut,
        Failed,
        Stopped,
    };

    enum class ChipEnd
    {
        Done,
        Failed,
        Cancelled,
    };

    enum class ChipClassEnd
    {
        Made,
        Skipped,
        Lost, // the production page is gone: the step ends (and the line is set back)
        Stopped,
    };

    struct ChipClass
    {
        std::string id;
        int target = 0;
        std::string pack;
        int packs_each = 2;
        std::string catalyst;
        int catalyst_each = 1;
    };

    // A card of the shop's page, as it was read.
    struct Card
    {
        std::string name;
        int stock = -1; // 剩余N; -1: not read
        Point tap;      // on the card's picture
        int column = 0; // the middle of the card, for the shop's order
        int row = 0;
    };

    enum class Bought
    {
        Yes,
        Dry,       // a dry run: chosen, not bought
        Short,     // the certificates do not reach for one: the purchases end
        NotOpened, // no purchase window after the tap
        Unknown,   // 购买物品 was tapped and no 获得物资 showed
        Stopped,
    };

    // 合成数量 (MaaCPFS.cpp)
    bool run_count();
    bool run_clear();

    // 情报凭证区 (Shop.cpp)
    bool run_shop();
    bool open_intel_zone();
    std::vector<Card> read_cards(bool& sold_out);
    bool shop_skips(const std::string& name) const;
    Bought buy_card(const Card& card, int& units);

    // Count logic (Craft.cpp)
    Result craft_opened(int target, const std::string& expected, bool bonus_only = false);
    Result synthesize(int depth, int position);
    Result synthesize_frame(Frame& frame);
    bool prepare_ingredients(Frame& frame);
    bool start_craft(Frame& frame);
    Result select_operator(const std::string& material_id, int material_rarity, bool operator_missing);
    bool return_to_workshop();
    bool bonus_shown();
    bool no_unit_possible();
    void read_unit(Frame& frame);
    void reading_failed();
    bool read_value(const std::string& task_name, int& value);
    int confirmed_count(Frame& frame, int most);
    int back_to_one(Frame& frame);
    int overload_retry(const Frame& frame, int count, int retry_times) const;
    int raise_count(Frame& frame, int most);
    void stop_run(Stop reason, Result result, int depth, int position, std::string detail = {});
    Result ended() const;
    void say_stop_detail();
    std::string end_reason(Result result) const;
    void crafted_units(Frame& frame, int units);

    // MaaCore's plugin helpers, as there
    bool run_task(const std::string& task_name, int retry_times = 3);
    // The look before a task: one look at the screen, and again after each tap, PopupCloses times at most. With a back
    // arrow nothing is done; without one the X of a popup is tapped. Says so when it closed one. The popups closed.
    int close_popups();
    bool detect_task(const std::string& task_name);
    std::optional<int> read_number(const std::string& task_name);
    std::optional<std::string> recognize_material(const std::string& expected = {});

    // 库存合成 (Stock.cpp)
    bool run_stock();
    std::optional<Stock> scan_depot();
    Result run_plan(Stock& stock);
    PlanEnd run_workshop(Stock& stock, int& reached, int& below, bool& from_scratch);
    void dry_workshop();
    bool to_base();
    bool facility_view();
    bool enter_workshop(bool from_scratch);
    Open open_item(const PlanItem& item, bool from_scratch, std::string& why);
    bool clear_room();
    Vacate vacate_workshop(bool from_scratch, std::string& why);
    const PlanItem* plan_item(const std::string& id) const;
    long need_of(const Want& want, const Stock& stock) const;
    bool unread(const std::string& id) const;
    std::string items_text(int count) const;
    void follow_stock(const std::string& item, int units);

    // 双芯片 (DualChip.cpp)
    ChipEnd dual_chips(Stock& stock, const std::vector<ChipClass>& classes, bool dry);
    ChipEnd dry_chips(const std::vector<ChipClass>& classes);
    int chip_units(const ChipClass& chip, long need, long catalyst, const Stock& stock, std::string& why) const;
    bool enter_factory();
    bool back_to_page();
    std::optional<size_t> record_product();
    bool restore_product(size_t product);
    bool open_chip_list();
    ChipClassEnd make_chip_class(const ChipClass& chip, int units, Stock& stock, bool& changed);

    // Lines (MaaCPFS.cpp): SubTaskExtraInfo with what MaaCPFSLine, details {level, text[, crafted]}, and MaaCore's log.
    void say(std::string_view level, const std::string& text, json::value crafted = json::value());
    std::string name_of(const std::string& id) const;
    bool wait_ms(long milliseconds);

    CraftSettings m_settings;
    Craft m_craft;
    std::string m_prefix; // "synthesis count", "stock crafting" (as in maa-webui), "before the task", "certificate shop"
    InfrastProcessingTask* m_processing = nullptr;
    bool m_operator_initialized = false;
    Stock* m_stock = nullptr; // while 库存合成 crafts an item: the stock follows the crafts
    // 库存合成: items seen in the depot whose number could not be read. Their stock is not known, which is not 0.
    std::set<std::string> m_unread;
};
}
