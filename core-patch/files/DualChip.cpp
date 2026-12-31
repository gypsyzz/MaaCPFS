#include "CraftPlugin.h"

#include <algorithm>
#include <array>

#include "Utils/Logger.hpp"
#include "Vision/RegionOCRer.h"

// 双芯片 of 库存合成 (maa-webui DESIGN 7.2): dual chips made in a factory after the workshop's items. Modelled on
// MaaCore's own OperProgressProcessTask::manufacture_dual_chip, record_factory_state and restore_factory_state, whose
// tasks it uses where they fit.
//
// For each class in the plan's order (先锋, 近卫, 重装, 狙击, 术师, 医疗, 辅助, 特种): n = the smallest of target - stock,
// 芯片组 / 2, 芯片助剂 left and 10 (each takes 5 of the factory's 54 places); 芯片助剂 is shared, so one class is filled
// before the next gets any. Nothing is bought or converted; a class that cannot be made says why in a normal line.
// Nothing to make at all: no navigation.
//
// In a factory: the base view (as for the workshop), a 制造站 tile looked for first and the view swiped to the left only
// when none is there (up to 3 times), the tile found by its colour stripe (MaaCore's InfrastMfg / InfrastMfgMini) and
// tapped; a tile with finished goods only collects them at the first tap, so while the base view still shows it is
// tapped again, at most 3 times. The bottom left button, then the production page must show (its facility list tab, as
// MaaCore's OperProgress@MfgPage); another facility is left with the back arrow. The line's product is recorded by its
// flag (赤金, 作战记录, 源石碎片, 芯片); not recognised: nothing is changed. Per class: the product list, the chip tab, the
// class's dual chip (MaaCore's tasks); the page must show its change dialog (a short ingredient keeps the list open:
// skipped); + n - 1 times, the number read back (anything but n: the cross, skipped); the check and MaaCore's final
// confirmation; the dialog must go within about 10 s (else the cross, skipped); the page must show a chip product; a wait of 1 s a unit and a margin; 收取. The stock follows: + n dual
// chips, - 2n 芯片组, - n 芯片助剂, with a crafted line carrying the ids. Afterwards the line is set back to what it
// made, always (MaaCore's chains, which set the number to the most), up to 3 tries, each checked by the product's flag;
// a line that made chips is left as it is, as MaaCore does. A line not set back is an ERROR naming the product, and the
// step fails; Stop while the line is changed is a WARN saying the same. Dry mode: up to the chip list, each wanted class
// looked for without a tap, back with the back arrow; nothing changed.

