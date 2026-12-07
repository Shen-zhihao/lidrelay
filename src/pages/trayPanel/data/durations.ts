import { durationPresets } from "@/data/durations";

const quickDurations = [null, 15 * 60, 30 * 60, 60 * 60];

export const trayDurationPresets = durationPresets.filter(({ seconds }) =>
    quickDurations.includes(seconds),
);
