import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { parseState } from "@/domain/relayNest";
import type { RelayNestSettings, RelayNestState } from "@/domain/relayNest";

async function invokeState(command: string, args?: Record<string, unknown>) {
    return parseState(await invoke<unknown>(command, args));
}

export const relayNest = {
    getWindowLabel: () => (isTauri() ? getCurrentWindow().label : "main"),
    getState: () => invokeState("get_state"),
    startSession: (durationSeconds: number | null) =>
        invokeState("start_session", { durationSeconds }),
    stopSession: () => invokeState("stop_session"),
    saveSettings: (settings: RelayNestSettings) =>
        invokeState("save_settings", { settings }),
    registerLid: () => invokeState("register_lid"),
    openLidSettings: () => invoke<void>("open_lid_settings"),
    displayOff: (durationSeconds: number | null) =>
        invokeState("display_off", { durationSeconds }),
    screensaver: () => invokeState("screensaver"),
    openMainWindow: () => invoke<void>("open_main_window"),
    hideTrayPanel: () => invoke<void>("hide_tray_panel"),
    quitApp: () => invoke<void>("quit_app"),
    listenState: (
        onState: (state: RelayNestState) => void,
        onInvalidState: () => void,
    ) =>
        listen<unknown>("state-changed", ({ payload }) => {
            let state: RelayNestState;
            try {
                state = parseState(payload);
            } catch {
                onInvalidState();
                return;
            }
            onState(state);
        }),
};
