/** The three on-device models, as the service holds them. */
import { invoke } from "@tauri-apps/api/core";

/** `hoard_agent::ai::channel::ChannelStatus`. */
export type AiStatus = {
  every_minutes: number;
  saves_mode: string;
  saves_build: number;
  process_enabled: boolean;
  process_build: number;
  compress_enabled: boolean;
  compress_build: number;
  /** Unix seconds of the last look at the channel; 0 if there has been none. */
  checked_at: number;
};

export type AiModel = "saves" | "process" | "compress";

/** `hoard_agent::ai::channel::Checked`. */
export type AiChecked = {
  installed: { model: AiModel; build: number }[];
  status: AiStatus;
};

/** The names the models go by, the same in every language. */
export const AI_NAMES: Record<AiModel, string> = {
  saves: "Ariadne",
  process: "Lynceus",
  compress: "Proteus",
};

/** Nothing when the service is not there or predates the models. */
export async function aiStatus(): Promise<AiStatus | null> {
  try {
    return await invoke<AiStatus | null>("ai_status");
  } catch (e) {
    console.warn("ai status failed:", e);
    return null;
  }
}

/** Looks for new models now; a newer one is in use by the time this answers. */
export function aiCheck(): Promise<AiChecked> {
  return invoke<AiChecked>("ai_check");
}
