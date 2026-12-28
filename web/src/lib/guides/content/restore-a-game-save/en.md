---
title: "How to restore an old game save"
description: "Corrupted save, bad mod or a choice you regret? Roll a game save back to an earlier version, step by step, without losing what's on your PC now."
order: 3
updated: 2026-12-28
related: back-up-game-saves, steam-cloud-alternative, sync-game-saves-across-pcs, recover-corrupted-game-save
published: 2026-06-16
---

A bad decision in-game, a corrupted file, or a botched mod — sometimes you just need to go back. Because Hoard keeps a full version history of every save, restoring an earlier one takes seconds. And because that history lives on the server and is shared by all your machines, you can go back from any PC or Steam Deck, not only the one where things went wrong.

## Restore a previous version

1. Open **Hoard** and go to the game in your **Collection**.
2. Open its **Versions** tab. You'll see every backup with its date and size.
3. Pick the version you want and choose **Restore**.
4. Hoard writes that snapshot back into the game's save folder. Your current save is backed up first, so the restore itself is reversible.

## Restore on a new or reinstalled PC

1. Install Hoard and sign in with your account.
2. Install the game, then find it in the **Collection**, which also lists what you have in the cloud. If it says **In the cloud**, press **Link** to tie it to its folder on this PC.
3. Restore the latest version, or any older one, and keep playing.

Because Hoard locates save folders using the PCGamingWiki community manifest (20,000+ games) plus launcher and Proton/Wine detection, it knows where to put a restored save even on a fresh install, with no manual path hunting.

## When a save is corrupted or a mod broke it

A game that crashes on load, a mod that rewrote something it shouldn't, an autosave that landed halfway through a write: the fix is the same. Open the game's **Versions**, pick the last version from before the problem started, and restore it. Dates and sizes are usually enough to spot the moment things went wrong — a sudden drop in size is a good sign that a save got truncated.

If you're not sure which version is the good one, restore the most likely candidate and check in-game. Trying again costs nothing, because the version you just replaced was kept too.

## What a restore actually does

Three things worth knowing, because they are what make a restore safe to try:

1. **Your current save is captured first.** The restore is reversible: whatever you replaced becomes a version in the history like any other.
2. **Only what's missing is downloaded.** Files already on disk with the right content are used as they are, so restoring a large save after a small change moves a few megabytes instead of the whole folder.
3. **Files that belong to this machine are left alone.** Configuration and logs sitting next to the save are backed up, but not written over your local copies — your key bindings and graphics settings survive a restore that came from another PC.

## Restoring without our servers

If you run your own `hoard-server`, restores work exactly the same way, except the versions come from your machine instead of ours. There is no account with us, no telemetry to us and nothing passing through our servers. See [how to self-host Hoard](/guides/self-host-hoard).

## Tip

Restores are never destructive: the save you replace is captured as a new version first, so you can always undo a restore by restoring the previous entry. Moving from manual local backups to Hoard adds automatic capture on every save plus an off-machine, SHA-256 verified version history you can restore from even after a disk failure.

<!-- faq -->

## Frequently asked questions

### Will restoring overwrite my current progress?

Only after your current save has been captured as a new version. If you restore the wrong one, restore the previous entry and you're back where you started.

### How far back does the history go?

On Hoard One, all the way: no plan has a version limit. The only cap is one you set yourself, **Versions to keep** in **Settings → Versions**, and even that never removes a game's newest version or the ones you've secured with the shield. A self-hosted server thins out old versions by default, keeping recent history complete and older history sparser; you can switch that off in its config to keep everything.

### Can I restore to a PC where the game isn't installed yet?

Install the game first so its save folder exists, then restore. Hoard knows where each game expects its saves, so it writes the snapshot to the right place without you hunting for the path.

### Does restoring work between Windows and a Steam Deck?

Yes. The same game keeps its save in different places on each — on the Deck, inside the Proton prefix — and Hoard writes the restored version wherever that machine expects it.

### Is a restore any different on a self-hosted server?

Barely. Same app, same one-click restore. The difference is how far back you can go: by default a self-hosted server thins out old versions over time, which you can switch off in its config.
