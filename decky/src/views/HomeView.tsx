import { ButtonItem, Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { toaster } from "@decky/api";
import { useState } from "react";
import { ago, formatBytes, host, startServiceNow, syncNow, updatePhaseName } from "../api";
import type { AccountSummary, DeviceInfo, Route, State, UpdateState } from "../types";

export function HomeView({
  state,
  account,
  alertCount,
  otherPlaying,
  update,
  onNavigate,
  onRefresh,
}: {
  state: State;
  account: AccountSummary | null;
  alertCount: number;
  otherPlaying: DeviceInfo[];
  update: UpdateState | null;
  onNavigate: (route: Route) => void;
  onRefresh: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [starting, setStarting] = useState(false);

  const saves = `${state.watched} ${state.watched === 1 ? "save" : "saves"}`;
  const playing = state.slots.filter((s) => s.running);
  const updatePhase = updatePhaseName(update);
  const hasUpdate = updatePhase === "ready" || updatePhase === "waiting";
  const needsLogin =
    state.connected &&
    !state.running &&
    (state.engine_reason === "no_session" ||
      state.engine_reason === "session_expired" ||
      state.engine_reason === "keyring_unreadable");

  const quotaLine = account
    ? account.storage_limit_bytes > 0
      ? `${formatBytes(account.storage_used_bytes)} / ${formatBytes(account.storage_limit_bytes)}`
      : formatBytes(account.storage_used_bytes)
    : "";

  const statusDesc = !state.connected
    ? state.error
    : state.running
      ? [saves, quotaLine, host(state.server)].filter(Boolean).join(" · ")
      : state.problem;

  return (
    <>
      <PanelSection>
        <PanelSectionRow>
          <Field
            label={!state.connected ? "Sleeping" : state.running ? "Syncing" : "Paused"}
            description={statusDesc}
          />
        </PanelSectionRow>

        {!state.connected && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              disabled={starting}
              onClick={async () => {
                setStarting(true);
                const res = await startServiceNow();
                setStarting(false);
                if (!res.ok) {
                  toaster.toast({ title: "Could not start service", body: res.error ?? "Failed" });
                } else {
                  toaster.toast({ title: "Hoard", body: "Starting sync service..." });
                  setTimeout(onRefresh, 1500);
                }
              }}
            >
              {starting ? "Starting..." : "Start service"}
            </ButtonItem>
          </PanelSectionRow>
        )}

        {needsLogin && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              description="Approve on your phone or PC without leaving Game Mode"
              onClick={() => onNavigate({ view: "login" })}
            >
              Sign in with code
            </ButtonItem>
          </PanelSectionRow>
        )}

        {account && (account.storage_status === "full" || account.storage_status === "purging") && (
          <PanelSectionRow>
            <Field
              label={account.storage_status === "full" ? "Cloud storage full" : "Cloud storage near limit"}
              description={
                account.storage_status === "full"
                  ? "Uploads are paused until space is freed."
                  : "Older versions are being pruned to make room."
              }
            />
          </PanelSectionRow>
        )}

        {alertCount > 0 && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              label={alertCount === 1 ? "1 save alert" : `${alertCount} save alerts`}
              description="Review folder or sync issues"
              onClick={() => onNavigate({ view: "games" })}
            >
              View alerts
            </ButtonItem>
          </PanelSectionRow>
        )}

        {otherPlaying.length > 0 && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              label="Active on another device"
              description={otherPlaying
                .map((d) => `${d.device_name}: ${d.playing.map((p) => p.name).join(", ")}`)
                .join(" · ")}
              onClick={() => onNavigate({ view: "system" })}
            >
              View devices
            </ButtonItem>
          </PanelSectionRow>
        )}

        {playing.map((slot) => (
          <PanelSectionRow key={slot.save_id}>
            <ButtonItem
              layout="below"
              label="Playing"
              description={slot.name}
              onClick={() => onNavigate({ view: "game", saveId: slot.save_id })}
            >
              Open {slot.name}
            </ButtonItem>
          </PanelSectionRow>
        ))}

        {hasUpdate && update?.latest && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              label="Update ready"
              description={`Hoard ${update.latest} is ready to install`}
              onClick={() => onNavigate({ view: "system" })}
            >
              Manage update
            </ButtonItem>
          </PanelSectionRow>
        )}

        <PanelSectionRow>
          <Field
            bottomSeparator="none"
            description="Press here if you have a upload problem or just want do it manually before a shutdown."
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            disabled={!state.connected || !state.running || busy}
            onClick={async () => {
              setBusy(true);
              const error = await syncNow();
              setBusy(false);
              if (error) toaster.toast({ title: "Upload failed", body: error });
              else toaster.toast({ title: "Hoard", body: "Manual upload started" });
            }}
          >
            {busy ? "Uploading..." : "Manual Upload"}
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>

      <PanelSection title="Manage">
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description={
              alertCount > 0 ? `${state.watched} tracked · ${alertCount} alerts` : `${state.watched} tracked`
            }
            disabled={!state.connected}
            onClick={() => onNavigate({ view: "games" })}
          >
            Games
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description="Scan, link cloud saves, ignored"
            disabled={!state.connected}
            onClick={() => onNavigate({ view: "detect" })}
          >
            Detect games
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description="Sync mode, version cap, notifications"
            disabled={!state.connected}
            onClick={() => onNavigate({ view: "settings" })}
          >
            Sync & settings
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description="Devices, conflicts, updates, account"
            onClick={() => onNavigate({ view: "system" })}
          >
            Devices, space & account
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>

      <PanelSection title="Recent">
        {state.recent.length === 0 ? (
          <PanelSectionRow>
            <Field description="Nothing yet." />
          </PanelSectionRow>
        ) : (
          <>
            {state.recent.slice(0, 4).map((item) => (
              <PanelSectionRow key={item.key}>
                <Field label={item.title} description={`${item.body}, ${ago(item.at)}`} />
              </PanelSectionRow>
            ))}
            {state.recent.length > 4 && (
              <PanelSectionRow>
                <ButtonItem layout="below" onClick={() => onNavigate({ view: "recent" })}>
                  See all ({state.recent.length})
                </ButtonItem>
              </PanelSectionRow>
            )}
          </>
        )}
      </PanelSection>
    </>
  );
}
