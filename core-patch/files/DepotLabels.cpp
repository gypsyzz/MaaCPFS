#include "DepotLabels.h"

#include <algorithm>
#include <cmath>

#include "Utils/Logger.hpp"

namespace
{
// The usual way with quartiles, but wider: outside Q1 - 2.5 IQR to Q3 + 2.5 IQR. The IQR counts as at least 4 px, because
// most edges are on the very same pixel. On four pages with 87 boxes that leaves the good ones 4 px and more of room
// (they are up to 7 px off the usual place) and finds the wrong one, which is 26 px off.
constexpr double Fence = 2.5;
constexpr double RangeMin = 4;
// With fewer boxes a page tells nothing about itself: then the edges measured on those four pages, from the slot's corner
// in the size MaaCore shrinks the screen to.
constexpr size_t BoxesMin = 5;
constexpr double TopUsual = 83;
constexpr double BottomUsual = 108;
constexpr double RightUsual = 103;

struct Edge
{
    double low = 0;
    double usual = 0;
    double high = 0;

    bool fits(int value) const { return value >= low && value <= high; }
};

Edge edge_of(std::vector<double> values, double usual)
{
    if (values.size() < BoxesMin) {
        return { usual - Fence * RangeMin, usual, usual + Fence * RangeMin };
    }
    std::ranges::sort(values);
    const auto at = [&values](double part) {
        const double place = part * static_cast<double>(values.size() - 1);
        const auto below = static_cast<size_t>(place);
        const auto above = std::min(below + 1, values.size() - 1);
        return values[below] + (values[above] - values[below]) * (place - std::floor(place));
    };
    const double first = at(0.25);
    const double third = at(0.75);
    const double range = std::max(third - first, RangeMin);
    return { first - Fence * range, at(0.5), third + Fence * range };
}
}

std::vector<asst::Rect> asst::maacpfs::depot_label_strips(const std::vector<DepotLabel>& labels)
{
    std::vector<double> tops;
    std::vector<double> bottoms;
    std::vector<double> rights;
    for (const auto& [slot, box] : labels) {
        tops.emplace_back(box.y - slot.y);
        bottoms.emplace_back(box.y + box.height - slot.y);
        rights.emplace_back(box.x + box.width - slot.x);
    }
    const Edge top = edge_of(std::move(tops), TopUsual);
    const Edge bottom = edge_of(std::move(bottoms), BottomUsual);
    const Edge right = edge_of(std::move(rights), RightUsual);

    std::vector<Rect> strips(labels.size());
    for (size_t index = 0; index < labels.size(); ++index) {
        const auto& [slot, box] = labels[index];
        if (top.fits(box.y - slot.y) && bottom.fits(box.y + box.height - slot.y) &&
            right.fits(box.x + box.width - slot.x)) {
            continue;
        }
        Log.info("MaaCPFS | the label's box", box, "in the slot", slot, "is out of line with the page's others");
        // A pixel of room on each side; to the left as far as the item goes, for the number may have any length.
        const int y = static_cast<int>(top.usual) - 1;
        strips[index] = { slot.x - slot.width,
                          slot.y + y,
                          slot.width + static_cast<int>(right.usual) + 1,
                          static_cast<int>(bottom.usual) + 1 - y };
    }
    return strips;
}
