import { useId } from "react";
import type { ReactNode } from "react";
import { Clock3 } from "lucide-react";
import type { DurationPreset } from "@/data/durations";
import "./styles.css";

interface DurationChoicesProps {
    title: string;
    presets: readonly DurationPreset[];
    selected: number | null;
    disabled: boolean;
    onSelect: (seconds: number | null) => void;
    children?: ReactNode;
}

export function DurationChoices({
    title,
    presets,
    selected,
    disabled,
    onSelect,
    children,
}: DurationChoicesProps) {
    const heading = useId();

    return (
        <section className="durations" aria-labelledby={heading}>
            <h2 id={heading} className="section-heading">
                <Clock3 size={15} /> {title}
            </h2>
            <div className="duration-grid">
                {presets.map(({ label, seconds }) => (
                    <button
                        type="button"
                        key={label}
                        className="duration-button"
                        aria-pressed={selected === seconds}
                        disabled={disabled}
                        onClick={() => onSelect(seconds)}
                    >
                        {label}
                    </button>
                ))}
                {children}
            </div>
        </section>
    );
}
