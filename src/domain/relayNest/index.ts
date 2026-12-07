export const appearanceModes = ["system", "light", "dark"] as const;
export const iconStyles = ["lid", "play", "pulse"] as const;

export type Appearance = (typeof appearanceModes)[number];
export type IconStyle = (typeof iconStyles)[number];

export interface RelayNestSettings {
    keepDisplayAwake: boolean;
    stayAwakeWithLidClosed: boolean;
    defaultDurationSeconds: number | null;
    batteryThreshold: number;
    appearance: Appearance;
    showCountdown: boolean;
    hideCountdownSeconds: boolean;
    showInDock: boolean;
    startAtLogin: boolean;
    hotkey: string;
    iconStyle: IconStyle;
}

export interface RelayNestCapabilities {
    keepAwake: boolean;
    lid: boolean;
    displayOff: boolean;
    screensaver: boolean;
    battery: boolean;
    dock: boolean;
    login: boolean;
    hotkey: boolean;
    trayCountdown: boolean;
}

export interface RelayNestState {
    active: boolean;
    remainingSeconds: number | null;
    durationSeconds: number | null;
    settings: RelayNestSettings;
    capabilities: RelayNestCapabilities;
    lidStatus: string;
}

function isRecord(input: unknown): input is Record<string, unknown> {
    return typeof input === "object" && input !== null && !Array.isArray(input);
}

function isOneOf<T extends string>(
    input: unknown,
    choices: readonly T[],
): input is T {
    return choices.some((choice) => choice === input);
}

function isDuration(input: unknown, minimum: number): input is number | null {
    return (
        input === null ||
        (typeof input === "number" &&
            Number.isSafeInteger(input) &&
            input >= minimum)
    );
}

function isSettings(input: unknown): input is RelayNestSettings {
    return (
        isRecord(input) &&
        typeof input.keepDisplayAwake === "boolean" &&
        typeof input.stayAwakeWithLidClosed === "boolean" &&
        isDuration(input.defaultDurationSeconds, 1) &&
        typeof input.batteryThreshold === "number" &&
        Number.isInteger(input.batteryThreshold) &&
        input.batteryThreshold >= 0 &&
        input.batteryThreshold <= 50 &&
        isOneOf(input.appearance, appearanceModes) &&
        typeof input.showCountdown === "boolean" &&
        typeof input.hideCountdownSeconds === "boolean" &&
        typeof input.showInDock === "boolean" &&
        typeof input.startAtLogin === "boolean" &&
        typeof input.hotkey === "string" &&
        isOneOf(input.iconStyle, iconStyles)
    );
}

function isCapabilities(input: unknown): input is RelayNestCapabilities {
    return (
        isRecord(input) &&
        typeof input.keepAwake === "boolean" &&
        typeof input.lid === "boolean" &&
        typeof input.displayOff === "boolean" &&
        typeof input.screensaver === "boolean" &&
        typeof input.battery === "boolean" &&
        typeof input.dock === "boolean" &&
        typeof input.login === "boolean" &&
        typeof input.hotkey === "boolean" &&
        typeof input.trayCountdown === "boolean"
    );
}

export function parseState(input: unknown): RelayNestState {
    if (
        !isRecord(input) ||
        typeof input.active !== "boolean" ||
        !isDuration(input.remainingSeconds, 0) ||
        !isDuration(input.durationSeconds, 1) ||
        !isSettings(input.settings) ||
        !isCapabilities(input.capabilities) ||
        typeof input.lidStatus !== "string"
    ) {
        throw new TypeError("Invalid RelayNest state");
    }

    return {
        active: input.active,
        remainingSeconds: input.remainingSeconds,
        durationSeconds: input.durationSeconds,
        settings: input.settings,
        capabilities: input.capabilities,
        lidStatus: input.lidStatus,
    };
}
