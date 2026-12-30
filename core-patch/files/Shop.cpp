#include <algorithm>
#include <array>
#include <cctype>
#include <cstdlib>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <vector>

#include "Common/AsstTypes.h"
#include "Config/Miscellaneous/OcrConfig.h"
#include "Controller/Controller.h"
#include "CraftPlugin.h"
#include "Task/ProcessTask.h"
#include "Utils/Logger.hpp"
#include "Vision/OCRer.h"

// 情报凭证区 of 凭证交易所, the shop of the purple certificates: everything that is in stock is bought, the most of
// each, except what the settings name. It follows MaaCore's own shops step by step:
//   the way in            Store@Begin, then the zone by its name, as 绿票商店 and 黄票商店 (...@Store@ChooseTicketType)
//   which item            as 活动商店 with a blacklist (EventShopTaskPlugin): what the page shows, in rows from the
//                         left, the first whose name holds no word of the blacklist. MaaCore's certificate shops know
//                         their few items by picture, which a shop that is bought whole cannot
//   the purchase          最多, then 购买物品, then 获得物资 closed by a tap at its lower edge (CreditShop-Bought)
//   too few certificates  最多 leaves 0 (Store@UnderfundedOCR): the window is closed by a tap beside it and the
//                         purchases end there, as in MaaCore's monthly exchange (MonthlyGreenTicketUnderfunded)
//   the next cards        SlowlySwipeToTheRight, ten times at most, as 活动商店 (SS@Store@Swipe)
//   the end               the game stays in the shop, as after MaaCore's shops
// What this shop needs of its own: its zone is below what the list of zones shows at first, so that list is moved up;
// and a card that is sold out stays on the page, greyed, with 剩余0 and a band 售罄, behind those in stock. So 剩余N is
// read with the name, and a sold-out card ends the search (MaaCore's monthly exchange ends on such a card too, which
// it knows by its picture).
//
// The page at 1280x720, as seen on a device (2026-12-29): cards 234 px wide in two rows, 254 px from one to the next in
// both directions, the name in a bar on top and 剩余N at the upper right. The Japanese client has the same page with
// its own words (seen 2026-12-30): what is read here goes by its place, not by its word, but for the band 售罄.
namespace
{
constexpr int RowHeight = 254;
constexpr int RowSplit = 392;    // between the two rows of cards
constexpr int NameY = 165;       // in the first row: the middle of the name bar
constexpr int StockY = 203;      // and of 剩余N
constexpr int CardHalf = 117;
constexpr int WholeLeft = 360;   // the middle of a name whose card is wholly on the page, at least
constexpr int WholeRight = 1165; // and at most
constexpr int NameToTap = 105;   // from a name down onto the picture of its card
constexpr int PurchasesMax = 100; // EventShopTaskPlugin::MaxPurchaseTimes
constexpr int SwipesMax = 10;     // EventShopTaskPlugin::MaxSwipeTimes
const asst::Rect CardsRoi { 250, 140, 1030, 500 };
// The band across a card that is sold out: 售罄 (also on the Taiwanese client), 完売 on the Japanese one, and OUT OF STOCK
// beside either; Sold Out and 매진 are the English and the Korean client's words in the game's text table.
constexpr std::array<std::string_view, 6> SoldOut { "售罄", "完売", "STOCK", "Sold Out", "SOLD OUT", "매진" };

// The last run of digits in `text`; none: nullopt.
std::optional<int> number_in(const std::string& text)
{
    std::string digits;
    bool open = false;
    for (const char character : text) {
        if (std::isdigit(static_cast<unsigned char>(character))) {
            if (!open) {
                digits.clear();
                open = true;
            }
            digits.push_back(character);
        }
        else {
            open = false;
        }
    }
    if (digits.empty() || digits.size() > 6) {
        return std::nullopt;
    }
    return std::atoi(digits.c_str());
}

std::string joined(const std::set<std::string>& names)
{
    std::string text;
    for (const std::string& name : names) {
        text += (text.empty() ? "" : ", ") + name;
    }
    return text;
}
}

