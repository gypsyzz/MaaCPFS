// How often the screenshot panel takes a picture (src/lib/shot.ts).

import assert from "./assert";
import {test} from "vitest";

import {shotIntervalMs} from "../src/lib/shot";

test("the interval of the settings, 3 s without a usable one", () => {
  assert.deepEqual([1, 3, 60].map(shotIntervalMs), [1000, 3000, 60000]);
  assert.deepEqual([undefined, null, 0, 61, 1.5, "x"].map(shotIntervalMs), [3000, 3000, 3000, 3000, 3000, 3000]);
});
