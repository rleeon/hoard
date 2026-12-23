/**
 * The desktop sign-in this browser started, so /auth/callback can tell it from
 * a link somebody else made.
 *
 * The callback hands the session to whatever listens on the loopback port its
 * URL names. The app's `state` nonce stops a forged callback from reaching the
 * app, but nothing stopped a forged link from reaching the session: opened in a
 * browser already signed in, `/auth/callback?desktop=1&port=N&state=X` sent the
 * access and refresh tokens to port N without a click, and X was whatever the
 * link said. A fresh session arriving in the URL went the same way. Now the
 * tokens leave on their own only when /login, on a click, wrote down this same
 * nonce and port; any other desktop callback asks first.
 *
 * localStorage, not sessionStorage, because a magic link opens in a new tab. A
 * link opened in another browser arrives without the record and gets the
 * question, which costs one click.
 */
const KEY = 'hoard:desktop_handoff';

// The app's loopback listener gives up after 30 minutes (`LISTEN_TIMEOUT` in
// hoard-desktop), so an older record points at a closed port.
const TTL_MS = 30 * 60 * 1000;

type Pending = { state: string; port: string; at: number };

export function rememberDesktopHandoff(state: string, port: string): void {
  // No nonce, nothing to match the callback against: an app build that old
  // gets the question every time.
  if (!state) return;
  try {
    const pending: Pending = { state, port, at: Date.now() };
    localStorage.setItem(KEY, JSON.stringify(pending));
  } catch {
    // Private window or blocked storage: the callback asks instead.
  }
}

/** Whether this browser started the sign-in the callback belongs to. A match is
 *  taken, so it lets one handoff through and no more. */
export function takeDesktopHandoff(state: string, port: string): boolean {
  if (!state) return false;
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return false;
    const pending = JSON.parse(raw) as Partial<Pending>;
    const fresh = typeof pending.at === 'number' && Date.now() - pending.at < TTL_MS;
    if (!fresh) {
      localStorage.removeItem(KEY);
      return false;
    }
    if (pending.state !== state || pending.port !== port) return false;
    localStorage.removeItem(KEY);
    return true;
  } catch {
    return false;
  }
}
