import type { ReactNode } from "react";
import "./styles.css";

interface ToggleProps {
    children: ReactNode;
    checked: boolean;
    disabled?: boolean;
    onChange: (checked: boolean) => void;
}

export function Toggle({ children, checked, disabled, onChange }: ToggleProps) {
    return (
        <label className="control-row">
            <span className="toggle-label">{children}</span>
            <input
                className="toggle-input"
                type="checkbox"
                role="switch"
                checked={checked}
                disabled={disabled}
                onChange={(event) => onChange(event.currentTarget.checked)}
            />
        </label>
    );
}
