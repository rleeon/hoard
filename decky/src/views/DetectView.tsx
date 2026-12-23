import { ButtonItem, Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { toaster } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import {
  adoptSave,
  cachedDetection,
  listIgnored,
  listLibrary,
  scanGames,
  setIgnored,
  tailPath,
  trackDetected,
} from "../api";
import { confirmAction, SubHeader } from "../components";
import type { DetectedGame, IgnoredGame, LibrarySave, ScanNote, State } from "../types";

export function DetectView({
  state,
  scanNote,
  onBack,
  onRefresh,
}: {
  state: State;
  scanNote: ScanNote | null;
  onBack: () => void;
  onRefresh: () => void;
}) {
  const [scanning, setScanning] = useState<"normal" | "deep" | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [detected, setDetected] = useState<DetectedGame[] | null>(null);
  const [saves, setSaves] = useState<LibrarySave[]>([]);
  const [ignored, setIgnoredList] = useState<IgnoredGame[]>([]);

  const loadAll = useCallback(() => {
    if (!state.connected) return;
    void Promise.all([cachedDetection(), listLibrary(), listIgnored()]).then(([c, l, i]) => {
      if (c.ok) setDetected(c.report?.games ?? []);
      if (l.ok && l.saves) setSaves(l.saves);
      if (i.ok && i.games) setIgnoredList(i.games);
    });
  }, [state.connected]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  const progressText =
    scanning && scanNote?.note === "progress" && scanNote.total
      ? `Scanning ${scanNote.done ?? 0}/${scanNote.total}...`
      : scanning === "deep"
        ? "Running deep scan..."
        : scanning === "normal"
          ? "Scanning..."
          : "";

  async function runScan(deep: boolean) {
    if (scanning) return;
    setScanning(deep ? "deep" : "normal");
    const res = await scanGames(deep);
    setScanning(null);
    if (!res.ok) {
      toaster.toast({ title: "Scan failed", body: res.error ?? "Could not scan" });
      return;
    }
    const found = res.report?.games ?? [];
    setDetected(found);
    loadAll();
    toaster.toast({ title: "Hoard", body: `Found ${found.length} games` });
  }

  const trackedSlugs = new Set(saves.filter((s) => !s.orphan).map((s) => s.game_slug));
  const trackedPaths = new Set(saves.filter((s) => !s.orphan).map((s) => s.local_path));
  const detectedBySlug = new Map<string, DetectedGame>();
  for (const g of detected ?? []) {
    if (g.found_paths && g.found_paths.length > 0) {
      detectedBySlug.set(g.slug, g);
    }
  }

  // Cloud-only saves whose game has a detected save folder on this device.
  const linkable = saves
    .filter((s) => s.orphan && !trackedSlugs.has(s.game_slug) && detectedBySlug.has(s.game_slug))
    .map((s) => ({
      save: s,
      path: detectedBySlug.get(s.game_slug)!.found_paths[0],
    }));
  const linkableSlugs = new Set(linkable.map((l) => l.save.game_slug));

  const untracked = (detected ?? []).filter(
    (g) =>
      g.found_paths &&
      g.found_paths.length > 0 &&
      !trackedSlugs.has(g.slug) &&
      !linkableSlugs.has(g.slug) &&
      !trackedPaths.has(g.found_paths[0]),
  );

  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />
      <PanelSection title="Detect games">
        {progressText && (
          <PanelSectionRow>
            <Field label="In progress" description={progressText} />
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            disabled={!state.connected || scanning !== null}
            onClick={() => void runScan(false)}
          >
            {scanning === "normal" ? "Scanning..." : "Scan now"}
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description="Also checks Wine/Proton prefixes and extra roots"
            disabled={!state.connected || scanning !== null}
            onClick={() => void runScan(true)}
          >
            {scanning === "deep" ? "Deep scanning..." : "Deep scan"}
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>

      {linkable.length > 0 && (
        <PanelSection title={`Ready to link from cloud (${linkable.length})`}>
          {linkable.map(({ save, path }) => (
            <PanelSectionRow key={save.save_id}>
              <ButtonItem
                layout="below"
                label={save.display_name}
                description={`Cloud v${save.cloud_version_num ?? "-"} · ${tailPath(path)}`}
                disabled={!state.running || busyKey !== null}
                onClick={async () => {
                  setBusyKey(save.save_id);
                  const res = await adoptSave(save.save_id, save.game_slug, save.label, path);
                  setBusyKey(null);
                  if (!res.ok) {
                    toaster.toast({ title: "Link failed", body: res.error ?? "Failed" });
                  } else {
                    toaster.toast({ title: save.display_name, body: "Linked to this device" });
                    loadAll();
                    onRefresh();
                  }
                }}
              >
                {busyKey === save.save_id ? "Linking..." : "Link to this device"}
              </ButtonItem>
            </PanelSectionRow>
          ))}
        </PanelSection>
      )}

      {detected !== null && (
        <PanelSection title={`Detected, not tracked (${untracked.length})`}>
          {untracked.length === 0 ? (
            <PanelSectionRow>
              <Field
                description={
                  detected.length === 0
                    ? "Run a scan to find installed games."
                    : "All detected games are already tracked."
                }
              />
            </PanelSectionRow>
          ) : (
            untracked.slice(0, 20).map((g) => (
              <div key={g.slug}>
                <PanelSectionRow>
                  <ButtonItem
                    layout="below"
                    label={g.display_name}
                    description={tailPath(g.found_paths[0])}
                    disabled={!state.running || busyKey !== null}
                    onClick={async () => {
                      setBusyKey(`track:${g.slug}`);
                      const res = await trackDetected(
                        g.slug,
                        g.found_paths[0],
                        g.display_name,
                        g.steam_app_id ?? null,
                      );
                      setBusyKey(null);
                      if (!res.ok) {
                        toaster.toast({ title: "Could not track", body: res.error ?? "Failed" });
                      } else {
                        toaster.toast({ title: g.display_name, body: "Now tracking" });
                        loadAll();
                        onRefresh();
                      }
                    }}
                  >
                    {busyKey === `track:${g.slug}` ? "Adding..." : "Track"}
                  </ButtonItem>
                </PanelSectionRow>
                <PanelSectionRow>
                  <ButtonItem
                    layout="below"
                    disabled={busyKey !== null}
                    onClick={() =>
                      confirmAction({
                        title: `Ignore ${g.display_name}?`,
                        description:
                          "Hide this game from future scans. You can reactivate it below at any time.",
                        okText: "Ignore",
                        onConfirm: async () => {
                          setBusyKey(`ignore:${g.slug}`);
                          const res = await setIgnored(g.slug, true);
                          setBusyKey(null);
                          if (!res.ok) {
                            toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                          } else {
                            loadAll();
                          }
                        },
                      })
                    }
                  >
                    Ignore {g.display_name}
                  </ButtonItem>
                </PanelSectionRow>
              </div>
            ))
          )}
        </PanelSection>
      )}

      {ignored.length > 0 && (
        <PanelSection title={`Ignored (${ignored.length})`}>
          {ignored.map((g) => (
            <PanelSectionRow key={g.slug}>
              <ButtonItem
                layout="below"
                label={g.display_name}
                disabled={busyKey !== null}
                onClick={async () => {
                  setBusyKey(`unignore:${g.slug}`);
                  const res = await setIgnored(g.slug, false);
                  setBusyKey(null);
                  if (!res.ok) {
                    toaster.toast({ title: "Hoard", body: res.error ?? "Failed" });
                  } else {
                    toaster.toast({ title: g.display_name, body: "Reactivated" });
                    loadAll();
                  }
                }}
              >
                {busyKey === `unignore:${g.slug}` ? "Restoring..." : "Reactivate"}
              </ButtonItem>
            </PanelSectionRow>
          ))}
        </PanelSection>
      )}
    </>
  );
}
