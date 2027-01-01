/** What a backup's failure is called here (`failure.*`): the engine words them for its
 *  log, in English. The same table as the notifications' (`hoardd/src/notify/text.rs`,
 *  which says why each is where it is); a test keeps the two equal. */
export const FAILURES: [string, string[]][] = [
  ["storage", ["can't reach the storage endpoint"]],
  ["level", ["this version was taken from"]],
  ["server", ["server error ("]],
  ["signed_out", [" 401", "(401", "unauthorized"]],
  ["rate", [" 429", "(429"]],
  ["unreachable", ["error sending request", "connection refused", "dns error", "/v1/health probe", "broken pipe"]],
  ["timeout", ["timed out", "timeout"]],
  ["disk_full", ["no space left", "(os error 28)", "(os error 112)"]],
  ["permission", ["permission denied", "(os error 13)", "(os error 5)"]],
  ["busy", ["while it was being uploaded", "(os error 32)", "(os error 33)"]],
];

/** The message for `error`, the log's own words. */
export function plainError(error: string): string {
  const said = error.toLowerCase();
  const known = FAILURES.find(([, signs]) => signs.some((sign) => said.includes(sign)));
  return `failure.${known?.[0] ?? "other"}`;
}
