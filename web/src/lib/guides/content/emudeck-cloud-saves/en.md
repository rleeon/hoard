---
title: "EmuDeck cloud saves: sync Steam Deck & PC emulators"
description: "Sync EmuDeck emulator saves between Steam Deck and PC automatically with version history: ~/Emulation/saves paths, Hoard's Decky plugin and setup."
order: 14.5
published: 2026-11-30
updated: 2026-12-28
related: sync-saves-steam-deck-pc, back-up-emulator-saves, retroarch-save-sync, pcsx2-cloud-saves, dolphin-cloud-saves, duckstation-cloud-saves
---

EmuDeck sets up your emulators on Steam Deck and gathers their save folders under `~/Emulation/saves/`, but keeping those saves in sync with a Windows or Linux PC — with real version history in case a memory card or state breaks — is another job. [Hoard](/download) backs up and syncs your EmuDeck emulators automatically in the background from Game Mode, pairs with a [Decky Loader plugin](/download#decky), and matches the Deck's folders directly with the same emulators on your desktop PC.

## How EmuDeck organizes saves

EmuDeck places one folder per emulator under `~/Emulation/saves/` (or `<microSD>/Emulation/saves/` if you installed EmuDeck to an SD card). Under the hood, most of those folders are symbolic links pointing into each emulator's Flatpak directory (`~/.var/app/<app-id>/...`), while RetroArch points its save directory straight at `~/Emulation/saves/retroarch/saves`.

Common EmuDeck save locations:

- **RetroArch:** `~/Emulation/saves/retroarch/saves` (and `states` for save states)
- **PCSX2 (PS2):** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii):** `~/Emulation/saves/dolphin/GC` and `Wii`
- **DuckStation (PS1):** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP):** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3):** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U):** `~/Emulation/saves/cemu/saves`

## Back up EmuDeck saves by hand

Copying `~/Emulation/saves` to a USB drive looks like a backup, but it may not be one: where a folder is a link, you can end up copying the link and not the saves behind it. EmuDeck's own wiki warns about this.

To get the real files, close your emulators, switch to **Desktop Mode**, open Konsole and make an archive that follows the links:

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

The `h` is what follows the links. If EmuDeck is on a microSD card, change `~/Emulation` to the folder on the card. A warning about a missing file usually means a link to an emulator you don't have installed, and the rest is still copied. Then move `emudeck-saves.tar.gz` somewhere that isn't the Deck.

That gives you one copy from one day. For a new version after every save, let Hoard do it. Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

## EmuDeck CloudSync vs Hoard

EmuDeck includes its own CloudSync feature built on Rclone against Google Drive, OneDrive or Dropbox. It works if you only want a cloud drive mirror, with two practical limits:

- **Latest copy only.** Syncing to a cloud drive overwrites the previous file: if a corrupted memory card or a wrong save uploads, it replaces the good copy on your other machine.
- **No cross-layout matching by default.** Your Steam Deck uses Flatpak/EmuDeck folders while your Windows PC uses `Documents` or `%APPDATA%` per emulator.

Hoard knows 21 emulator presets on Windows, Linux, macOS and Steam Deck (Flatpak and EmuDeck), maps the Deck's folder to your PC's folder for the same emulator, keeps **every version deduplicated by content hash**, and verifies every transfer with SHA-256.

## Setting up Hoard with EmuDeck and Decky

1. On the Steam Deck, switch to **Desktop Mode**, go to [the download page](/download), and run **Hoard Setup** for Linux. It installs into your home folder, so SteamOS updates leave it untouched.
2. Sign in to **Hoard One Free** (2 GB, 3 devices, no card required) or connect [your own self-hosted server](/guides/self-host-hoard).
3. Open the **Collection**. Hoard detects installed emulators automatically (RetroArch, PCSX2, Dolphin, DuckStation, PPSSPP, RPCS3, Cemu, Ryujinx and more). If your EmuDeck install lives on a microSD card or custom folder, add that emulator's save folder once in **Settings → Detection → Watch manually**.
4. Optional: if you use Decky Loader, install [Hoard's Decky plugin](/download#decky) to back up, restore any version, pause and find new games without leaving Game Mode, with a notification whenever a save uploads, restores or fails.
5. Install Hoard on your Windows or Linux PC with the same account and enable the same emulators.
6. Return to Game Mode. `hoardd` runs in the background with no window open.

## Traps worth avoiding

- **Do not run two sync tools on the same save folder.** If you switch to Hoard, disable EmuDeck's CloudSync for the emulators Hoard tracks so two tools never write over each other.
- **Add the folder with the saves, not the one above it.** `~/Emulation/saves/retroarch` holds only links, and Hoard doesn't follow links inside a folder. Add `~/Emulation/saves/retroarch/saves` instead. What Hoard detects on its own already points at the right place.
- **Close the emulator before switching devices.** Pressing the power button suspends the Deck with the emulator still running; exit the emulator cleanly so Hoard captures the end-of-session snapshot.
- **Keep memory card settings aligned.** Use the same card mode on PC and Deck (for example, folder cards in [PCSX2](/guides/pcsx2-cloud-saves), GCI folders in [Dolphin](/guides/dolphin-cloud-saves), or per-game cards in [DuckStation](/guides/duckstation-cloud-saves)).
- **microSD cards:** if EmuDeck is on an SD card that isn't inserted, Hoard waits safely instead of writing into an empty path.

## Hoard One, or your own server

Hoard is free and open source (AGPL-3.0). Use **Hoard One** (hosted in the EU, free with 2 GB and 3 devices) or run `hoard-server` on your own PC, NAS or Raspberry Pi with no account with us, no telemetry to us and no quota from us. See [how to self-host Hoard](/guides/self-host-hoard) or the full [Steam Deck and PC sync guide](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Frequently asked questions

### Does Hoard work with EmuDeck on a microSD card?

Yes. If EmuDeck stores `Emulation/saves` on your microSD card, point Hoard at the emulator save folders on the card once. If the card is removed, Hoard skips syncing that folder until the card is back.

### Does Hoard have a Decky Loader plugin for Game Mode?

Yes. The sync service already works in Game Mode without a plugin, and [Hoard's Decky plugin](/download#decky) adds your list of games with the state of each: back up, restore any version, pause, find new ones, and get a notification on every upload, restore or error.

### Can I sync EmuDeck saves with a Windows PC running standalone emulators?

Yes. Hoard matches the same emulator across Steam Deck (EmuDeck/Flatpak) and Windows (`Documents`, `%APPDATA%` or `%LOCALAPPDATA%`), even though the folder paths look completely different.

### Should I keep EmuDeck CloudSync turned on alongside Hoard?

No. Pick one sync tool per emulator folder so two tools never race to overwrite the same save files.

### Does Hoard sync save states from EmuDeck?

Hoard syncs real save files and memory cards by default because save states break across emulator versions. For RetroArch, Hoard includes a separate RetroArch States preset, and for other emulators you can add the states folder manually if both devices run the same version.
