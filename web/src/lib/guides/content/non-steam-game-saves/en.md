---
title: "Sync non-Steam game saves: Heroic, Lutris & Steam Deck"
description: "Where non-Steam, Heroic, Lutris, DRM-free and custom PC games keep saves on Windows and Steam Deck, and how to back up and sync them with Hoard."
order: 11.5
published: 2026-11-30
updated: 2026-12-28
related: where-are-pc-game-saves-stored, sync-saves-steam-deck-pc, epic-gog-cloud-saves, back-up-game-saves, steam-cloud-alternative
---

Steam Cloud only works for games bought on Steam whose developer turned it on. Everything else — GOG offline installers, itch.io titles, games installed through Heroic, Lutris or Bottles, non-Steam shortcuts on a Steam Deck, and standalone or custom PC builds — has no Steam Cloud at all. [Hoard](/download) tracks local save folders directly on disk, finds thousands of non-Steam titles automatically, and lets you add any custom folder in one click with full version history.

## Where non-Steam games keep saves

Most non-Steam games store saves in the exact same places the game engine uses on Windows, wrapped inside a Wine or Proton prefix when running on Linux or a Steam Deck:

| Setup | Typical save location |
|---|---|
| **Windows (DRM-free, itch.io, standalone)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow`, or the game's install folder |
| **Steam Deck (Added as a non-Steam game)** | `~/.local/share/Steam/steamapps/compatdata/<10-digit ID>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon on Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Game>/pfx/drive_c/users/steamuser/...` (or `drive_c/users/<you>/`) |
| **Lutris** | `~/Games/<game>/drive_c/users/<you>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<bottle>/drive_c/users/<you>/...` |

Two traps catch almost everyone on Steam Deck:

- **Random prefix IDs for non-Steam shortcuts.** Official Steam games use their store AppID under `compatdata/`, while a non-Steam shortcut gets a generated 10-digit number. Removing the shortcut from Steam can delete that entire prefix — and every save inside it — unless you backed it up first.
- **Standalone or unlisted builds.** Brand-new releases, mods, or standalone installs that are not in any launcher or database still write ordinary files to disk.

## How to find any unlisted game's save folder in 60 seconds

If a non-Steam game is not in the community save database yet:

1. Launch the game, make a save, and quit cleanly.
2. **Windows:** open File Explorer in `C:\Users\<you>`, type `datemodified:today` in the search box, and sort by Date modified. Also check inside the game's own install directory.
3. **Linux / Steam Deck:** run `find ~ -type f -mmin -5 -not -path '*/.cache/*'` in Konsole or a terminal to see the exact file that just changed.

Once you see the folder, Hoard only needs you to point at it once. See [where PC game saves are stored](/guides/where-are-pc-game-saves-stored) for the full map of common paths.

## Backing up and syncing non-Steam games with Hoard

Hoard works by folder on disk, not by store account, so a DRM-free copy on your desktop and a Heroic or non-Steam Proton install on your Steam Deck sync into one shared version history:

1. [Install Hoard](/download) on your PC and Steam Deck and sign in to **Hoard One Free** (2 GB, 3 devices, no card required), or point it at [your own server](/guides/self-host-hoard).
2. Open the **Collection**. Hoard automatically scans the community database (20,000+ games) plus Heroic, Lutris, Bottles, Proton prefixes, and non-Steam shortcuts added to Steam.
3. For any standalone, custom or unlisted game, click to **add its save folder manually** once.
4. Play as normal. Hoard snapshots every save while you play and again when you quit, verifies every file with SHA-256, deduplicates versions by content hash, and never overwrites a save while the game is still open.

Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

On Steam Deck, `hoardd` runs silently in Game Mode, and [Hoard's Decky plugin](/download#decky) lets you back up, restore any version, pause and find new games from there, and tells you when a save goes up, comes down or fails.

## Hoard One, or your own server

Hoard is free and open source (AGPL-3.0). **Hoard One** is our managed EU server, free with 2 GB and 3 devices. If you want everything strictly on your own hardware, run `hoard-server` on a PC, NAS or Raspberry Pi: no account with us, no telemetry to us and no quota from us. See [how to self-host Hoard](/guides/self-host-hoard).

<!-- faq -->

## Frequently asked questions

### Does Steam Cloud work for non-Steam games added to Steam?

No. Adding a non-Steam executable to Steam only creates a shortcut and a Proton prefix; Steam never uploads its saves to Steam Cloud.

### What happens to saves if I remove a non-Steam game from Steam on Steam Deck?

Steam can delete the game's `compatdata/<10-digit ID>` prefix along with every save inside it. Backing up the folder with Hoard before removing or reinstalling keeps every version safe on Hoard One or your own server.

### Can Hoard sync a game that isn't in any save database?

Yes. Hoard tracks any local folder on disk with no launcher required. Point it at the folder once as a custom game and it gets the same automatic snapshots, crash rollback and cross-device sync as detected games.

### Can I sync saves between a Windows PC and Heroic or Lutris on Steam Deck?

Yes. Hoard pairs the Windows save folder on your desktop with the matching folder inside the Proton or Wine prefix on your Steam Deck into one history.

### How does Hoard know a game under Proton or Wine is still open?

By the game's own `.exe`. Under Proton and Wine the system shows every Windows game as Wine, so Hoard finds the game's executable among the files Wine has loaded and recognises it like any other game. That's how a save from another machine waits until you quit, and how Hoard backs up once more when you do.

### Does Hoard overwrite graphics settings when syncing non-Steam games between PC and Deck?

By default Hoard backs up settings files alongside saves without applying another machine's graphics config on restore, so your Steam Deck keeps its own resolution and controls.
