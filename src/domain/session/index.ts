export const maxCustomDurationMinutes = 7 * 24 * 60;

export function parseCustomDuration(input: string): number | null {
    const minutes = input.trim();
    if (!/^\d+$/.test(minutes)) return null;

    const value = Number(minutes);
    return value >= 1 && value <= maxCustomDurationMinutes ? value * 60 : null;
}

export function formatCountdown(
    remainingSeconds: number,
    hideSeconds: boolean,
): string {
    const totalMinutes = hideSeconds
        ? Math.ceil(remainingSeconds / 60)
        : Math.floor(remainingSeconds / 60);
    const hours = Math.floor(totalMinutes / 60);
    const minutes = totalMinutes % 60;
    const seconds = remainingSeconds % 60;

    if (hideSeconds) return `${hours}:${String(minutes).padStart(2, "0")}`;

    const minutesText =
        hours > 0
            ? `${hours}:${String(minutes).padStart(2, "0")}`
            : String(minutes);
    return `${minutesText}:${String(seconds).padStart(2, "0")}`;
}
