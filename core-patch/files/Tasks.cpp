#include "Tasks.h"

#include <mutex>
#include <string_view>

#include "Config/TaskData.h"
#include "Utils/Logger.hpp"

// Our tasks, at 1280x720 like MaaCore's own (maa-webui's native/synthesis_tasks.json, renamed). Names without `@` do
// not inherit from MaaCore's tasks. A task with a base task or a prefix does not inherit the base's template name,
// not even one the base names itself (seen on a device: MaaCPFSSynthesisStart looked for MaaCPFSSynthesisStart.png),
// so every template here is named.
//
// Page readings of a workshop recipe page (NumberOcrReplace regions):
//   MaaCPFSSynthesisCount       the selected number, large yellow digits, left of the 需加工 / 已满足 tag
//   MaaCPFSSynthesisMoraleCost  morale the selection costs, white (on red when overloaded); 0 with no operator
//   MaaCPFSSynthesisMoneyCost   龙门币 the selection costs, blue digits (gray about 140 to 150), 0 for some recipes
//   MaaCPFSSynthesisMorale      the stationed operator's morale left: of 16/24 the reading stops at the slash
//   MaaCPFSSynthesisFewest      the 最少 button, back to one unit when the number on the page is not known
//   MaaCPFSSynthesisStart       开始加工 without MaaCore's chain after it, which the plugin then looks for longer
// 库存合成:
//   MaaCPFSStockRecipePage      a recipe page of the workshop, by its + button (no text)
//   MaaCPFSStockWorkshopFlag    the workshop's title flag: about 0.95 on its recipe pages, 0.79 on its facility view,
//                               0.62 on a factory's
//   MaaCPFSStock@...            MaaCore's InfrastBegin chain under this prefix ends on the base view without opening
//                               the notifications; the wait lets the base view settle before its tiles are tapped
//   MaaCPFSStockBaseView        the base view, by its 进驻总览 button: the only proof that it is reached
//   MaaCPFSStockBack            the back arrow at the top left: one level up
//   MaaCPFSStockReward          a 获得物资 screen left open, closed as MaaCore's CreditShop-Bought does
//   MaaCPFSStockBaseSwipe       MaaCore's swipe to the right of the base view, where the workshop is
//   MaaCPFSStockProcessingTile  the workshop's tile by MaaCore's templates (the base view keeps its scroll, so never a
//                               fixed position)
//   MaaCPFSStockProcessButton   the bottom left button of a facility view, which opens a recipe page
//   MaaCPFSStockNoOperator      the empty operator slot (MaaCore's template), without a tap: about 0.95 on an empty
//                               slot, 0.16 with an operator
//   MaaCPFSStockStationedInfo   进驻信息: opens the panel of the stationed operators, closes it when open
//   MaaCPFSStockClearRoom       清空 at the top of the open panel: no confirmation, then a request of 1 to 3 s. With the
//                               panel closed the top bar's 龙门币 count is there, so it is tapped only right after
//                               进驻信息 in the workshop's view
//   MaaCPFSStockOpenList        the centre hexagon of a recipe page opens the list, always on 基建材料
//   MaaCPFSStockCategory*       the list's first tab, 精英材料 (gold and purple) and 技巧概要
//   MaaCPFSStockListSwipe       the list up, 350 px in 200 ms, then MaaCore's extra swipe to the left, which stops the
//                               fling: 290 to 330 px a swipe on the device, less than the names' region
// The look before a task (close_popups), with MaaCore's own templates and regions:
//   MaaCPFSClearBack            the back arrow as MaaCore's ReturnButton knows it, without a tap: such a page is one
//                               the task leaves by itself, or the one it is meant to start on
//   MaaCPFSClearClose*          the X of an announcement or an event's popup, as MaaCore's CloseAnno, CloseAnnoTexas and
//                               CloseAnnoSpecialAccess, which 开始唤醒 closes on the main screen: tapped
//   MaaCPFSClearNothing         neither: nothing is done
// 情报凭证区 of 凭证交易所 (Shop.cpp), reached by MaaCore's own Store@Begin; the steps are those of MaaCore's shops:
//   MaaCPFSShopZoneSwipe        the list of the zones at the left, up: 情报凭证区 is its last entry, out of sight at first
//   MaaCPFSShopIntel            that entry, by its name: tapped (as ...@Store@ChooseTicketType). MAA's resource has
//                               no word for this zone, so the name of every client is written here: 情报凭证区, 情報資格証
//                               (seen on a device), and from the game's own text table 情報憑證區, Intelligence
//                               Certification (its first word, which no other zone has) and 정보증명서, not yet seen
//   MaaCPFSShopIntelOpen        关于情报凭证区 at the lower left, which only that zone has, without a tap (情報資格証について,
//                               關於情報憑證區, About Intelligence Certification Area, 정보증명서 설명); the region is wide
//                               enough for the English line
//   MaaCPFSShopPageBack         the cards to their beginning: MaaCore's SlowlySwipeToTheLeft six times, as 黄票商店
//                               goes back (YellowTicket@Store@Swipe). The page stays where it was left, also when the
//                               shop is entered again, and once (as 绿票商店) reaches the beginning from two columns on
//                               only (seen on a device: a run started in the middle of the cards)
//   MaaCPFSShopPageSwipe        the next cards (MaaCore's SlowlySwipeToTheRight, with the wait of SS@Store@Swipe)
//   MaaCPFSShopMost             最多 of the purchase window: tapped. MaaCore's own step of 绿票商店, so the word is the
//                               one MAA's resource has for the client (Max, 최대)
//   MaaCPFSShopUnderfunded      the chosen number is 0: too few certificates (Store@UnderfundedOCR, 绿票商店's region)
//   MaaCPFSShopCancel           a tap beside the purchase window, which closes it (MonthlyGreenTicketUnderfunded of
//                               MAA v6.24)
//   MaaCPFSShopBuy              购买物品: tapped. MaaCore's own step of 绿票商店, with the client's word (購入, Buy)
//   MaaCPFSShopBuySeen          the same without the tap: what a dry run does in its place
//   MaaCPFSStockReward          获得物资, closed as MaaCore's CreditShop-Bought does (see above)
//   MaaCPFSShopAmount           the number chosen in the window, dark on light: for the log only
//   MaaCPFSShopBalance          the purple certificates, the last number of the top bar: for the log only
// 双芯片:
//   MaaCPFSStockBaseSwipeLeft   the base view to its left side, where the factories are
//   MaaCPFSStockMfgTile(Mini)   a factory's tile by its colour stripe (MaaCore's InfrastMfg, InfrastMfgMini); the tap goes
//                               right of the stripe, onto the tile
//   MaaCPFSStockMfgPage         a factory's production page, by its facility list tab (as OperProgress@MfgPage)
//   MaaCPFSStockMfgProduct*     what the line makes (the flags MaaCore's record_factory_state looks for)
//   MaaCPFSStockChangePopup     the 执行更改? dialog after a product was chosen, by its check, without a tap
//   MaaCPFSStockChipCount       the number chosen in the dialog, two white digits in the circle
//   MaaCPFSStockChipCancel      the dialog's cross: the line keeps what it made
//   MaaCPFSStockMfgCollect      收取 at the lower right of the production page
//   MaaCPFSStockDualchipSeen-*  dry mode: MaaCore's ChooseDualchip-<role> without its tap