std::vector<asst::maacpfs::CraftPlugin::Card> asst::maacpfs::CraftPlugin::read_cards(bool& sold_out)
{
    sold_out = false;
    OCRer analyzer(ctrler()->get_image());
    analyzer.set_roi(CardsRoi);
    const auto read = analyzer.analyze();
    if (!read) {
        return {};
    }

    struct Text
    {
        int x = 0;
        int row = 0;
        std::string text;
    };
    std::vector<Text> names;
    std::vector<Text> stocks;
    std::vector<Text> bands; // 售罄, across the middle of a card that is sold out
    for (const auto& found : *read) {
        Text text { found.rect.x + found.rect.width / 2, 0, found.text };
        const int middle = found.rect.y + found.rect.height / 2;
        text.row = middle < RowSplit ? 0 : 1;
        const bool band = std::any_of(SoldOut.begin(), SoldOut.end(), [&](std::string_view word) {
            return text.text.find(word) != std::string::npos;
        });
        if (band) {
            sold_out = true;
            bands.push_back(std::move(text));
            continue;
        }
        const int y = middle - RowHeight * text.row;
        if (std::abs(y - NameY) <= 14) {
            names.push_back(std::move(text));
        }
        else if (std::abs(y - StockY) <= 14) {
            stocks.push_back(std::move(text));
        }
    }

    std::vector<Card> cards;
    for (const Text& name : names) {
        if (name.x < WholeLeft || name.x > WholeRight || name.text.empty()) {
            continue;
        }
        Card card;
        card.name = name.text;
        card.tap = Point(name.x, NameY + RowHeight * name.row + NameToTap);
        card.column = name.x;
        card.row = name.row;
        for (const Text& stock : stocks) {
            if (stock.row == name.row && stock.x > name.x + 20 && stock.x < name.x + CardHalf + 10) {
                card.stock = number_in(stock.text).value_or(-1);
            }
        }
        // The band says it as well, where the greyed 剩余0 was not read.
        const bool banded = std::any_of(bands.begin(), bands.end(), [&](const Text& band) {
            return band.row == name.row && std::abs(band.x - name.x) <= CardHalf;
        });
        if (banded) {
            card.stock = 0;
        }
        if (card.stock == 0) {
            sold_out = true;
        }
        cards.push_back(std::move(card));
    }
    // As 活动商店 takes them (sort_by_horizontal_): the upper row from the left, then the lower one.
    std::sort(cards.begin(), cards.end(), [](const Card& left, const Card& right) {
        return left.row != right.row ? left.row < right.row : left.column < right.column;
    });
    return cards;
}

// As EventShopTaskPlugin::is_blacklisted: a word of the blacklist is a part of the name, both after MaaCore's folding
// of the characters that a reading mixes up.
bool asst::maacpfs::CraftPlugin::shop_skips(const std::string& name) const
{
    const auto& config = OcrConfig::get_instance();
    const std::string folded = config.process_equivalence_class(name);
    return std::any_of(m_settings.shop.skip.begin(), m_settings.shop.skip.end(), [&](const std::string& word) {
        return folded.find(config.process_equivalence_class(word)) != std::string::npos;
    });
}

bool asst::maacpfs::CraftPlugin::open_intel_zone()
{
    // MaaCore's own way into 凭证交易所, from the main screen or from anywhere its quick menu reaches.
    if (!run_task("Store@Begin", 5)) {
        return false;
    }
    // 情报凭证区 is the last of the list at the left, below what the list shows at first.
    for (int attempt = 0; attempt < 3 && !need_exit(); ++attempt) {
        run_task("MaaCPFSShopZoneSwipe", 0);
        if (run_task("MaaCPFSShopIntel", 3) && detect_task("MaaCPFSShopIntelOpen")) {
            // The cards to their beginning, as 黄票商店 goes back: the page stays where it was left.
            run_task("MaaCPFSShopPageBack", 0);
            return true;
        }
    }
    return false;
}

asst::maacpfs::CraftPlugin::Bought asst::maacpfs::CraftPlugin::buy_card(const Card& card, int& units)
{
    units = 0;
    if (!ctrler()->click(card.tap) || !wait_ms(800)) {
        return need_exit() ? Bought::Stopped : Bought::NotOpened;
    }
    if (!run_task("MaaCPFSShopMost", 5)) {
        return need_exit() ? Bought::Stopped : Bought::NotOpened;
    }
    // The chosen number, for the log only: MaaCore's shops do not read it.
    units = read_number("MaaCPFSShopAmount").value_or(0);
    if (run_task("MaaCPFSShopUnderfunded", 0)) {
        run_task("MaaCPFSShopCancel", 0);
        return Bought::Short;
    }
    if (need_exit()) {
        return Bought::Stopped;
    }
    if (m_settings.shop.dry) {
        // Everything but the tap: 购买物品 has to be there to be found.
        const bool seen = run_task("MaaCPFSShopBuySeen", 3);
        run_task("MaaCPFSShopCancel", 0);
        return seen ? Bought::Dry : Bought::NotOpened;
    }
    if (!run_task("MaaCPFSShopBuy", 3)) {
        return need_exit() ? Bought::Stopped : Bought::NotOpened;
    }
    if (!run_task("MaaCPFSStockReward", 12)) {
        return need_exit() ? Bought::Stopped : Bought::Unknown;
    }
    return Bought::Yes;
}

