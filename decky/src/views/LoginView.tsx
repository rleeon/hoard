import { ButtonItem, Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { toaster } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import { deviceLoginPoll, deviceLoginStart } from "../api";
import { SubHeader } from "../components";
import type { DeviceLoginStart } from "../types";

export function LoginView({
  onBack,
  onSignedIn,
}: {
  onBack: () => void;
  onSignedIn: () => void;
}) {
  const [flow, setFlow] = useState<DeviceLoginStart | null>(null);
  const [status, setStatus] = useState<"starting" | "waiting" | "approved" | "denied" | "expired" | "error">(
    "starting",
  );
  const [error, setError] = useState("");

  const start = useCallback(async () => {
    setStatus("starting");
    setError("");
    setFlow(null);
    const res = await deviceLoginStart();
    if (!res.ok || !res.device_code || !res.user_code || !res.verification_uri) {
      setStatus("error");
      setError(res.error ?? "Could not start sign-in");
      return;
    }
    setFlow({
      device_code: res.device_code,
      user_code: res.user_code,
      verification_uri: res.verification_uri,
      verification_uri_complete: res.verification_uri_complete ?? null,
      interval_secs: res.interval_secs ?? 3,
      expires_in_secs: res.expires_in_secs ?? 600,
    });
    setStatus("waiting");
  }, []);

  useEffect(() => {
    void start();
  }, [start]);

  useEffect(() => {
    if (status !== "waiting" || !flow) return;
    let alive = true;
    const ms = Math.max(2000, (flow.interval_secs || 3) * 1000);
    const timer = window.setInterval(() => {
      void deviceLoginPoll(flow.device_code).then((res) => {
        if (!alive) return;
        if (!res.ok) {
          setStatus("error");
          setError(res.error ?? "Sign-in check failed");
          return;
        }
        if (res.status === "approved") {
          setStatus("approved");
          toaster.toast({ title: "Hoard", body: "Signed in to Hoard One" });
          onSignedIn();
        } else if (res.status === "denied") {
          setStatus("denied");
        } else if (res.status === "expired") {
          setStatus("expired");
        }
      });
    }, ms);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [status, flow, onSignedIn]);

  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />
      <PanelSection title="Sign in with code">
        {status === "starting" && (
          <PanelSectionRow>
            <Field description="Requesting pairing code..." />
          </PanelSectionRow>
        )}

        {flow && status === "waiting" && (
          <>
            <PanelSectionRow>
              <Field
                label="Code"
                description={
                  <span style={{ fontSize: "20px", fontWeight: 700, letterSpacing: "2px" }}>
                    {flow.user_code}
                  </span>
                }
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <Field
                label="Open on your phone or PC"
                description={flow.verification_uri}
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <Field description="Waiting for approval... No need to leave Game Mode." />
            </PanelSectionRow>
          </>
        )}

        {status === "approved" && (
          <PanelSectionRow>
            <Field label="Signed in" description="Starting sync engine..." />
          </PanelSectionRow>
        )}

        {(status === "denied" || status === "expired" || status === "error") && (
          <>
            <PanelSectionRow>
              <Field
                label={
                  status === "denied"
                    ? "Sign-in denied"
                    : status === "expired"
                      ? "Code expired"
                      : "Could not sign in"
                }
                description={error || "Request a new code to try again."}
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <ButtonItem layout="below" onClick={() => void start()}>
                New code
              </ButtonItem>
            </PanelSectionRow>
          </>
        )}
      </PanelSection>
    </>
  );
}
