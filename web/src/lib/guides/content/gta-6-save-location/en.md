---
title: "GTA 6 save location & PC backup (PS5, Xbox & PC)"
description: "Where GTA 6 saves live on PS5 and Xbox, expected PC save paths, and how to back up and sync any standalone or custom GTA 6 PC save folder with Hoard."
order: 25
published: 2026-10-18
updated: 2026-12-28
related: where-are-pc-game-saves-stored, back-up-game-saves, non-steam-game-saves, sync-game-saves-across-pcs
---

GTA 6 is currently **console-only on PS5 and Xbox Series X|S**, with no official PC release date announced by Rockstar yet. On consoles, saves stay inside the console's own system and cloud rather than a folder you can open. Below is where console saves live, where an official PC version will most likely save based on Rockstar's recent PC releases, and how to automatically back up and sync **any standalone, unlisted or custom PC save folder** with [Hoard](/download) so a crash or corrupted save never wipes your progress.

## Where GTA 6 keeps its saves on console

- **PS5:** stored on the console's internal storage. With a PlayStation Plus subscription, the PS5 also uploads saves to PlayStation cloud storage automatically. Without PlayStation Plus, the only copy is on the console itself.
- **Xbox Series X|S:** stored on the console and synced automatically to Xbox cloud storage under your Microsoft account, with no paid subscription required.

Console saves cannot be browsed as regular folders from a PC. A PS5 can back up the entire console (saves included) to a USB drive, but that archive can only be restored onto a PS5.

## Where GTA 6 PC saves will probably live

Rockstar's recent PC titles all follow the same folder layout under `Documents\Rockstar Games`:

- **GTA V Legacy:** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<profile ID>`
- **GTA V Enhanced:** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<profile ID>`
- **Red Dead Redemption 2:** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<profile ID>`

Each account gets its own subfolder under `Profiles\<profile ID>`. Based on that precedent, an official PC release will likely use `Documents\Rockstar Games\<game name>\Profiles\<profile ID>`, though **that path is not officially confirmed yet** and this page will update as soon as Rockstar releases the PC version.

Watch out for OneDrive: if Windows redirects `Documents` into OneDrive, `Rockstar Games` moves to `%USERPROFILE%\OneDrive\Documents\Rockstar Games`, where OneDrive can lock or overwrite active saves mid-session. See [OneDrive and game saves](/guides/onedrive-game-saves).

## How to back up and sync GTA 6 saves on PC (any build or custom folder)

Hoard does not depend on Steam Cloud, the Rockstar Games Launcher or a game already being listed in the community database. It works directly on **local save folders on disk**, which means it can back up and sync any standalone, non-Steam, early or custom PC install right away.

If you are backing up an unlisted or custom-path PC folder:

1. **Locate the active save folder.** Check `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games`, or inside the game's own install directory. The fastest way to be sure is to save in-game, quit, and search `datemodified:today` in Windows Explorer inside `C:\Users\<you>` (or `find ~ -type f -mmin -5 -not -path '*/.cache/*'` on Linux and Steam Deck). See [where PC game saves are stored](/guides/where-are-pc-game-saves-stored).
2. **Add the folder manually in Hoard.** [Download Hoard](/download) (Windows, Linux, macOS or Steam Deck), sign in to Hoard One Free (2 GB, 3 devices, no card required) or connect [your own self-hosted server](/guides/self-host-hoard), open **Collection**, and point Hoard at that save folder once as a custom game.
3. **Play with automatic version history.** Every time the game writes a save and again when you quit, Hoard creates a SHA-256 verified, deduplicated snapshot. If a crash or unstable build corrupts your save file, open the history and roll back to the previous working version in one click, or sync the exact same folder across a second PC or Steam Deck.

Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

For other launchers and standalone installs, see [syncing non-Steam game saves](/guides/non-steam-game-saves).

## Rockstar's own cloud saves on PC

In GTA V and Red Dead Redemption 2 on PC, cloud sync runs through the Rockstar Games Launcher rather than Steam Cloud, even on Steam copies. Like Steam Cloud, it only keeps the latest state with no version history: if a corrupted save uploads, it overwrites the good copy. Pairing launcher sync with Hoard adds versioned history so you can always step back.

## Playing GTA V or Red Dead Redemption 2 on PC meanwhile?

Both are already on PC, and both are in the community save database Hoard uses, so there's no folder to point at: Hoard finds the `Profiles` folder on its own. Rockstar's launcher keeps only the latest copy, so the history is what gets you back to yesterday's save after a crash or a bad mod. The setup is the same as for any game: see [how to back up game saves](/guides/back-up-game-saves) and [how to sync saves across PCs](/guides/sync-game-saves-across-pcs).

## Can I back up console saves with Hoard?

Not on PS5 or Xbox. Hoard only backs up saves stored as local files on Windows, macOS, Linux and Steam Deck. Console saves stay inside the console's closed storage.

<!-- faq -->

## Frequently asked questions

### Is GTA 6 out on PC?

Not officially. GTA 6 launched on PS5 and Xbox Series X|S first, and Rockstar has not announced an official PC release date yet.

### Where are GTA 6 saves on PS5 and Xbox?

On PS5, saves live on the console and in PlayStation Plus cloud storage if automatic uploads are on. On Xbox Series X|S, saves stay on the console and sync automatically to Xbox cloud storage for free.

### Can Hoard back up a GTA 6 PC save if the game isn't in the save database or has no launcher cloud?

Yes. Hoard tracks any local folder on disk with no Steam or Rockstar Launcher integration required. Point Hoard at the game's save folder once as a custom game and it will automatically snapshot every save, protect against crash corruption with one-click rollback, and sync between your PCs or Steam Deck.

### What if a game overwrites a single autosave slot or corrupts on crash?

Hoard keeps every save event as a separate deduplicated version in your history, even if the game itself only keeps one autosave file. If a crash corrupts the save, you can restore any earlier snapshot without losing the rest of your progress.

### Does the save folder include online progress?

In Rockstar's PC titles (GTA Online and Red Dead Online), online character progress lives on Rockstar's servers rather than in local save files, so local backups only cover single-player Story Mode saves.