bool asst::maacpfs::CraftPlugin::run_shop()
{
    const bool dry = m_settings.shop.dry;
    if (!open_intel_zone()) {
        if (!need_exit()) {
            say("ERROR", "情报凭证区 of 凭证交易所 could not be opened; nothing is bought");
        }
        return false;
    }

    const auto had = read_number("MaaCPFSShopBalance");
    if (had) {
        say("INFO", std::to_string(*had) + " certificates");
    }
    if (dry) {
        say("INFO", "dry run: nothing is bought");
    }

    std::set<std::string> left_out; // in stock and on the blacklist
    std::set<std::string> looked;   // a dry run: the cards it has opened
    std::string short_of;           // the item the certificates did not reach for
    int kinds = 0;
    int swipes = 0;
    bool unread_said = false;
    while (!need_exit() && short_of.empty()) {
        bool sold_out = false;
        std::vector<Card> cards = read_cards(sold_out);
        const bool doubtful = cards.empty() || std::any_of(cards.begin(), cards.end(), [](const Card& card) {
            return card.stock < 0;
        });
        if (doubtful) {
            // The page may not have settled yet.
            wait_ms(1200);
            cards = read_cards(sold_out);
        }
        if (need_exit()) {
            break;
        }
        // A page of sold-out cards whose greyed names were not read is still the end of what is in stock.
        if (cards.empty() && !sold_out) {
            say("WARN", "ended early: the page of the shop could not be read");
            return false;
        }
        const Card* wanted = nullptr;
        for (const Card& card : cards) {
            if (card.stock < 0 && !unread_said) {
                unread_said = true;
                say("WARN", "the stock of " + card.name + " could not be read; it is left alone");
            }
            if (card.stock <= 0) {
                continue;
            }
            if (shop_skips(card.name)) {
                left_out.insert(card.name);
            }
            else if (wanted == nullptr && !looked.contains(card.name)) {
                wanted = &card;
            }
        }

        if (wanted == nullptr) {
            // Nothing more on this page. What is in stock comes first, so behind a sold-out card there is nothing.
            if (sold_out || swipes >= SwipesMax) {
                break;
            }
            run_task("MaaCPFSShopPageSwipe", 0);
            ++swipes;
            continue;
        }
        if (kinds >= PurchasesMax) {
            say("WARN", "ended early: " + std::to_string(PurchasesMax) + " purchases are the most of a run");
            return false;
        }

        const Card card = *wanted;
        int units = 0;
        switch (buy_card(card, units)) {
        case Bought::Yes:
            ++kinds;
            if (units > 0) {
                say("INFO", "bought " + card.name + " ×" + std::to_string(units));
            }
            else {
                say("INFO", "bought " + card.name);
            }
            break;
        case Bought::Dry:
            ++kinds;
            looked.insert(card.name);
            say("INFO", "dry run: would buy " + card.name + " ×" + std::to_string(units));
            break;
        case Bought::Short:
            short_of = card.name;
            break;
        case Bought::NotOpened:
            say("WARN", "ended early: the purchase window of " + card.name + " did not open");
            return false;
        case Bought::Unknown:
            say("WARN", "ended early: after 购买物品 for " + card.name + " no 获得物资 showed; look at the shop");
            return false;
        case Bought::Stopped:
            break;
        }
    }

    if (!left_out.empty()) {
        say("INFO", "left in the shop as set: " + joined(left_out));
    }
    if (need_exit()) {
        say("WARN", "cancelled; purchases made: " + std::to_string(kinds));
        return false;
    }
    if (!short_of.empty()) {
        say("WARN", "not enough certificates for " + short_of + "; the purchases end here");
    }
    const auto has = read_number("MaaCPFSShopBalance");
    if (dry) {
        say("INFO", "dry run: purchases that would be made: " + std::to_string(kinds));
    }
    else if (kinds == 0 && !short_of.empty()) {
        // Said above.
    }
    else if (kinds == 0 && has) {
        say("INFO", "nothing to buy; certificates left: " + std::to_string(*has));
    }
    else if (kinds == 0) {
        say("INFO", "nothing to buy");
    }
    else if (had && has && *had >= *has) {
        say("INFO", "finished: " + std::to_string(kinds) + " purchases for " + std::to_string(*had - *has) +
                        " certificates, " + std::to_string(*has) + " left");
    }
    else {
        say("INFO", "finished: purchases made: " + std::to_string(kinds));
    }
    return true;
}
