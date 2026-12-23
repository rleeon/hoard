import { ButtonItem, Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { useEffect, useState } from "react";
import { ago, listLibrary, tailPath } from "../api";
import { SubHeader } from "../components";
import type { LibrarySave, Route, SaveFinding, State } from "../types";

function titleOf(save: LibrarySave): string {
  if (save.name) return `${save.display_name} (${save.name})`;
  if (save.slot && save.slot > 1) return `${save.display_name} (#${save.slot})`;
  return save.display_name;
}

export function GamesView({
  state,
  onBack,
  onNavigate,
}: {
  state: State;
  onBack: () => void;
  onNavigate: (route: Route) => void;
}) {
  const [saves, setSaves] = useState<LibrarySave[] | null>(null);
  const [findings, setFindings] = useState<SaveFinding[]>([]);
  const [fallback, setFallback] = useState(false);

  useEffect(() => {
    if (!state.connected) return;
    void listLibrary().then((res) => {
      if (res.ok && res.saves) {
        setSaves(res.saves.filter((s) => !s.orphan));
        setFindings(res.findings ?? []);
        setFallback(false);
      } else {
        setFallback(true);
      }
    });
  }, [state.connected, state.watched]);

  const findingsBySave = new Map<string, number>();
  for (const f of findings) {
    if (f.severity !== "notice") {
      findingsBySave.set(f.save_id, (findingsBySave.get(f.save_id) ?? 0) + 1);
    }
  }

  if (fallback) {
    const sorted = [...state.slots].sort((a, b) => {
      if (a.running !== b.running) return a.running ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
    return (
      <>
        <SubHeader title="Hoard" onBack={onBack} />
        <PanelSection title={`Games (${sorted.length})`}>
          {sorted.length === 0 ? (
            <PanelSectionRow>
              <Field description="No saves are being watched yet." />
            </PanelSectionRow>
          ) : (
            sorted.map((slot) => (
              <PanelSectionRow key={slot.save_id}>
                <ButtonItem
                  layout="below"
                  label={slot.name}
                  description={slot.running ? "Playing now" : tailPath(slot.path)}
                  onClick={() => onNavigate({ view: "game", saveId: slot.save_id })}
                >
                  Open
                </ButtonItem>
              </PanelSectionRow>
            ))
          )}
        </PanelSection>
      </>
    );
  }

  const list = [...(saves ?? [])].sort((a, b) => {
    if (Boolean(a.running) !== Boolean(b.running)) return a.running ? -1 : 1;
    const alertA = (findingsBySave.get(a.save_id) ?? 0) > 0;
    const alertB = (findingsBySave.get(b.save_id) ?? 0) > 0;
    if (alertA !== alertB) return alertA ? -1 : 1;
    if (a.paused !== b.paused) return a.paused ? 1 : -1;
    return titleOf(a).localeCompare(titleOf(b));
  });

  function summaryOf(s: LibrarySave): string {
    const parts: string[] = [];
    const alerts = findingsBySave.get(s.save_id) ?? 0;
    if (s.running) parts.push("Playing");
    if (alerts > 0) parts.push(alerts === 1 ? "1 alert" : `${alerts} alerts`);
    if (s.paused) parts.push("Paused");
    if (s.cloud_version_num != null) {
      if (s.local_version_num != null && s.local_version_num !== s.cloud_version_num) {
        parts.push(`v${s.local_version_num} / cloud v${s.cloud_version_num}`);
      } else {
        parts.push(`v${s.cloud_version_num}`);
      }
    }
    if (s.last_backup_at) {
      const when = ago(s.last_backup_at);
      if (when) parts.push(when);
    }
    return parts.length > 0 ? parts.join(" · ") : tailPath(s.local_path);
  }

  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />
      <PanelSection title={saves === null ? "Games" : `Games (${list.length})`}>
        {saves === null ? (
          <PanelSectionRow>
            <Field description="Loading..." />
          </PanelSectionRow>
        ) : list.length === 0 ? (
          <PanelSectionRow>
            <Field description="No saves tracked on this device yet." />
          </PanelSectionRow>
        ) : (
          list.map((s) => (
            <PanelSectionRow key={s.save_id}>
              <ButtonItem
                layout="below"
                label={titleOf(s)}
                description={summaryOf(s)}
                onClick={() => onNavigate({ view: "game", saveId: s.save_id })}
              >
                Manage
              </ButtonItem>
            </PanelSectionRow>
          ))
        )}
      </PanelSection>
    </>
  );
}