namespace
{
constexpr int PerRunMax = 10;
constexpr int EnterAttempts = 3;
constexpr int TileTapsMax = 3;
constexpr int RestoreTries = 3;
// More looks for the 产品 label that opens the product list, about 0.65 s each: after 收取 it is out of sight for some
// seconds (between 3 and 6 on a device).
constexpr int ProductListRetries = 10;
// After the confirmation the 执行更改? dialog stays on screen until the game's server has answered. A look right after
// it still finds the dialog on a fast device, the change taken all the same (MuMu on a PC, 0.6 s after the tap, seen
// 2026-12-31). So the dialog gets this many looks to go, with a pause before each further one, about 10 s in all,
// before the change counts as not taken.
constexpr int PopupGoneLooks = 8;
constexpr long PopupGonePauseMs = 1000;

const std::string TaskBaseView = "MaaCPFSStockBaseView";
const std::string TaskBack = "MaaCPFSStockBack";
const std::string TaskButton = "MaaCPFSStockProcessButton";
const std::string TaskSwipeLeft = "MaaCPFSStockBaseSwipeLeft";
const std::string TaskTile = "MaaCPFSStockMfgTile";
const std::string TaskTileMini = "MaaCPFSStockMfgTileMini";
const std::string TaskPage = "MaaCPFSStockMfgPage";
const std::string TaskProductPrefix = "MaaCPFSStockMfgProduct";
const std::string TaskPopup = "MaaCPFSStockChangePopup";
const std::string TaskCount = "MaaCPFSStockChipCount";
const std::string TaskCancel = "MaaCPFSStockChipCancel";
const std::string TaskCollect = "MaaCPFSStockMfgCollect";
const std::string TaskSeenPrefix = "MaaCPFSStockDualchipSeen-";

// MaaCore's own tasks.
const std::string TaskProductList = "ChooseProductList";
const std::string TaskChipTab = "ChooseChipTab";
const std::string TaskChipTabShown = "ChooseChipTabSelected";
const std::string TaskChoosePrefix = "ChooseDualchip-";
const std::string TaskIncrease = "ClickProductIncrease";
const std::string TaskConfirm = "ConfirmProductChange";
const std::string TaskVerifyPrefix = "VerifyProductChangedTo";

struct Role
{
    std::string_view id;
    std::string_view role;
};

constexpr std::array<Role, 8> Roles { {
    { "3213", "Pioneer" },
    { "3223", "Warrior" },
    { "3233", "Tank" },
    { "3243", "Sniper" },
    { "3253", "Caster" },
    { "3263", "Medic" },
    { "3273", "Support" },
    { "3283", "Special" },
} };

// What a factory line makes, as MaaCore records it, and MaaCore's chain that sets it back (empty: left as it is).
struct Product
{
    std::string_view key;
    std::string_view name;
    std::string_view restore;
};

constexpr std::array<Product, 4> Products { {
    { "PureGold", "赤金", "ChoosePureGoldTab" },
    { "BattleRecord", "作战记录", "ChooseBattleRecord" },
    { "OriginiumShard", "源石碎片", "ChooseOriginiumShardTab" },
    { "Chip", "芯片", "" },
} };

std::string role_of(const std::string& id)
{
    for (const Role& role : Roles) {
        if (role.id == id) {
            return std::string(role.role);
        }
    }
    return {};
}

long stock_of(const std::map<std::string, long>& stock, const std::string& id)
{
    const auto found = stock.find(id);
    return found == stock.end() ? 0 : found->second;
}
}

// The number of a class to make now, and why it is fewer than its need (empty when it is not). `catalyst` is the
// 芯片助剂 left for this class, after what the classes before it will use.
int asst::maacpfs::CraftPlugin::chip_units(
    const ChipClass& chip,
    long need,
    long catalyst,
    const Stock& stock,
    std::string& why) const
{
    const long packs = stock_of(stock, chip.pack);
    const long by_packs = packs / chip.packs_each;
    const long by_catalyst = catalyst / chip.catalyst_each;
    long units = need;
    why.clear();
    const std::string pack = name_of(chip.pack) + " [" + chip.pack + "]";
    const std::string helper = name_of(chip.catalyst) + " [" + chip.catalyst + "]";
    if (unread(chip.pack) || unread(chip.catalyst)) {
        why = "the number of " + (unread(chip.pack) ? pack : helper) + " in the depot could not be read";
        return 0;
    }
    if (by_packs < units) {
        units = by_packs;
        why = by_packs == 0 ? "fewer than " + std::to_string(chip.packs_each) + " " + pack + " (" +
                                  std::to_string(packs) + ")"
                            : std::to_string(packs) + " " + pack + " are enough for " + std::to_string(by_packs);
    }
    if (by_catalyst < units) {
        units = by_catalyst;
        why = by_catalyst == 0 ? "no " + helper + " left for it"
                               : std::to_string(catalyst) + " " + helper + " left for it";
    }
    if (PerRunMax < units) {
        units = PerRunMax;
        why = "at most " + std::to_string(PerRunMax) + " a class and run (the factory's places)";
    }
    return static_cast<int>(std::max(units, 0L));
}