namespace
{
constexpr std::string_view FindPrefix = "MaaCPFSStockFind";
// The two name columns of the workshop's list where a row's icon is wholly on screen, and from a name to its icon.
const json::array NameRoi { 420, 80, 680, 500 };
const json::array NameToIcon { -116, 58, 30, 30 };

constexpr std::string_view OurTasks = R"json({
"MaaCPFSSynthesisCount": {"baseTask": "NumberOcrReplace", "roi": [1040, 338, 115, 70], "binThreshold": [140, 255]},
"MaaCPFSSynthesisMoraleCost": {"baseTask": "NumberOcrReplace", "roi": [1145, 213, 55, 28], "binThreshold": [140, 255]},
"MaaCPFSSynthesisMoneyCost": {"baseTask": "NumberOcrReplace", "roi": [1000, 213, 80, 28], "binThreshold": [120, 255]},
"MaaCPFSSynthesisMorale": {"baseTask": "NumberOcrReplace", "roi": [148, 488, 60, 26], "binThreshold": [140, 255]},
"MaaCPFSSynthesisFewest": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [1180, 455, 60, 40], "preDelay": 0, "postDelay": 400, "next": []},
"MaaCPFSSynthesisStart": {"baseTask": "MiniGame@MaterialSynthesis@Start", "template": "ProcessingStart.png", "next": []},
"MaaCPFSStockRecipePage": {"template": "ProcessingIncrease.png", "roi": [1008, 224, 133, 127]},
"MaaCPFSStockWorkshopFlag": {"template": "ProcessingFlag.png", "roi": [329, 0, 225, 113], "templThreshold": 0.72},
"MaaCPFSStock@InfrastNotification": {"template": "InfrastNotification.png", "roi": [1100, 0, 180, 300], "action": "DoNothing", "postDelay": 3000, "next": []},
"MaaCPFSStock@InfrastEnteredFlag": {"template": "InfrastOverview.png", "templThreshold": 0.95, "roi": [0, 100, 300, 150], "action": "DoNothing", "postDelay": 3000, "next": []},
"MaaCPFSStockBaseView": {"template": "InfrastOverview.png", "templThreshold": 0.95, "roi": [0, 100, 300, 150]},
"MaaCPFSStockBack": {"template": ["Return.png", "Return-White.png"], "templThreshold": [0.8, 0.8], "roi": [0, 0, 180, 80], "action": "ClickSelf", "postDelay": 2000},
"MaaCPFSClearBack": {"template": ["Return.png", "Return-White.png"], "templThreshold": [0.7, 0.7], "roi": [0, 0, 180, 80], "action": "DoNothing", "next": []},
"MaaCPFSClearClose": {"template": "CloseAnno.png", "roi": [1100, 0, 180, 200], "action": "ClickSelf", "postDelay": 2000, "next": []},
"MaaCPFSClearCloseTexas": {"template": "CloseAnnoTexas.png", "roi": [1125, 24, 138, 139], "action": "ClickSelf", "postDelay": 2000, "next": []},
"MaaCPFSClearCloseSpecialAccess": {"template": "CloseAnnoSpecialAccess.png", "roi": [998, 87, 143, 143], "action": "ClickSelf", "postDelay": 2000, "next": []},
"MaaCPFSClearNothing": {"algorithm": "JustReturn", "action": "DoNothing", "next": []},
"MaaCPFSStockReward": {"template": "ItemObtainedIcon.png", "templThreshold": 0.7, "maskRange": [1, 255], "roi": [544, 0, 210, 201], "action": "ClickRect", "specificRect": [645, 665, 1, 1], "preDelay": 1200, "postDelay": 1500},
"MaaCPFSStockBaseSwipe": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [1080, 4, 1, 1], "rectMove": [650, 4, 1, 1], "specialParams": [200, 1, 37, 1], "postDelay": 500, "next": []},
"MaaCPFSStockProcessingTile": {"template": ["InfrastProcessing.png", "InfrastProcessingMini.png"], "templThreshold": [0.95, 0.95], "maskRange": [1, 255], "roi": [0, 94, 1280, 586], "action": "ClickSelf", "postDelay": 3500, "next": []},
"MaaCPFSStockProcessButton": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [245, 615, 30, 30], "postDelay": 2500, "next": []},
"MaaCPFSStockNoOperator": {"template": "ProcessingNoOperator.png", "roi": [7, 233, 231, 248]},
"MaaCPFSStockStationedInfo": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [48, 270, 40, 40], "postDelay": 1500, "next": []},
"MaaCPFSStockClearRoom": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [1178, 21, 40, 20], "postDelay": 3500, "next": []},
"MaaCPFSStockOpenList": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [596, 465, 30, 30], "postDelay": 2000, "next": []},
"MaaCPFSStockCategoryBase": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [105, 113, 30, 30], "postDelay": 1200, "next": []},
"MaaCPFSStockCategoryElite": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [105, 209, 30, 30], "postDelay": 1200, "next": []},
"MaaCPFSStockCategorySkill": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [105, 302, 30, 30], "postDelay": 1200, "next": []},
"MaaCPFSStockListSwipe": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [660, 550, 1, 1], "rectMove": [660, 200, 1, 1], "specialParams": [200, 3, 37, 1], "postDelay": 1200, "next": []},
"MaaCPFSShopZoneSwipe": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [120, 560, 1, 1], "rectMove": [120, 280, 1, 1], "specialParams": [400, 1, 37, 1], "postDelay": 800, "next": []},
"MaaCPFSShopIntel": {"algorithm": "OcrDetect", "text": ["情报凭证区", "情報資格証", "情報憑證區", "Intelligence", "정보증명서"], "roi": [10, 130, 240, 530], "action": "ClickSelf", "postDelay": 1000, "next": []},
"MaaCPFSShopIntelOpen": {"algorithm": "OcrDetect", "text": ["关于情报凭证区", "情報資格証", "關於情報憑證區", "Intelligence", "정보증명서"], "roi": [60, 664, 460, 50], "action": "DoNothing", "next": []},
"MaaCPFSShopPageBack": {"algorithm": "JustReturn", "sub": ["SlowlySwipeToTheLeft*6"], "postDelay": 800, "next": []},
"MaaCPFSShopPageSwipe": {"baseTask": "SlowlySwipeToTheRight", "postDelay": 1000, "next": []},
"MaaCPFSShopMost": {"baseTask": "GreenTicket@Store@ChooseMaxAmount", "postDelay": 600, "next": []},
"MaaCPFSShopUnderfunded": {"baseTask": "NumberOcrReplace", "text": ["0"], "fullMatch": true, "roi": [876, 405, 85, 51], "action": "DoNothing", "next": []},
"MaaCPFSShopCancel": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [1210, 680, 1, 1], "postDelay": 1000, "next": []},
"MaaCPFSShopBuy": {"baseTask": "GreenTicket@Store@Purchase", "next": []},
"MaaCPFSShopBuySeen": {"baseTask": "GreenTicket@Store@Purchase", "action": "DoNothing", "postDelay": 0, "next": []},
"MaaCPFSShopAmount": {"baseTask": "NumberOcrReplace", "roi": [884, 412, 70, 40], "binThreshold": [0, 120]},
"MaaCPFSShopBalance": {"baseTask": "NumberOcrReplace", "roi": [1186, 22, 92, 36], "binThreshold": [200, 255]},
"MaaCPFSStockBaseSwipeLeft": {"algorithm": "JustReturn", "action": "Swipe", "specificRect": [200, 4, 1, 1], "rectMove": [630, 4, 1, 1], "specialParams": [200, 1, 37, 1], "postDelay": 500, "next": []},
"MaaCPFSStockMfgTile": {"template": "PureColorMfg.png", "method": "RGBCount", "pureColor": true, "colorScales": [[[225, 174, 0], [255, 234, 30]], [[225, 174, 40], [255, 234, 100]]], "templThreshold": 0.95, "roi": [0, 200, 820, 520], "action": "ClickSelf", "rectMove": [40, 20, 60, 30], "postDelay": 3500, "next": []},
"MaaCPFSStockMfgTileMini": {"template": "PureColorMfgMini.png", "method": "RGBCount", "pureColor": true, "colorScales": [[[225, 174, 0], [255, 234, 30]], [[225, 174, 40], [255, 234, 100]]], "templThreshold": 0.95, "roi": [0, 240, 640, 400], "action": "ClickSelf", "rectMove": [40, 10, 60, 30], "postDelay": 3500, "next": []},
"MaaCPFSStockMfgPage": {"template": "FacilityListTabMfg.png", "maskRange": [1, 255], "roi": [0, 0, 250, 720], "postDelay": 300},
"MaaCPFSStockMfgProductPureGold": {"template": "InfrastMfgPureGoldFlag.png", "templThreshold": 0.8, "roi": [1030, 220, 190, 65]},
"MaaCPFSStockMfgProductBattleRecord": {"template": "InfrastMfgDogFoodFlag.png", "templThreshold": 0.8, "roi": [1030, 220, 190, 65]},
"MaaCPFSStockMfgProductOriginiumShard": {"template": "InfrastMfgOriginStoneFlag.png", "templThreshold": 0.8, "roi": [1030, 220, 190, 65]},
"MaaCPFSStockMfgProductChip": {"template": "InfrastMfgChipFlag.png", "templThreshold": 0.8, "roi": [1030, 220, 190, 65]},
"MaaCPFSStockChangePopup": {"template": "ReplenishToMaxConfirm.png", "roi": [890, 540, 120, 120]},
"MaaCPFSStockChipCount": {"baseTask": "NumberOcrReplace", "roi": [860, 305, 80, 50], "binThreshold": [140, 255]},
"MaaCPFSStockChipCancel": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [837, 580, 30, 30], "postDelay": 1500, "next": []},
"MaaCPFSStockMfgCollect": {"algorithm": "JustReturn", "action": "ClickRect", "specificRect": [1095, 620, 60, 40], "postDelay": 2000, "next": []},
"MaaCPFSStockDualchipSeen-Pioneer": {"template": "ChooseDualchip-Pioneer.png", "roi": [210, 43, 239, 174]},
"MaaCPFSStockDualchipSeen-Warrior": {"template": "ChooseDualchip-Warrior.png", "roi": [705, 45, 239, 174]},
"MaaCPFSStockDualchipSeen-Tank": {"template": "ChooseDualchip-Tank.png", "roi": [211, 224, 239, 174]},
"MaaCPFSStockDualchipSeen-Sniper": {"template": "ChooseDualchip-Sniper.png", "roi": [705, 222, 239, 174]},
"MaaCPFSStockDualchipSeen-Caster": {"template": "ChooseDualchip-Caster.png", "roi": [210, 404, 239, 174]},
"MaaCPFSStockDualchipSeen-Medic": {"template": "ChooseDualchip-Medic.png", "roi": [705, 405, 239, 174]},
"MaaCPFSStockDualchipSeen-Support": {"template": "ChooseDualchip-Support.png", "roi": [211, 588, 239, 132]},
"MaaCPFSStockDualchipSeen-Special": {"template": "ChooseDualchip-Special.png", "roi": [704, 586, 239, 134]}
})json";

