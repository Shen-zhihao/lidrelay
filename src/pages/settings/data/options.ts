import { Activity, LaptopMinimal, Play } from "lucide-react";
import type { Appearance, IconStyle } from "@/domain/relayNest";

export const appearanceOptions = [
    { value: "system", label: "跟随系统" },
    { value: "light", label: "浅色" },
    { value: "dark", label: "深色" },
] satisfies { value: Appearance; label: string }[];

export const iconOptions = [
    { value: "lid", label: "合盖", icon: LaptopMinimal },
    { value: "play", label: "播放", icon: Play },
    { value: "pulse", label: "脉冲", icon: Activity },
] satisfies { value: IconStyle; label: string; icon: typeof Play }[];

export const batteryOptions = Array.from(
    { length: 11 },
    (_, index) => index * 5,
);
