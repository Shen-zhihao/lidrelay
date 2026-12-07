import { useCallback, useEffect, useRef, useState } from "react";
import { gateway } from "@/api/gateway";
import { gatewayErrorMessage } from "@/domain/gateway";
import type { GatewayView } from "@/domain/gateway";

export type RunGatewayAction = <Result>(
    action: () => Promise<Result>,
    onSuccess?: (result: Result) => void,
) => Promise<boolean>;

export function useGateway() {
    const [view, setView] = useState<GatewayView>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState("");
    const [refreshError, setRefreshError] = useState(false);
    const active = useRef(false);
    const pending = useRef(false);
    const revision = useRef(0);

    const run = useCallback<RunGatewayAction>(async (action, onSuccess) => {
        if (pending.current) return false;
        pending.current = true;
        revision.current += 1;
        setBusy(true);
        setError("");
        try {
            const result = await action();
            if (!active.current) return false;
            onSuccess?.(result);
            return true;
        } catch (failure) {
            if (active.current) {
                setError(gatewayErrorMessage(failure));
                // Some commands save before a later cleanup step fails. Reload
                // so the page shows the state the backend actually committed.
                void gateway.getState().then(
                    (result) => {
                        if (!active.current) return;
                        setView(result);
                        setRefreshError(false);
                    },
                    () => undefined,
                );
            }
            return false;
        } finally {
            pending.current = false;
            if (active.current) setBusy(false);
        }
    }, []);

    const update = useCallback(
        (action: () => Promise<GatewayView>) =>
            run(action, (result) => {
                setView(result);
                setRefreshError(false);
            }),
        [run],
    );

    useEffect(() => {
        active.current = true;
        // This initial read may be superseded by a manual refresh.
        const version = ++revision.current;
        void gateway.getState().then(
            (result) => {
                if (active.current && version === revision.current)
                    setView(result);
            },
            (failure: unknown) => {
                if (active.current && version === revision.current)
                    setError(gatewayErrorMessage(failure));
            },
        );
        return () => {
            active.current = false;
            revision.current += 1;
        };
    }, []);

    const login = view?.chatgpt.login;
    const accountRevision = view?.chatgpt.revision;
    useEffect(() => {
        if (login === undefined) return;
        let listening = true;
        let reading = false;
        const interval = window.setInterval(() => {
            if (pending.current || reading) return;
            reading = true;
            const version = revision.current;
            void gateway
                .getActivity()
                .then(async (activity) => {
                    if (!listening || version !== revision.current) return;
                    if (
                        activity.login !== login ||
                        activity.chatgptRevision !== accountRevision
                    ) {
                        const result = await gateway.getState();
                        if (listening && version === revision.current)
                            setView(result);
                    } else {
                        setView(
                            (previous) =>
                                previous && {
                                    ...previous,
                                    status: activity.status,
                                    usage: activity.usage,
                                    chatgpt: {
                                        ...previous.chatgpt,
                                        loginError: activity.loginError,
                                    },
                                },
                        );
                    }
                    if (listening && version === revision.current)
                        setRefreshError(false);
                })
                .catch(() => {
                    if (listening && version === revision.current)
                        setRefreshError(true);
                })
                .finally(() => {
                    reading = false;
                });
        }, 1200);
        return () => {
            listening = false;
            window.clearInterval(interval);
        };
    }, [login, accountRevision]);

    return {
        view,
        busy,
        error,
        refreshError,
        run,
        update,
        clearError: () => setError(""),
    };
}
