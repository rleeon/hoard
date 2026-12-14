/**
 * Self-hosted reachability escape hatch.
 *
 * A self-hosted session (address + token) is persisted on disk and in the OS
 * keyring, so it survives folder deletion and a full reinstall. If the server
 * is gone (decommissioned, another network, never coming back) the app would
 * retry it for ever with no obvious way out, and the user ends up
 * reinstalling in a loop. The saved server is probed once at boot; if it does
 * not answer, the console says so and offers Retry and Forget server
 * (`console/ServiceNotice.svelte`). Cloud-only users never see it.
 */
import { get, writable } from "svelte/store";
import { healthCheck } from "../api";
import { auth, signOut } from "./auth";

export const serverUnreachable = writable(false);
export const probingServer = writable(false);

export async function probeSelfHostedServer(): Promise<void> {
  const u = get(auth).user;
  if (!u?.server_url) {
    serverUnreachable.set(false);
    return;
  }
  probingServer.set(true);
  try {
    await healthCheck(u.server_url);
    serverUnreachable.set(false);
  } catch (e) {
    console.warn("self-hosted server probe failed:", e);
    serverUnreachable.set(true);
  } finally {
    probingServer.set(false);
  }
}

/** Drops the dead session; the caller takes the user to the first steps. */
export async function forgetUnreachableServer(): Promise<void> {
  await signOut();
  serverUnreachable.set(false);
}
