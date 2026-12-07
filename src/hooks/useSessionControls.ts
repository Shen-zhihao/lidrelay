import { useState } from "react";
import { relayNest } from "@/api/relayNest";
import type { RelayNestState } from "@/domain/relayNest";
import type { RunRelayNestAction } from "./useRelayNest";

export function useSessionControls(
    state: RelayNestState | undefined,
    busy: boolean,
    run: RunRelayNestAction,
) {
    const [selectedDuration, setSelectedDuration] = useState<number | null>();
    const selected = state?.active
        ? state.durationSeconds
        : selectedDuration === undefined
          ? (state?.settings.defaultDurationSeconds ?? null)
          : selectedDuration;

    async function chooseDuration(seconds: number | null) {
        if (
            state?.active &&
            !(await run(
                () => relayNest.startSession(seconds),
                "无法更新保活时长，请重试。",
            ))
        ) {
            return false;
        }

        setSelectedDuration(seconds);
        return true;
    }

    function toggleSession() {
        if (state?.active) {
            void run(relayNest.stopSession, "无法停止保活，请重试。");
        } else {
            void run(
                () => relayNest.startSession(selected),
                "无法开始保活，请检查电量后重试。",
            );
        }
    }

    return {
        selected,
        controlsDisabled: busy || !state?.capabilities.keepAwake,
        chooseDuration,
        toggleSession,
    };
}
