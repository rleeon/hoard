import {
  ButtonItem,
  DropdownItem,
  Field,
  PanelSection,
  PanelSectionRow,
  ToggleField,
} from "@decky/ui";
import { toaster } from "@decky/api";
import { useEffect, useState } from "react";
import {
  agoEpoch,
  getCatalogStatus,
  getSyncPrefs,
  getVersionCaps,
  previewMaxVersions,
  refreshCatalog,
  setMaxVersions,
  setSwitch,
  setSyncPref,
} from "../api";
import { confirmAction, SubHeader } from "../components";
import { SWITCHES, type CatalogInfo, type State, type SyncPrefs } from "../types";

const SYNC_MODES = [
  { data: "manual", label: "Manual only" },
  { data: "backup_only", label: "Backup only" },
  { data: "full_sync", label: "Full sync" },
];

const BACKUP_WAITS = [3, 5, 10, 15].map((secs) => ({ data: secs, label: `${secs} s` }));

const CAP_OPTIONS = [
  { data: 5, label: "5 versions" },
  { data: 10, label: "10 versions" },
  { data: 20, label: "20 versions" },
  { data: 50, label: "50 versions" },
  { data: 100, label: "100 versions" },
  { data: 0, label: "Unlimited" },
];

export function SyncSettingsView({
  state,
  onBack,
}: {
  state: State;
  onBack: () => void;
}) {
  const [prefs, setPrefs] = useState<SyncPrefs | null>(null);
  const [prefsUnsupported, setPrefsUnsupported] = useState(false);
  const [savingPref, setSavingPref] = useState(false);
  const [autoCap, setAutoCap] = useState<number | null | undefined>(undefined);
  const [savingCap, setSavingCap] = useState(false);
  const [catalog, setCatalog] = useState<CatalogInfo | null>(null);
  const [updatingCatalog, setUpdatingCatalog] = useState(false);

  useEffect(() => {
    if (!state.connected) return;
    void getSyncPrefs().then((res) => {
      if (res.ok && res.prefs) {
        setPrefs(res.prefs);
        setPrefsUnsupported(false);
      } else if (res.unsupported) {
        setPrefsUnsupported(true);
      }
    });
    if (state.running) {
      void getVersionCaps().then((res) => {
        if (res.ok) setAutoCap(res.auto_max ?? null);
      });
    }
    void getCatalogStatus().then((res) => {
      if (res.ok && res.catalog) setCatalog(res.catalog);
    });
  }, [state.connected, state.running]);

  async function updatePref(field: string, value: string | number | boolean) {
    setSavingPref(true);
    const res = await setSyncPref(field, value);
    setSavingPref(false);
    if (!res.ok) {
      toaster.toast({ title: "Could not save setting", body: res.error ?? "Failed" });
      return;
    }
    if (res.prefs) setPrefs(res.prefs);
  }

  async function commitCap(next: number | null) {
    setSavingCap(true);
    const res = await setMaxVersions(next, false);
    setSavingCap(false);
    if (!res.ok) {
      toaster.toast({ title: "Could not update version cap", body: res.error ?? "Failed" });
      return;
    }
    setAutoCap(next);
    toaster.toast({ title: "Hoard", body: "Version cap updated" });
  }

  async function changeCap(raw: number) {
    const next = raw === 0 ? null : raw;
    if (next === autoCap) return;
    if (next !== null) {
      setSavingCap(true);
      const preview = await previewMaxVersions(next, false);
      setSavingCap(false);
      // A cap deletes versions for good: with no count, there is nothing to confirm.
      if (!preview.ok || preview.would_delete === undefined) {
        toaster.toast({ title: "Could not update version cap", body: preview.error ?? "Failed" });
        return;
      }
      if (preview.would_delete > 0) {
        confirmAction({
          title: `Keep last ${next} versions?`,
          description: `Lowering the limit will delete ${preview.would_delete} older automatic versions across your saves. Pinned copies stay.`,
          okText: "Apply limit",
          destructive: true,
          onConfirm: () => commitCap(next),
        });
        return;
      }
    }
    await commitCap(next);
  }

  const capOptions =
    autoCap != null && !CAP_OPTIONS.some((o) => o.data === autoCap)
      ? [{ data: autoCap, label: `${autoCap} versions` }, ...CAP_OPTIONS]
      : CAP_OPTIONS;

  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />

      <PanelSection title="Sync settings">
        {prefsUnsupported ? (
          <PanelSectionRow>
            <Field
              label="Update Hoard to change sync settings here"
              description="This version of the sync service does not support editing sync preferences from Decky."
            />
          </PanelSectionRow>
        ) : !prefs ? (
          <PanelSectionRow>
            <Field description="Loading..." />
          </PanelSectionRow>
        ) : (
          <>
            <PanelSectionRow>
              <DropdownItem
                label="Sync mode"
                description={
                  prefs.mode === "manual"
                    ? "Back up and restore only when you press a button"
                    : prefs.mode === "backup_only"
                      ? "Upload changes automatically; restore manually"
                      : "Upload and download saves automatically"
                }
                rgOptions={SYNC_MODES}
                selectedOption={prefs.mode}
                disabled={savingPref}
                onChange={(opt) => void updatePref("mode", String(opt.data))}
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <ToggleField
                label="Automatic mode"
                description="Detect and track new games automatically"
                checked={prefs.automatic_mode}
                disabled={savingPref}
                onChange={(v) => void updatePref("automatic_mode", v)}
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <ToggleField
                label="Back up on game close"
                description="Wait until the game closes instead of uploading on every save"
                checked={prefs.backup_on_close}
                disabled={savingPref}
                onChange={(v) => void updatePref("backup_on_close", v)}
              />
            </PanelSectionRow>
            <PanelSectionRow>
              <DropdownItem
                label="Wait before backup"
                description="How long to wait after the game stops writing"
                rgOptions={BACKUP_WAITS}
                selectedOption={prefs.backup_wait_secs}
                disabled={savingPref}
                onChange={(opt) => void updatePref("backup_wait", Number(opt.data))}
              />
            </PanelSectionRow>
            {autoCap !== undefined && (
              <PanelSectionRow>
                <DropdownItem
                  label="Automatic version limit"
                  description="Maximum automatic backups kept per save"
                  rgOptions={capOptions}
                  selectedOption={autoCap ?? 0}
                  disabled={savingCap}
                  onChange={(opt) => void changeCap(Number(opt.data))}
                />
              </PanelSectionRow>
            )}
          </>
        )}
      </PanelSection>

      <PanelSection title="Game catalog">
        <PanelSectionRow>
          <Field
            label={catalog ? `${catalog.games.toLocaleString()} games` : "Catalog"}
            description={catalog ? `Updated ${agoEpoch(catalog.updated_at)}` : "Loading..."}
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            disabled={!state.connected || updatingCatalog}
            onClick={async () => {
              setUpdatingCatalog(true);
              const res = await refreshCatalog();
              setUpdatingCatalog(false);
              if (!res.ok) {
                toaster.toast({ title: "Catalog update failed", body: res.error ?? "Failed" });
              } else if (res.catalog) {
                setCatalog(res.catalog);
                toaster.toast({
                  title: "Catalog updated",
                  body: `${res.catalog.games.toLocaleString()} games`,
                });
              }
            }}
          >
            {updatingCatalog ? "Updating catalog..." : "Update catalog"}
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>

      {state.switches && (
        <PanelSection title="Notifications">
          {SWITCHES.map(([name, label]) => (
            <PanelSectionRow key={name}>
              <ToggleField
                label={label}
                checked={state.switches![name]}
                onChange={async (value: boolean) => {
                  const error = await setSwitch(name, value);
                  if (error) toaster.toast({ title: "Hoard", body: error });
                }}
              />
            </PanelSectionRow>
          ))}
        </PanelSection>
      )}
    </>
  );
}