// The production page of a factory, from anywhere in the base.
bool asst::maacpfs::CraftPlugin::enter_factory()
{
    for (int attempt = 0; attempt < EnterAttempts; ++attempt) {
        if (!to_base()) {
            return false;
        }
        // The base view keeps its scroll: look first, swipe to the left only when no factory is there.
        bool tapped = false;
        for (int swipe = 0; swipe < 4 && !tapped && !need_exit(); ++swipe) {
            if (swipe > 0) {
                run_task(TaskSwipeLeft, 0);
            }
            tapped = run_task(TaskTile, 1) || run_task(TaskTileMini, 0);
        }
        if (need_exit()) {
            return false;
        }
        if (!tapped) {
            continue;
        }
        // A tile with finished goods only collects them: the base view is still there, so tap it again.
        for (int tap = 1; tap < TileTapsMax && run_task(TaskBaseView, 1); ++tap) {
            if (need_exit() || !(run_task(TaskTile, 1) || run_task(TaskTileMini, 0))) {
                break;
            }
        }
        if (need_exit()) {
            return false;
        }
        if (run_task(TaskBaseView, 0)) {
            continue;
        }
        run_task(TaskButton, 0);
        if (run_task(TaskPage, 2)) {
            return !need_exit();
        }
        // not a factory: the next attempt leaves it with the back arrow (to_base)
    }
    return false;
}

// The production page again, with the back arrow (from the product list) when it is not shown.
bool asst::maacpfs::CraftPlugin::back_to_page()
{
    for (int step = 0; step < 3; ++step) {
        if (run_task(TaskPage, 0) && !run_task(TaskChipTabShown, 0)) {
            return !need_exit();
        }
        if (need_exit()) {
            return false;
        }
        run_task(TaskBack, 0);
    }
    return !need_exit() && run_task(TaskPage, 1);
}

std::optional<size_t> asst::maacpfs::CraftPlugin::record_product()
{
    for (int look = 0; look < 2; ++look) {
        for (size_t index = 0; index < Products.size(); ++index) {
            if (need_exit()) {
                return std::nullopt;
            }
            if (run_task(TaskProductPrefix + std::string(Products[index].key), 0)) {
                return index;
            }
        }
    }
    return std::nullopt;
}

// Sets the line back to what it made with MaaCore's chain, which selects the product, sets the number to the most and
// confirms; each try checked by the product's flag.
bool asst::maacpfs::CraftPlugin::restore_product(size_t index)
{
    const Product& before = Products[index];
    if (before.restore.empty()) {
        return true;
    }
    for (int attempt = 0; attempt < RestoreTries; ++attempt) {
        if (need_exit()) {
            return false;
        }
        back_to_page();
        if (run_task(TaskVerifyPrefix + std::string(before.key), 0) && !need_exit()) {
            return true;
        }
        run_task(TaskProductList, ProductListRetries);
        run_task(std::string(before.restore), 1);
        if (run_task(TaskVerifyPrefix + std::string(before.key), 1) && !need_exit()) {
            return true;
        }
    }
    return false;
}

// The chip list: the product list, the chip tab, made sure of.
bool asst::maacpfs::CraftPlugin::open_chip_list()
{
    run_task(TaskProductList, ProductListRetries);
    run_task(TaskChipTab, 1);
    return !need_exit() && run_task(TaskChipTabShown, 1);
}

