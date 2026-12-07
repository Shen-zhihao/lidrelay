import assert from "node:assert/strict";
import test from "node:test";
import { formatCountdown, parseCustomDuration } from "./index.ts";

test("custom duration accepts whole minutes within the supported range", () => {
    assert.equal(parseCustomDuration(" 1 "), 60);
    assert.equal(parseCustomDuration("10080"), 604800);
    for (const input of ["", "0", "10081", "1.5", "1e2", "-1"]) {
        assert.equal(parseCustomDuration(input), null, input);
    }
});

test("hidden seconds round up without displaying zero before a timer ends", () => {
    assert.equal(formatCountdown(1, true), "0:01");
    assert.equal(formatCountdown(3601, true), "1:01");
    assert.equal(formatCountdown(0, true), "0:00");
    assert.equal(formatCountdown(3661, false), "1:01:01");
    assert.equal(formatCountdown(601, false), "10:01");
});
