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
