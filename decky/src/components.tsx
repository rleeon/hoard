import { ButtonItem, ConfirmModal, PanelSection, PanelSectionRow, showModal } from "@decky/ui";
import { FaArrowLeft } from "react-icons/fa";

export function SubHeader({ title, onBack }: { title: string; onBack: () => void }) {
  return (
    <PanelSection>
      <PanelSectionRow>
        <ButtonItem layout="below" onClick={onBack}>
          <span style={{ display: "inline-flex", alignItems: "center", gap: "8px" }}>
            <FaArrowLeft /> Back to {title}
          </span>
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}

export function confirmAction(opts: {
  title: string;
  description: string;
  okText?: string;
  destructive?: boolean;
  onConfirm: () => void | Promise<void>;
}): void {
  showModal(
    <ConfirmModal
      strTitle={opts.title}
      strDescription={opts.description}
      strOKButtonText={opts.okText ?? "Confirm"}
      strCancelButtonText="Cancel"
      bDestructiveWarning={opts.destructive}
      onOK={() => {
        void opts.onConfirm();
      }}
    />,
  );
}