asst::maacpfs::CraftPlugin::ChipClassEnd
    asst::maacpfs::CraftPlugin::make_chip_class(const ChipClass& chip, int units, Stock& stock, bool& changed)
{
    const std::string label = name_of(chip.id) + " [" + chip.id + "]";
    if (!open_chip_list()) {
        if (need_exit()) {
            return ChipClassEnd::Stopped;
        }
        say("WARN", label + ": the factory's chip list did not open; no dual chip is made");
        back_to_page();
        return ChipClassEnd::Lost;
    }
    const bool chosen_task = run_task(TaskChoosePrefix + role_of(chip.id), 1);
    if (need_exit()) {
        return ChipClassEnd::Stopped;
    }
    if (!chosen_task) {
        say("WARN", label + ": not found in the factory's chip list; skipped");
        return back_to_page() ? ChipClassEnd::Skipped : ChipClassEnd::Lost;
    }
    if (!run_task(TaskPopup, 1)) {
        if (need_exit()) {
            return ChipClassEnd::Stopped;
        }
        say("WARN", label + ": the game did not take it (an ingredient is short); skipped");
        return back_to_page() ? ChipClassEnd::Skipped : ChipClassEnd::Lost;
    }
    for (int press = 1; press < units; ++press) {
        if (need_exit()) {
            return ChipClassEnd::Stopped;
        }
        run_task(TaskIncrease, 0);
    }
    const auto chosen = read_number(TaskCount);
    if (need_exit()) {
        return ChipClassEnd::Stopped;
    }
    if (!chosen || *chosen != units) {
        if (chosen) {
            say("WARN", label + ": the number chosen was read as " + std::to_string(*chosen) + ", not " +
                            std::to_string(units) + "; cancelled, skipped");
        }
        else {
            say("WARN", label + ": the number chosen could not be read; cancelled, skipped");
        }
        run_task(TaskCancel, 0);
        return back_to_page() ? ChipClassEnd::Skipped : ChipClassEnd::Lost;
    }
    run_task(TaskConfirm, 1);
    changed = true;
    if (need_exit()) {
        return ChipClassEnd::Stopped;
    }
    bool taken = false;
    for (int look = 0; look < PopupGoneLooks && !taken; ++look) {
        if (look > 0 && !wait_ms(PopupGonePauseMs)) {
            return ChipClassEnd::Stopped;
        }
        taken = !run_task(TaskPopup, 0);
        if (need_exit()) {
            return ChipClassEnd::Stopped;
        }
    }
    if (!taken) {
        say("WARN", label + ": the change was not taken; cancelled, skipped");
        run_task(TaskCancel, 0);
        return back_to_page() ? ChipClassEnd::Skipped : ChipClassEnd::Lost;
    }
    if (!run_task(TaskProductPrefix + "Chip", 1)) {
        if (need_exit()) {
            return ChipClassEnd::Stopped;
        }
        say("WARN", label + ": the page does not show a chip product after the change; not counted");
        return back_to_page() ? ChipClassEnd::Skipped : ChipClassEnd::Lost;
    }
    // 1 s a unit on the device, plus a margin.
    if (!wait_ms(static_cast<long>(units) * m_settings.factory_unit_ms + m_settings.factory_margin_ms)) {
        return ChipClassEnd::Stopped;
    }
    run_task(TaskCollect, 0);
    stock[chip.id] += units;
    stock[chip.pack] = std::max(stock[chip.pack] - static_cast<long>(units) * chip.packs_each, 0L);
    stock[chip.catalyst] = std::max(stock[chip.catalyst] - static_cast<long>(units) * chip.catalyst_each, 0L);
    say("INFO",
        "crafted " + std::to_string(units) + " [" + chip.id + "] in the factory, from " +
            std::to_string(units * chip.packs_each) + " [" + chip.pack + "] and " +
            std::to_string(units * chip.catalyst_each) + " [" + chip.catalyst + "]",
        json::object {
            { "item", chip.id },
            { "units", units },
            { "used",
              json::object {
                  { chip.pack, units * chip.packs_each },
                  { chip.catalyst, units * chip.catalyst_each },
              } },
        });
    return ChipClassEnd::Made;
}

asst::maacpfs::CraftPlugin::ChipEnd asst::maacpfs::CraftPlugin::dry_chips(const std::vector<ChipClass>& classes)
{
    if (!enter_factory()) {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        say("WARN", "dry run: the production page of a factory was not reached");
        return ChipEnd::Done;
    }
    const auto before = record_product();
    if (before) {
        say("INFO", "dry run: the factory's line makes " + std::string(Products[*before].name));
    }
    else {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        say("WARN", "dry run: the factory's product was not recognised; a run would change nothing");
    }
    if (!open_chip_list()) {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        say("WARN", "dry run: the factory's chip list did not open");
        back_to_page();
        return need_exit() ? ChipEnd::Cancelled : ChipEnd::Done;
    }
    size_t found = 0;
    for (const ChipClass& chip : classes) {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        const std::string label = name_of(chip.id) + " [" + chip.id + "]";
        if (run_task(TaskSeenPrefix + role_of(chip.id), 1)) {
            ++found;
            say("INFO", "dry run: " + label + ": found in the factory's chip list");
        }
        else {
            say("WARN", "dry run: " + label + ": not found in the factory's chip list");
        }
    }
    const bool back = back_to_page();
    if (need_exit()) {
        return ChipEnd::Cancelled;
    }
    say(back ? "INFO" : "WARN",
        "dry run: " + std::to_string(found) + " of " + std::to_string(classes.size()) +
            " dual chips found in the factory's chip list; " +
            (back ? "back on the production page" : "the production page did not show again") +
            "; nothing was made");
    return ChipEnd::Done;
}

