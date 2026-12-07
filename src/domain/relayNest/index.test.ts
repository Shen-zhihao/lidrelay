import assert from "node:assert/strict";
import test from "node:test";
import { parseState } from "./index.ts";

const state = {
    active: true,
    remainingSeconds: null,
    durationSeconds: null,
    settings: {
        keepDisplayAwake: false,
        stayAwakeWithLidClosed: true,
        defaultDurationSeconds: 1800,
        batteryThreshold: 20,
        appearance: "system",
        showCountdown: true,
        hideCountdownSeconds: false,
        showInDock: false,
        startAtLogin: false,
        hotkey: "",
        iconStyle: "lid",
    },
    capabilities: {
        keepAwake: true,
        lid: true,
        displayOff: true,
        screensaver: true,
        battery: true,
        dock: true,
        login: true,
        hotkey: true,
        trayCountdown: true,
    },
    lidStatus: "合盖保活已生效",
};

test("native state accepts an active session without a time limit", () => {
    assert.deepEqual(parseState(state), state);
});

test("native state rejects invalid time, settings and capability values", () => {
    for (const invalidState of [
        { ...state, remainingSeconds: -1 },
        { ...state, settings: { ...state.settings, appearance: "sepia" } },
        { ...state, settings: { ...state.settings, batteryThreshold: "20" } },
        { ...state, capabilities: { ...state.capabilities, battery: 1 } },
        {
            ...state,
            capabilities: { ...state.capabilities, trayCountdown: undefined },
        },
    ]) {
        assert.throws(() => parseState(invalidState), TypeError);
    }
});
