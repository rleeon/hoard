/**
 * What the setup does with the server address someone types. A bare host
 * ("ubserver", "192.168.1.20:12421") gets a scheme so nobody has to remember
 * it, picked from the host: a local or private address (a server with no
 * reverse proxy) speaks plain HTTP, a public domain is assumed behind TLS.
 * Turning "myserver:12421" into an https:// URL that a LAN box without TLS
 * cannot answer was the first cause of "can't reach the server".
 */

/** The address with its scheme, or `null` when it cannot be a host at all
 *  (spaces: a friendly name like "mi servidor" typed into the field). */
export function normalizeServerUrl(raw: string): string | null {
  const s = raw.trim();
  if (!s) return null;
  let withScheme: string;
  if (s.startsWith("http://") || s.startsWith("https://")) {
    withScheme = s;
  } else {
    const host = s.replace(/[:/].*$/, "");
    withScheme = `${isLocalHost(host) ? "http" : "https"}://${s}`;
  }
  if (/\s/.test(withScheme.replace(/^https?:\/\//, ""))) return null;
  return withScheme;
}

/** localhost, a `.local` or single-label LAN name, or a loopback, RFC 1918 or
 *  Tailscale CGNAT address: a server reached over plain http://. */
export function isLocalHost(host: string): boolean {
  const h = host.toLowerCase();
  if (h === "localhost" || h.endsWith(".local")) return true;
  if (!h.includes(".")) return true;
  const m = h.match(/^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.\d{1,3}$/);
  if (m) {
    const a = Number(m[1]);
    const b = Number(m[2]);
    if (a === 127 || a === 10) return true;
    if (a === 192 && b === 168) return true;
    if (a === 172 && b >= 16 && b <= 31) return true;
    if (a === 100 && b >= 64 && b <= 127) return true;
  }
  return false;
}