// A regular expression that matches `text` literally (ASCII special characters escaped).
std::string escaped(std::string_view text)
{
    static constexpr std::string_view Special = R"(\^$.|?*+()[]{}-)";
    std::string result;
    for (const char character : text) {
        if (Special.find(character) != std::string_view::npos) {
            result.push_back('\\');
        }
        result.push_back(character);
    }
    return result;
}

// OCR replacements that bring the usual misreadings of a name back to it before the full match: a middle dot read as
// something else or not at all, and O for 0 or a long dash for - in ASCII names.
json::array name_replacements(const std::string& name)
{
    static constexpr std::string_view Dot = "·";
    json::array replace;
    if (const size_t dot = name.find(Dot); dot != std::string::npos) {
        const std::string pattern = escaped(std::string_view(name).substr(0, dot)) + ".{0,2}" +
                                    escaped(std::string_view(name).substr(dot + Dot.size()));
        replace.emplace_back(json::array { pattern, name });
        return replace;
    }
    std::string pattern;
    for (const char character : name) {
        if (character == '0') {
            pattern += "[0Oo]";
        }
        else if (character == '-') {
            pattern += "[-—–~]";
        }
        else {
            pattern += escaped(std::string_view(&character, 1));
        }
    }
    if (pattern != escaped(name)) {
        replace.emplace_back(json::array { pattern, name });
    }
    return replace;
}
}

std::string asst::maacpfs::find_task_name(const std::string& id)
{
    return std::string(FindPrefix) + id;
}

bool asst::maacpfs::add_tasks(const std::vector<std::pair<std::string, std::string>>& items)
{
    static std::mutex adding;
    std::lock_guard lock(adding);

    auto tasks = json::parse(OurTasks);
    if (!tasks || !tasks->is_object()) {
        Log.error("MaaCPFS | our tasks do not parse");
        return false;
    }
    for (const auto& [id, name] : items) {
        json::object find {
            { "algorithm", "OcrDetect" },
            { "text", json::array { name } },
            { "fullMatch", true },
            { "roi", NameRoi },
            { "action", "ClickSelf" },
            { "rectMove", NameToIcon },
            { "postDelay", 2500 },
            { "next", json::array {} },
        };
        if (auto replace = name_replacements(name); !replace.empty()) {
            find["ocrReplace"] = std::move(replace);
        }
        (*tasks)[find_task_name(id)] = std::move(find);
    }
    if (!Task.lazy_parse(*tasks)) {
        Log.error("MaaCPFS | MaaCore refused our tasks");
        return false;
    }
    return true;
}
