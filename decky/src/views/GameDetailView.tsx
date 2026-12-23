import {
  ButtonItem,
  DropdownItem,
  Field,
  PanelSection,
  PanelSectionRow,
  ToggleField,
} from "@decky/ui";
import { toaster } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import {
  ago,
  backupSave,
  formatBytes,
  listLibrary,
  restoreSave,
  setSaveBackupOnClose,
  setSaveLocalPath,
  setSavePaused,
  tailPath,
  untrackSave,
} from "../api";
import { confirmAction, SubHeader } from "../components";
import type { LibrarySave, Route, SaveFinding, State } from "../types";

const WHEN_OPTIONS = [
  { data: "default", label: "Follow global setting" },
  { data: "saving", label: "When the game saves" },
  { data: "closing", label: "When the game closes" },
];

export function GameDetailView({
  state,
  saveId,
  onBack,
  onNavigate,
  onRefresh,
}: {
  state: State;
  saveId: string;
  onBack: () => void;
  onNavigate: (route: Route) => void;
  onRefresh: () => void;
}) {
  const [save, setSave] = useState<LibrarySave | null>(null);
  const [findings, setFindings] = useState<SaveFinding[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);

  const slot = state.slots.find((s) => s.save_id === saveId);

  const load = useCallback(() => {
    void listLibrary().then((res) => {
      if (res.ok && res.saves) {
        setSave(res.saves.find((s) => s.save_id === saveId) ?? null);
        setFindings((res.findings ?? []).filter((f) => f.save_id === saveId));
      }
      setLoaded(true);
    });
  }, [saveId]);

  useEffect(() => {
    load();
  }, [load]);

  const title = save
    ? save.name
      ? `${save.display_name} (${save.name})`
      : save.display_name
    : slot?.name;

  if (loaded && !save && !slot) {
    return (
      <>
        <SubHeader title="Games" onBack={onBack} />
        <PanelSection>
          <PanelSectionRow>
            <Field label="Save not found" description="This save is no longer tracked here." />
          </PanelSectionRow>
        </PanelSection>
      </>
    );
  }

  const paused = save?.paused ?? false;
  const running = Boolean(save?.running ?? slot?.running);
  const folder = save?.local_path ?? slot?.path ?? "";
  const hasCloud = (save?.cloud_version_num ?? 0) > 0;
  const whenMode: "default" | "saving" | "closing" =
    save?.backup_on_close === true
      ? "closing"
      : save?.backup_on_close === false
        ? "saving"
        : "default";

  const statusParts: string[] = [];
  if (running) statusParts.push("Playing");
  else if (paused) statusParts.push("Paused");
  else statusParts.push("Watching");
  if (save?.local_version_num != null || save?.cloud_version_num != null) {
    statusParts.push(
      `Local v${save?.local_version_num ?? "-"} / Cloud v${save?.cloud_version_num ?? "-"}`,
    );
  }
  if (save?.local_size_bytes != null && save.local_size_bytes > 0) {
    statusParts.push(formatBytes(save.local_size_bytes));
  }
  if (save?.last_backup_at) {
    const when = ago(save.last_backup_at);
    if (when) statusParts.push(when);
  }

  return (
    <>
      <SubHeader title="Games" onBack={onBack} />
      <PanelSection title={title ?? "Loading..."}>
        <PanelSectionRow>
          <Field
            label={statusParts.join(" · ")}
            description={folder ? tailPath(folder) : undefined}
          />
        </PanelSectionRow>

        <PanelSectionRow>
          <ButtonItem
            layout="below"
            disabled={!state.running || paused || busy}
            onClick={async () => {
              setBusy(true);
              const res = await backupSave(saveId);
              setBusy(false);
              if (!res.ok) {
                toaster.toast({ title: "Upload failed", body: res.error ?? "Failed" });
              } else {
                toaster.toast({ title: title ?? "Hoard", body: "Backup requested" });
              }
            }}
          >
            {busy ? "Working..." : "Back up now"}
          </ButtonItem>
        </PanelSectionRow>

        {save && (
          <>
            <PanelSectionRow>
              <ButtonItem
                layout="below"
                disabled={!state.running || !hasCloud || busy}
                description={
                  hasCloud
                    ? `Download v${save.cloud_version_num} (uploads a safety copy first)`
                    : "No cloud versions yet"
                }
                onClick={() =>
                  confirmAction({
                    title: `Restore ${title}?`,
                    description: `Replace the local save with cloud v${save.cloud_version_num}. Hoard will upload a safety copy of your current folder first.`,
                    okText: "Restore latest",
                    onConfirm: async () => {
                      setBusy(true);
                      const res = await restoreSave(saveId, null, true);
                      setBusy(false);
                      if (!res.ok) {
                        toaster.toast({ title: "Restore failed", body: res.error ?? "Failed" });
                      } else {
                        toaster.toast({
                          title: title ?? "Hoard",
                          body: `Restored v${res.version_num} (${res.files_extracted ?? 0} files)`,
                        });
                        load();
                        onRefresh();
                      }
                    },
                  })
                }
              >
                Restore latest
              </ButtonItem>
            </PanelSectionRow>

            <PanelSectionRow>
              <ButtonItem
                layout="below"
                disabled={!state.running || !hasCloud || busy}
                onClick={() =>
                  onNavigate({
                    view: "versions",
                    saveId,
                    title: title ?? save.display_name,
                    localVersion: save.local_version_num ?? null,
                  })
                }
              >
                Previous versions
              </ButtonItem>
            </PanelSectionRow>
          </>
        )}
      </PanelSection>

      {findings.length > 0 && (
        <PanelSection title={`Alerts (${findings.length})`}>
          {findings.map((f, idx) => (
            <div key={`${f.code}-${idx}`}>
              <PanelSectionRow>
                <Field label={f.severity === "error" ? "Problem" : "Warning"} description={f.detail} />
              </PanelSectionRow>
              {f.suggested_path && (
                <PanelSectionRow>
                  <ButtonItem
                    layout="below"
                    description={tailPath(f.suggested_path)}
                    disabled={busy}
                    onClick={() =>
                      confirmAction({
                        title: "Use suggested folder?",
                        description: `Point ${title} to ${f.suggested_path}?`,
                        okText: "Update folder",
                        onConfirm: async () => {
                          setBusy(true);
                          const res = await setSaveLocalPath(saveId, f.suggested_path!);
                          setBusy(false);
                          if (!res.ok) {
                            toaster.toast({ title: "Update failed", body: res.error ?? "Failed" });
                          } else {
                            toaster.toast({ title: title ?? "Hoard", body: "Save folder updated" });
                            load();
                            onRefresh();
                          }
                        },
                      })
                    }
                  >
                    Use suggested folder
                  </ButtonItem>
                </PanelSectionRow>
              )}
            </div>
          ))}
        </PanelSection>
      )}

      {save && (
        <PanelSection title="Save options">
          <PanelSectionRow>
            <ToggleField
              label="Pause syncing"
              description="Keep this save in the list without uploading or downloading"
              checked={paused}
              disabled={busy}
              onChange={async (value) => {
                setBusy(true);
                const res = await setSavePaused(saveId, value);
                setBusy(false);
                if (!res.ok) {
                  toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                } else {
                  load();
                  onRefresh();
                }
              }}
            />
          </PanelSectionRow>
          <PanelSectionRow>
            <DropdownItem
              label="When to back up"
              rgOptions={WHEN_OPTIONS}
              selectedOption={whenMode}
              disabled={busy}
              onChange={async (opt) => {
                setBusy(true);
                const res = await setSaveBackupOnClose(
                  saveId,
                  opt.data as "default" | "saving" | "closing",
                );
                setBusy(false);
                if (!res.ok) {
                  toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                } else {
                  load();
                }
              }}
            />
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              disabled={busy}
              onClick={() =>
                confirmAction({
                  title: `Stop tracking ${title}?`,
                  description:
                    "Hoard will stop watching this folder on this device. Your copies in the cloud stay safe.",
                  okText: "Stop tracking",
                  destructive: true,
                  onConfirm: async () => {
                    setBusy(true);
                    const res = await untrackSave(saveId);
                    setBusy(false);
                    if (!res.ok) {
                      toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                    } else {
                      toaster.toast({ title: title ?? "Hoard", body: "Stopped tracking" });
                      onRefresh();
                      onBack();
                    }
                  },
                })
              }
            >
              Stop tracking on this device
            </ButtonItem>
          </PanelSectionRow>
        </PanelSection>
      )}
    </>
  );
}
