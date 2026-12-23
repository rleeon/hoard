/**
 * Settings in four groups of a few sections each, and only sections with
 * something in them: a short one joins the section it belongs with (the
 * shortcut over a game goes with the controller and keys, the logs with the
 * help) instead of standing alone. Saves is a group of its own because it is
 * what Hoard does that nothing else does. The language is General's first
 * row (`Language.svelte`), and the bar's language button opens the same choice.
 */

export type SectionId =
  | "general"
  | "notifications"
  | "controls"
  | "proton"
  | "art"
  | "sync"
  | "detection"
  | "versions"
  | "space"
  | "account"
  | "server"
  | "privacy"
  | "about"
  | "help";

export type Section = { id: SectionId; key: string };
export type Group = { id: string; key: string; sections: Section[] };

export const GROUPS: Group[] = [
  {
    id: "app",
    key: "console.group_app",
    sections: [
      { id: "general", key: "settings.section_general" },
      { id: "notifications", key: "settings.section_notifications" },
      { id: "controls", key: "console.sec_controls" },
      { id: "proton", key: "console.sec_proton" },
      { id: "art", key: "console.sec_art" },
    ],
  },
  {
    id: "saves",
    key: "console.group_saves",
    sections: [
      { id: "sync", key: "console.sec_sync" },
      { id: "detection", key: "console.sec_detection" },
      { id: "versions", key: "console.sec_versions" },
      { id: "space", key: "console.sec_space" },
    ],
  },
  {
    id: "account",
    key: "settings.section_account",
    sections: [
      { id: "account", key: "settings.section_account" },
      { id: "server", key: "settings.section_selfhost" },
      { id: "privacy", key: "settings.section_privacy" },
    ],
  },
  {
    id: "hoard",
    key: "console.group_hoard",
    sections: [
      { id: "about", key: "settings.section_about" },
      { id: "help", key: "console.sec_help" },
    ],
  },
];

/** What the session lets show: a self-hosted server's section only with one,
 *  Proton only on Linux. */
export function visibleGroups(has: { server: boolean; linux: boolean }): Group[] {
  return GROUPS.map((g) => ({
    ...g,
    sections: g.sections.filter(
      (s) => (s.id !== "server" || has.server) && (s.id !== "proton" || has.linux),
    ),
  }));
}
