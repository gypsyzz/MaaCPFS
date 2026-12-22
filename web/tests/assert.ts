// node's strict assert, on vitest's expect: the cases ported from maa-webui's tests/js keep their assertions as written.
// `equal` is Object.is, `deepEqual` a strict deep comparison (types, and keys whose value is undefined).

import {expect} from "vitest";

const assert = {
  equal(actual: unknown, expected: unknown, message?: string) {
    expect(actual, message).toBe(expected);
  },
  notEqual(actual: unknown, expected: unknown, message?: string) {
    expect(actual, message).not.toBe(expected);
  },
  deepEqual(actual: unknown, expected: unknown, message?: string) {
    expect(actual, message).toStrictEqual(expected);
  },
  ok(value: unknown, message?: string) {
    expect(value, message).toBeTruthy();
  },
};

export default assert;
