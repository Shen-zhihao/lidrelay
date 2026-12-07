import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
    maxCustomDurationMinutes,
    parseCustomDuration,
} from "@/domain/session";
import "./styles.css";

interface CustomDurationProps {
    initialSeconds: number | null;
    onSubmit: (seconds: number) => Promise<boolean>;
    onClose: () => void;
}

export function CustomDuration({
    initialSeconds,
    onSubmit,
    onClose,
}: CustomDurationProps) {
    const dialog = useRef<HTMLDialogElement>(null);
    const [minutes, setMinutes] = useState(
        initialSeconds === null ? "" : String(initialSeconds / 60),
    );
    const [error, setError] = useState("");
    const [submitting, setSubmitting] = useState(false);

    useEffect(() => {
        dialog.current?.showModal();
    }, []);

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const seconds = parseCustomDuration(minutes);
        if (seconds === null) {
            setError(
                `请输入 1 到 ${maxCustomDurationMinutes} 之间的整数分钟。`,
            );
            return;
        }

        setSubmitting(true);
        if (await onSubmit(seconds)) {
            dialog.current?.close();
        } else {
            setError("无法更新保活时长，请重试。");
            setSubmitting(false);
        }
    }

    return (
        <dialog
            ref={dialog}
            className="custom-dialog"
            aria-labelledby="custom-duration-title"
            onClose={onClose}
            onCancel={(event) => {
                if (submitting) event.preventDefault();
            }}
        >
            <form onSubmit={handleSubmit}>
                <h2 id="custom-duration-title">自定义时长</h2>
                <label className="input-label" htmlFor="custom-minutes">
                    分钟
                </label>
                <input
                    autoFocus
                    id="custom-minutes"
                    className="text-input"
                    inputMode="numeric"
                    value={minutes}
                    disabled={submitting}
                    aria-invalid={Boolean(error)}
                    aria-describedby="custom-duration-hint"
                    onChange={(event) => {
                        setMinutes(event.currentTarget.value);
                        setError("");
                    }}
                />
                <p
                    id="custom-duration-hint"
                    className={error ? "input-error" : "help-text"}
                    aria-live="polite"
                >
                    {error || `1–${maxCustomDurationMinutes} 分钟`}
                </p>
                <div className="form-actions">
                    <button
                        type="button"
                        className="button secondary"
                        disabled={submitting}
                        onClick={() => dialog.current?.close()}
                    >
                        取消
                    </button>
                    <button className="button primary" disabled={submitting}>
                        确定
                    </button>
                </div>
            </form>
        </dialog>
    );
}
