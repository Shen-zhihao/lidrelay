export interface DurationPreset {
    label: string;
    seconds: number | null;
}

export const durationPresets = [
    { label: "不限时", seconds: null },
    { label: "5 分钟", seconds: 5 * 60 },
    { label: "10 分钟", seconds: 10 * 60 },
    { label: "15 分钟", seconds: 15 * 60 },
    { label: "30 分钟", seconds: 30 * 60 },
    { label: "45 分钟", seconds: 45 * 60 },
    { label: "1 小时", seconds: 60 * 60 },
    { label: "2 小时", seconds: 2 * 60 * 60 },
    { label: "4 小时", seconds: 4 * 60 * 60 },
    { label: "6 小时", seconds: 6 * 60 * 60 },
    { label: "12 小时", seconds: 12 * 60 * 60 },
] satisfies DurationPreset[];
