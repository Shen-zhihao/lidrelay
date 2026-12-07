import { Play, Square } from "lucide-react";
import { durationPresets } from "@/data/durations";
import type { RelayNestState } from "@/domain/relayNest";
import { formatCountdown } from "@/domain/session";
import "./styles.css";

interface SessionCardProps {
    state: RelayNestState;
    selectedDuration: number | null;
    disabled: boolean;
    onToggle: () => void;
}

export function SessionCard({
    state,
    selectedDuration,
    disabled,
    onToggle,
}: SessionCardProps) {
    const { active, durationSeconds, remainingSeconds, settings } = state;
    const selectedPreset = durationPresets.find(
        ({ seconds }) => seconds === selectedDuration,
    );
    const durationLabel =
        selectedPreset?.label ?? `${(selectedDuration ?? 0) / 60} 分钟`;
    const activeTime =
        active && durationSeconds !== null && remainingSeconds !== null;
    const countdown = activeTime
        ? formatCountdown(remainingSeconds, settings.hideCountdownSeconds)
        : durationLabel;

    return (
        <section className={active ? "session-card is-active" : "session-card"}>
            <div className="session-status" aria-live="polite">
                <span className="status-dot" aria-hidden="true" />
                {active ? "保活中" : "保活未开启"}
            </div>
            <div className="session-main">
                <div className="session-time">
                    {activeTime ? (
                        <div
                            className="timer-value"
                            role="timer"
                            aria-label={`剩余保活时间 ${countdown}`}
                        >
                            {countdown}
                        </div>
                    ) : (
                        <div className="duration-value">{countdown}</div>
                    )}
                </div>
                <button
                    type="button"
                    disabled={disabled}
                    className={active ? "button end-session" : "button primary"}
                    onClick={onToggle}
                >
                    {active ? (
                        <Square size={13} fill="currentColor" />
                    ) : (
                        <Play size={14} fill="currentColor" />
                    )}
                    {active ? "停止保活" : "开始保活"}
                </button>
            </div>
            {activeTime && (
                <div className="session-progress" aria-hidden="true">
                    <div
                        style={{
                            inlineSize: `${(remainingSeconds / durationSeconds) * 100}%`,
                        }}
                    />
                </div>
            )}
        </section>
    );
}
