import { ButtonItem, Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { toaster } from "@decky/api";
import { useEffect, useState } from "react";
import { ago, formatBytes, listSnapshots, restoreSave } from "../api";
import { confirmAction, SubHeader } from "../components";
import type { SnapshotEntry } from "../types";

function versionTitle(v: SnapshotEntry): string {
  const base = v.name || v.insight?.t || `v${v.version_num}`;
  const tags: string[] = [];
  if (base !== `v${v.version_num}`) tags.push(`v${v.version_num}`);
  if (v.pin_order != null) tags.push("Pinned");
  else if (v.is_pinned) tags.push("Secured");
  return tags.length > 0 ? `${base} (${tags.join(", ")})` : base;
}

export function VersionsView({
  saveId,
  title,
  localVersion,
  onBack,
  onRestored,
}: {
  saveId: string;
  title: string;
  localVersion: number | null;
  onBack: () => void;
  onRestored: () => void;
}) {
  const [versions, setVersions] = useState<SnapshotEntry[] | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void listSnapshots(saveId, false).then((res) => {
      if (!res.ok) {
        setError(res.error ?? "Could not load versions");
        setVersions([]);
        return;
      }
      const active = (res.snapshots ?? []).filter((v) => !v.deleted_at);
      active.sort((a, b) => {
        const pinA = a.pin_order ?? Number.MAX_SAFE_INTEGER;
        const pinB = b.pin_order ?? Number.MAX_SAFE_INTEGER;
        if (pinA !== pinB) return pinA - pinB;
        return b.version_num - a.version_num;
      });
      setVersions(active);
    });
  }, [saveId]);

  function descOf(v: SnapshotEntry): string {
    const parts: string[] = [];
    if (localVersion === v.version_num) parts.push("On this device");
    const when = ago(v.created_at);
    if (when) parts.push(when);
    if (v.device_name) parts.push(v.device_name);
    if (v.total_size_bytes > 0) parts.push(formatBytes(v.total_size_bytes));
    return parts.join(" · ");
  }

  return (
    <>
      <SubHeader title={title} onBack={onBack} />
      <PanelSection title="Versions">
        {versions === null ? (
          <PanelSectionRow>
            <Field description="Loading versions..." />
          </PanelSectionRow>
        ) : error ? (
          <PanelSectionRow>
            <Field label="Could not load versions" description={error} />
          </PanelSectionRow>
        ) : versions.length === 0 ? (
          <PanelSectionRow>
            <Field description="No versions stored yet." />
          </PanelSectionRow>
        ) : (
          versions.slice(0, 25).map((v) => (
            <PanelSectionRow key={v.version_num}>
              <ButtonItem
                layout="below"
                label={versionTitle(v)}
                description={descOf(v)}
                disabled={busy}
                onClick={() =>
                  confirmAction({
                    title: `Restore v${v.version_num}?`,
                    description: `Replace ${title}'s local save with v${v.version_num}. Hoard will upload a safety backup of your current folder first.`,
                    okText: `Restore v${v.version_num}`,
                    onConfirm: async () => {
                      setBusy(true);
                      const res = await restoreSave(saveId, v.version_num, true);
                      setBusy(false);
                      if (!res.ok) {
                        toaster.toast({ title: "Restore failed", body: res.error ?? "Failed" });
                      } else {
                        toaster.toast({
                          title,
                          body: `Restored v${v.version_num} (${res.files_extracted ?? 0} files)`,
                        });
                        onRestored();
                        onBack();
                      }
                    },
                  })
                }
              >
                {busy ? "Restoring..." : "Restore"}
              </ButtonItem>
            </PanelSectionRow>
          ))
        )}
      </PanelSection>
    </>
  );
}
