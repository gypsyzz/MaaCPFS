// What the page knows of each 作业 (lib/summaries.svelte.ts).
import {test} from "vitest";
import assert from "./assert";
import {summaries} from "../src/lib/summaries.svelte";

test("a 作业 that was missing is asked for again after a start", () => {
  summaries.clear();
  assert.deepEqual(summaries.unknown([101, 102, 103]), [101, 102, 103]);
  // The server has a file for 101 and none for 102 and 103.
  summaries.take([101, 102, 103], {"101": {title: "一"}});
  assert.deepEqual([summaries.of(101), summaries.of(102), summaries.of(103)], [{title: "一"}, null, null]);
  assert.deepEqual(summaries.unknown([101, 102, 103, 104]), [104], "not asked again: missing is an answer");
  const before = summaries.stamp;
  // A start has fetched the files again.
  assert.equal(summaries.forgetMissing(), true);
  assert.ok(summaries.stamp > before, "the rows and the question follow");
  assert.deepEqual(summaries.unknown([101, 102, 103]), [102, 103]);
  assert.deepEqual(summaries.of(101), {title: "一"}, "what was known stays");
  summaries.take([102, 103], {"102": {title: "二"}});
  assert.deepEqual([summaries.of(102), summaries.of(103)], [{title: "二"}, null]);
  // Nothing missing: nothing changes.
  summaries.put({"103": {title: "三"}});
  const quiet = summaries.stamp;
  assert.equal(summaries.forgetMissing(), false);
  assert.equal(summaries.stamp, quiet);
  // No answer at all (the request failed elsewhere): every id counts as missing, as before.
  summaries.take([105], null);
  assert.equal(summaries.of(105), null);
});