asst::maacpfs::CraftPlugin::ChipEnd
    asst::maacpfs::CraftPlugin::dual_chips(Stock& stock, const std::vector<ChipClass>& classes, bool dry)
{
    if (dry) {
        return dry_chips(classes);
    }
    std::vector<int> planned(classes.size(), 0);
    int classes_to_make = 0;
    for (size_t index = 0; index < classes.size(); ++index) {
        const ChipClass& chip = classes[index];
        const long have = stock_of(stock, chip.id);
        const long need = chip.target - have;
        if (need <= 0) {
            continue;
        }
        // 芯片助剂 is shared: what the classes before this one will use is not there for it.
        long reserved = 0;
        for (size_t before = 0; before < index; ++before) {
            reserved += static_cast<long>(planned[before]) * classes[before].catalyst_each;
        }
        std::string why;
        const int units = chip_units(chip, need, stock_of(stock, chip.catalyst) - reserved, stock, why);
        planned[index] = units;
        const std::string label = name_of(chip.id) + " [" + chip.id + "]: " + std::to_string(have) + " of " +
                                  std::to_string(chip.target);
        if (units <= 0) {
            say("INFO", label + "; not made: " + why);
        }
        else {
            say("INFO", label + ", making " + std::to_string(units) + (why.empty() ? "" : " (" + why + ")"));
            ++classes_to_make;
        }
    }
    if (classes_to_make == 0) {
        say("INFO", "dual chips: nothing to make");
        return ChipEnd::Done;
    }
    if (need_exit()) {
        return ChipEnd::Cancelled;
    }
    if (!enter_factory()) {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        say("WARN", "dual chips: the production page of a factory was not reached; nothing was made");
        return ChipEnd::Failed;
    }
    const auto before = record_product();
    if (!before) {
        if (need_exit()) {
            return ChipEnd::Cancelled;
        }
        say("WARN", "dual chips: the factory's product was not recognised, so it could not be set back; nothing was "
                    "changed");
        return ChipEnd::Done;
    }
    const Product& product = Products[*before];
    bool changed = false;
    bool lost = false;
    bool cancelled = false;
    int made = 0;
    int units_made = 0;
    for (size_t index = 0; index < classes.size() && !lost && !cancelled; ++index) {
        if (planned[index] <= 0) {
            continue;
        }
        if (need_exit()) {
            cancelled = true;
            break;
        }
        switch (make_chip_class(classes[index], planned[index], stock, changed)) {
        case ChipClassEnd::Made:
            ++made;
            units_made += planned[index];
            break;
        case ChipClassEnd::Skipped:
            break;
        case ChipClassEnd::Lost:
            lost = true;
            break;
        case ChipClassEnd::Stopped:
            cancelled = true;
            break;
        }
    }
    const std::string by_hand = "stopped while a factory line was changed to dual chips; it made " +
                                std::string(product.name) + " before and has to be set back by hand";
    if (cancelled || need_exit()) {
        if (changed && !product.restore.empty()) {
            say("WARN", by_hand);
        }
        return ChipEnd::Cancelled;
    }
    const bool restored = restore_product(*before);
    if (need_exit()) {
        if (changed && !product.restore.empty()) {
            say("WARN", by_hand);
        }
        return ChipEnd::Cancelled;
    }
    if (!restored) {
        say("ERROR", "the factory line could not be set back to " + std::string(product.name) +
                         ", which it made before; it has to be set back by hand");
        return ChipEnd::Failed;
    }
    const std::string line = product.restore.empty()
                                 ? "the line made chips before and is left on dual chips, as MaaCore does"
                             : changed ? "the line makes its product again"
                                       : "the line was not changed";
    say(lost ? "WARN" : "INFO",
        "dual chips: " + std::to_string(units_made) + " made in " + std::to_string(made) + " of " +
            std::to_string(classes_to_make) + " classes; " + line +
            (lost ? "; the factory's pages were lost on the way" : ""));
    return lost ? ChipEnd::Failed : ChipEnd::Done;
}
