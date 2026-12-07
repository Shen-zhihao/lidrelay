import { useCallback, useEffect, useRef, useState } from "react";
import { relayNest } from "@/api/relayNest";
import type { RelayNestState } from "@/domain/relayNest";

export type RunRelayNestAction = (
    action: () => Promise<RelayNestState | void>,
    errorMessage: string,
) => Promise<boolean>;

export function useRelayNest() {
    const [state, setState] = useState<RelayNestState>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState("");
    const pending = useRef(false);
    const eventVersion = useRef(0);

    const run = useCallback<RunRelayNestAction>(
        async (action, errorMessage) => {
            if (pending.current) return false;

            pending.current = true;
            setBusy(true);
            setError("");
            const versionBeforeAction = eventVersion.current;
            try {
                const result = await action();
                if (result && versionBeforeAction === eventVersion.current)
                    setState(result);
                return true;
            } catch {
                setError(errorMessage);
                return false;
            } finally {
                pending.current = false;
                setBusy(false);
            }
        },
        [],
    );

    const refresh = useCallback(
        () => run(relayNest.getState, "无法读取保活状态，请重试。"),
        [run],
    );

    useEffect(() => {
        let listening = true;
        let unsubscribe: (() => void) | undefined;
        void relayNest
            .listenState(
                (result) => {
                    if (!listening) return;

                    eventVersion.current += 1;
                    setState(result);
                },
                () => {
                    if (listening) setError("无法读取最新保活状态，请重试。");
                },
            )
            .then(
                (stopListening) => {
                    if (listening) {
                        unsubscribe = stopListening;
                    } else {
                        stopListening();
                    }
                },
                () => {
                    if (listening) setError("无法接收保活状态更新。");
                },
            );
        const versionAtLoad = eventVersion.current;
        void relayNest.getState().then(
            (result) => {
                if (listening && versionAtLoad === eventVersion.current)
                    setState(result);
            },
            () => {
                if (listening && versionAtLoad === eventVersion.current) {
                    setError("无法读取保活状态，请重试。");
                }
            },
        );
        return () => {
            listening = false;
            unsubscribe?.();
        };
    }, []);

    return { state, busy, error, run, refresh, clearError: () => setError("") };
}
