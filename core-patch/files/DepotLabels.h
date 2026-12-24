#pragma once

#include <string>
#include <vector>

#include "Common/AsstTypes.h"

// The numbers of the depot's items (仓库识别, and the scan of 库存合成). MaaCore finds the dark label under a number by
// comparing the screen with the item's picture, and reads what is bright inside one box around all it has found. A
// single wrong spot on the item makes that box too large, and the item's own highlights spoil the reading (RMA70-24 on
// MuMu: never read). The depot is a table though: in every slot the label has the same top, bottom and right edge, and
// only grows to the left with its digits. So a box that is out of line with the others of its page is looked for again
// where the others are.
namespace asst::maacpfs
{
struct DepotLabel
{
    Rect slot; // where the page has the item
    Rect box;  // around all that looked like its label
};

// For each label, where to look for it again: empty when its box is in line with the others.
std::vector<Rect> depot_label_strips(const std::vector<DepotLabel>& labels);
}
