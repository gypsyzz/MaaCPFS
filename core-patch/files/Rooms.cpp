#include "MaaCPFS.h"

#include <array>
#include <string_view>

// Rested operators without a room. MaaCore's scan of the operator list for the workshop skips a rested operator as
// stationed in a production facility when the 60x30 label area above the card reads as anything but empty, a
// dormitory or the workshop itself. An operator without a room has no label there, only artwork, so rested operators
// were passed over: in 1454 readings on a device the 64 real labels were read exactly every time, and the noise was
// '' (531), '1' (208), '0' (115), '74' (50), other one and two digits, '200', '100' and four digits too ('1000',
// '2000', '8000'). So while one of our crafts runs, a reading that is no room of the base, nor one character away from
// one, is emptied. MaaCore's own runs (干员培养, a user's own Custom synthesis, the base shift) keep its reading.

namespace
{
thread_local int crafting = 0;

// The rooms of the base as their labels read: 1F01 and 1F02, then four floors of rooms counted from the left (the
// game's base layout; B104, B204, B304 and B401 are the dormitories, B105 the workshop).
constexpr std::array<std::string_view, 27> BaseRooms {
    "1F01", "1F02", "B101", "B102", "B103", "B104", "B105", "B106", "B107", "B201", "B202", "B203", "B204", "B205",
    "B206", "B207", "B301", "B302", "B303", "B304", "B305", "B306", "B307", "B401", "B402", "B403", "B404",
};

// Whether `text` is `room` or one character away from it: one replaced, missing or extra.
bool near_room(std::string_view text, std::string_view room)
{
    if (text.size() > room.size() + 1 || text.size() + 1 < room.size()) {
        return false;
    }
    size_t at = 0;
    size_t in_room = 0;
    int edits = 0;
    while (at < text.size() || in_room < room.size()) {
        if (at < text.size() && in_room < room.size() && text[at] == room[in_room]) {
            ++at;
            ++in_room;
            continue;
        }
        if (++edits > 1) {
            return false;
        }
        // With one character more or less, skipping it at the first difference is enough.
        at += text.size() >= room.size() ? 1 : 0;
        in_room += text.size() <= room.size() ? 1 : 0;
    }
    return true;
}

bool is_room(std::string_view text)
{
    for (const auto room : BaseRooms) {
        if (near_room(text, room)) {
            return true;
        }
    }
    return false;
}
}

asst::maacpfs::CraftScope::CraftScope()
{
    ++crafting;
}

asst::maacpfs::CraftScope::~CraftScope()
{
    --crafting;
}

std::string asst::maacpfs::room_label(std::string label)
{
    if (crafting > 0 && !is_room(label)) {
        label.clear();
    }
    return label;
}
