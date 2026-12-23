import { Field, PanelSection, PanelSectionRow } from "@decky/ui";
import { ago } from "../api";
import { SubHeader } from "../components";
import type { State } from "../types";

export function RecentView({ state, onBack }: { state: State; onBack: () => void }) {
  return (
    <>
      <SubHeader title="Hoard" onBack={onBack} />
      <PanelSection title={`Recent activity (${state.recent.length})`}>
        {state.recent.length === 0 ? (
          <PanelSectionRow>
            <Field description="Nothing yet." />
          </PanelSectionRow>
        ) : (
          state.recent.map((item) => (
            <PanelSectionRow key={item.key}>
              <Field label={item.title} description={`${item.body}, ${ago(item.at)}`} />
            </PanelSectionRow>
          ))
        )}
      </PanelSection>
    </>
  );
}
