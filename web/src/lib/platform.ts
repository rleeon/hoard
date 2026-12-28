export type Platform = 'windows' | 'macos' | 'linux';

/** The system this browser runs on. A phone is `'mobile'`: there is no build for
 *  it here, and its user agent passes for a desktop's (Android says Linux, an
 *  iPhone "like Mac OS X", and an iPad claims to be a Mac). */
export function detectPlatform(): Platform | 'mobile' | null {
  const ua = navigator.userAgent.toLowerCase();
  if (/android|iphone|ipad|ipod/.test(ua)) return 'mobile';
  if (ua.includes('win')) return 'windows';
  if (ua.includes('mac')) return navigator.maxTouchPoints > 1 ? 'mobile' : 'macos';
  if (ua.includes('linux')) return 'linux';
  return null;
}

/** Gets a page from a phone to the computer: the system's share sheet, or the
 *  link on the clipboard where there is none. True when it was copied. */
export async function sendToPc(url: string): Promise<boolean> {
  try {
    if (!navigator.share) {
      await navigator.clipboard.writeText(url);
      return true;
    }
    await navigator.share({ title: 'Hoard', url });
  } catch {
    /* the sheet was closed without choosing, or the clipboard is blocked */
  }
  return false;
}
