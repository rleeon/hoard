// "Not now" on a warning card lasts the session, as the cards promise: back on
// the next launch if nothing changed. Held here and not in each card, which the
// Panel mounts afresh on every visit, so the warning came back the moment you
// switched tabs.
type Kind = "links" | "folders" | "mirror" | "learn" | "missing";

const dismissed = $state<Record<Kind, Set<string>>>({
  links: new Set(),
  folders: new Set(),
  mirror: new Set(),
  learn: new Set(),
  missing: new Set(),
});

/** `id` is the save's. For `missing` it can also be the folder, whose card is
 *  about every save in it. */
export function isDismissed(kind: Kind, id: string): boolean {
  return dismissed[kind].has(id);
}

export function dismiss(kind: Kind, id: string): void {
  dismissed[kind] = new Set([...dismissed[kind], id]);
}
