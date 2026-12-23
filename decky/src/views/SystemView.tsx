import {
  ButtonItem,
  DropdownItem,
  Field,
  PanelSection,
  PanelSectionRow,
} from "@decky/ui";
import { toaster } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import {
  ago,
  applyUpdate,
  clearConflicts,
  formatBytes,
  getAccountSummary,
  getLocalSpace,
  getSyncPrefs,
  getUpdateStatus,
  host,
  listDevices,
  restartEngine,
  setSyncPref,
  signOut,
  snoozeUpdate,
  startServiceNow,
  updatePhaseName,
} from "../api";
import { confirmAction, SubHeader } from "../components";
import type {
  AccountSummary,
  DeviceInfo,
  Route,
  SpaceReport,
  State,
  UpdateState,
} from "../types";

const RETENTION_OPTIONS = [3, 7, 14, 30].map((days) => ({
  data: days,
  label: `${days} days`,
}));

export function SystemView({
  state,
  onBack,
  onNavigate,
  onRefresh,
}: {
  state: State;
  onBack: () => void;
  onNavigate: (route: Route) => void;
  onRefresh: () => void;
}) {
  const [update, setUpdate] = useState<UpdateState | null>(null);
  const [account, setAccount] = useState<AccountSummary | null>(null);
  const [devices, setDevices] = useState<DeviceInfo[] | null>(null);
  const [space, setSpace] = useState<SpaceReport | null>(null);
  const [retention, setRetention] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    if (!state.connected) return;
    void getUpdateStatus().then((res) => {
      if (res.ok && res.update) setUpdate(res.update);
    });
    void getLocalSpace().then((res) => {
      if (res.ok && res.report) setSpace(res.report);
    });
    void getSyncPrefs().then((res) => {
      if (res.ok && res.prefs) setRetention(res.prefs.conflict_retention_days);
    });
    if (state.running) {
      void getAccountSummary().then((res) => {
        if (res.ok && res.summary) setAccount(res.summary);
      });
      void listDevices().then((res) => {
        if (res.ok && res.devices) setDevices(res.devices);
      });
    } else {
      setAccount(null);
      setDevices(null);
    }
  }, [state.connected, state.running]);

  useEffect(() => {
    load();
  }, [load]);

  const phase = updatePhaseName(update);
  const canApply = phase === "ready" || phase === "waiting";
  const otherDevices = (devices ?? []).filter((d) => !d.this_device);

  const retentionOptions =
    retention != null && !RETENTION_OPTIONS.some((o) => o.data === retention)
      ? [{ data: retention, label: `${retention} days` }, ...RETENTION_OPTIONS]
      : RETENTION_OPTIONS;

  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />

      {state.running && (
        <PanelSection title="Other devices">
          {devices === null ? (
            <PanelSectionRow>
              <Field description="Loading devices..." />
            </PanelSectionRow>
          ) : otherDevices.length === 0 ? (
            <PanelSectionRow>
              <Field description="No other devices linked yet." />
            </PanelSectionRow>
          ) : (
            otherDevices.map((d) => {
              const playing = d.playing.map((p) => p.name).join(", ");
              const desc = !d.online
                ? d.last_seen_at
                  ? `Offline · ${ago(d.last_seen_at)}`
                  : "Offline"
                : playing
                  ? `Playing ${playing}`
                  : "Online · idle";
              return (
                <PanelSectionRow key={d.id}>
                  <Field
                    label={d.os ? `${d.device_name} (${d.os})` : d.device_name}
                    description={desc}
                  />
                </PanelSectionRow>
              );
            })
          )}
        </PanelSection>
      )}

      {state.connected && (
        <PanelSection title="Local conflicts">
          <PanelSectionRow>
            <Field
              label={space ? formatBytes(space.conflicts_bytes) : "Checking..."}
              description="Local files saved aside before a cloud version replaced them"
            />
          </PanelSectionRow>
          {retention !== null && (
            <PanelSectionRow>
              <DropdownItem
                label="Keep conflicts for"
                rgOptions={retentionOptions}
                selectedOption={retention}
                disabled={busy}
                onChange={async (opt) => {
                  setBusy(true);
                  const res = await setSyncPref("conflict_retention", Number(opt.data));
                  setBusy(false);
                  if (!res.ok) {
                    toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                  } else if (res.prefs) {
                    setRetention(res.prefs.conflict_retention_days);
                  }
                }}
              />
            </PanelSectionRow>
          )}
          {space && space.conflicts.length > 0 && (
            <>
              <PanelSectionRow>
                <ButtonItem
                  layout="below"
                  disabled={busy}
                  onClick={() =>
                    confirmAction({
                      title: "Clear all conflict backups?",
                      description: `Delete ${formatBytes(space.conflicts_bytes)} of local conflict copies? Your active saves and cloud versions are untouched.`,
                      okText: "Clear all",
                      destructive: true,
                      onConfirm: async () => {
                        setBusy(true);
                        const res = await clearConflicts(null);
                        setBusy(false);
                        if (!res.ok) {
                          toaster.toast({ title: "Could not clear", body: res.error ?? "Failed" });
                        } else {
                          toaster.toast({
                            title: "Conflicts cleared",
                            body: `Freed ${formatBytes(res.freed_bytes ?? 0)}`,
                          });
                          load();
                        }
                      },
                    })
                  }
                >
                  Clear all conflicts ({formatBytes(space.conflicts_bytes)})
                </ButtonItem>
              </PanelSectionRow>
              {space.conflicts.slice(0, 8).map((g) => (
                <PanelSectionRow key={g.save_id}>
                  <ButtonItem
                    layout="below"
                    label={g.display_name}
                    description={`${g.copies} ${g.copies === 1 ? "copy" : "copies"} · ${formatBytes(g.bytes)}`}
                    disabled={busy}
                    onClick={() =>
                      confirmAction({
                        title: `Clear conflicts for ${g.display_name}?`,
                        description: `Delete ${formatBytes(g.bytes)} of local conflict backups for this save?`,
                        okText: "Clear",
                        destructive: true,
                        onConfirm: async () => {
                          setBusy(true);
                          const res = await clearConflicts(g.save_id);
                          setBusy(false);
                          if (!res.ok) {
                            toaster.toast({ title: "Could not clear", body: res.error ?? "Failed" });
                          } else {
                            toaster.toast({
                              title: g.display_name,
                              body: `Freed ${formatBytes(res.freed_bytes ?? 0)}`,
                            });
                            load();
                          }
                        },
                      })
                    }
                  >
                    Clear
                  </ButtonItem>
                </PanelSectionRow>
              ))}
            </>
          )}
        </PanelSection>
      )}

      <PanelSection title="Updates">
        <PanelSectionRow>
          <Field
            label={update ? `Version ${update.current}` : state.daemon_version || "Version"}
            description={
              !update
                ? state.connected
                  ? "Checking..."
                  : "Service offline"
                : canApply && update.latest
                  ? `Update ${update.latest} ready`
                  : phase === "downloading"
                    ? "Downloading update..."
                    : phase === "applying" || phase === "restarting"
                      ? "Installing update..."
                      : phase === "failed"
                        ? update.last_error || "Last update failed"
                        : phase === "managed"
                          ? "Managed by system packages"
                          : "Up to date"
            }
          />
        </PanelSectionRow>
        {canApply && (
          <>
            <PanelSectionRow>
              <ButtonItem
                layout="below"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  const res = await applyUpdate(update?.latest);
                  setBusy(false);
                  if (!res.ok) {
                    toaster.toast({ title: "Update failed", body: res.error ?? "Failed" });
                  } else {
                    if (res.update) setUpdate(res.update);
                    toaster.toast({ title: "Hoard", body: "Applying update..." });
                  }
                }}
              >
                Update now
              </ButtonItem>
            </PanelSectionRow>
            <PanelSectionRow>
              <ButtonItem
                layout="below"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  const res = await snoozeUpdate(24);
                  setBusy(false);
                  if (!res.ok) {
                    toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                  } else {
                    if (res.update) setUpdate(res.update);
                    toaster.toast({ title: "Hoard", body: "Update snoozed for 24 h" });
                  }
                }}
              >
                Snooze 24 h
              </ButtonItem>
            </PanelSectionRow>
          </>
        )}
      </PanelSection>

      <PanelSection title="Account & service">
        <PanelSectionRow>
          <Field
            label={
              account
                ? account.is_cloud
                  ? `Hoard One${account.plan ? ` (${account.plan})` : ""}`
                  : "Self-hosted"
                : state.is_cloud
                  ? "Hoard One"
                  : state.server
                    ? "Self-hosted"
                    : "Session"
            }
            description={
              account
                ? [
                    account.user_label,
                    account.storage_limit_bytes > 0
                      ? `${formatBytes(account.storage_used_bytes)} / ${formatBytes(account.storage_limit_bytes)}`
                      : formatBytes(account.storage_used_bytes),
                    !account.is_cloud ? host(account.server_url) : "",
                  ]
                    .filter(Boolean)
                    .join(" · ")
                : state.running
                  ? host(state.server) || "Connected"
                  : state.problem || state.error || "Not running"
            }
          />
        </PanelSectionRow>
        {state.connected && !state.running && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              onClick={() => onNavigate({ view: "login" })}
            >
              Sign in with code
            </ButtonItem>
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              const res = state.connected ? await restartEngine() : await startServiceNow();
              setBusy(false);
              if (!res.ok) {
                toaster.toast({ title: "Service error", body: res.error ?? "Failed" });
              } else {
                toaster.toast({
                  title: "Hoard",
                  body: state.connected ? "Restarting sync engine..." : "Starting sync service...",
                });
                setTimeout(() => {
                  onRefresh();
                  load();
                }, 1500);
              }
            }}
          >
            {state.connected ? "Restart sync engine" : "Start service"}
          </ButtonItem>
        </PanelSectionRow>
        {state.connected && state.running && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              disabled={busy}
              onClick={() =>
                confirmAction({
                  title: "Sign out",
                  description:
                    "Sign out of Hoard on this device? Syncing will pause until you sign in again.",
                  okText: "Sign out",
                  destructive: true,
                  onConfirm: async () => {
                    setBusy(true);
                    const res = await signOut();
                    setBusy(false);
                    if (!res.ok) {
                      toaster.toast({ title: "Sign out failed", body: res.error ?? "Failed" });
                    } else {
                      toaster.toast({ title: "Hoard", body: "Signed out" });
                      onRefresh();
                      load();
                    }
                  },
                })
              }
            >
              Sign out
            </ButtonItem>
          </PanelSectionRow>
        )}
      </PanelSection>
    </>
  );
}
