---
title: "DuckStation cloud saves: sync PS1 saves (PC & Deck)"
description: "DuckStation has no built-in cloud saves. Sync PS1 memory cards automatically between PC and Steam Deck with version history: paths, card types and traps."
order: 16.5
published: 2026-11-30
updated: 2026-12-28
related: back-up-emulator-saves, pcsx2-cloud-saves, dolphin-cloud-saves, emudeck-cloud-saves, sync-saves-steam-deck-pc
---

DuckStation doesn't sync saves on its own: your PS1 memory cards stay in a local folder on whichever machine you played on. [Hoard](/download) adds automatic cloud sync and version history on top. Every time DuckStation writes to a card, it backs up your `memcards` folder, brings the latest cards down on your other PCs and your Steam Deck, and keeps every earlier version so a bad save or wrong slot never ruins a run.

## Where DuckStation keeps your saves

DuckStation stores PlayStation 1 memory cards (`.mcd` files) inside a `memcards` folder:

- **Windows:** `%LOCALAPPDATA%\DuckStation\memcards`. Older installs use `Documents\DuckStation\memcards`, and portable builds keep `memcards` next to the executable.
- **Linux:** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak):** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (some older builds use `config/duckstation/memcards`). With EmuDeck, `~/Emulation/saves/duckstation` links to it.
- **macOS:** `~/Library/Application Support/DuckStation/memcards`.

Open **Settings → Folders** inside DuckStation to confirm which directory your install actually uses. Hoard detects the Windows, Linux and Steam Deck Flatpak folders automatically; on macOS or a portable install, point it at `memcards` once.

## Per-game memory cards vs shared cards

Under **Settings → Memory Cards**, DuckStation lets you choose how Slot 1 works:

- **Separate Card Per Game (Title) (recommended):** creates one `.mcd` file per game serial, such as `SLUS-00707_1.mcd`. Only the game you played changes on disk, so sync uploads stay tiny and your history clearly shows which title changed.
- **Shared Card:** puts every game on one `shared_card_1.mcd` (128 KB). Saving in any game rewrites the shared file.

Whichever mode you pick, **use the same setting on every machine**. If your desktop uses Separate Card Per Game and your Steam Deck uses a Shared Card, each device looks at a different filename and shows an empty card.

## How syncing works day to day

Play on your PC and save at a save point. Once `memcards` goes quiet, Hoard uploads the changed `.mcd` files, compressed and checked with SHA-256. Next time you pick up your Steam Deck online, Hoard downloads the newer cards into the Deck's folder before you launch. Neither machine needs to be turned on at the same time. Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

If you use Decky Loader on the Deck, [Hoard's Decky plugin](/download#decky) lets you back up, restore any version or pause it without leaving Game Mode, and tells you when a save goes up or comes down.

## Traps worth knowing

- **Close DuckStation, not only the game.** The last write can happen on the way out, and Hoard never swaps a card while the emulator is still open. Suspending a Steam Deck leaves the process open, so close DuckStation before switching machines.
- **Match disc regions.** NTSC-U (`SLUS`/`SCUS`), PAL (`SLES`/`SCES`) and NTSC-J (`SLPS`/`SCPS`) images use different game serials and will not load each other's per-game cards.
- **Save states break across versions.** Files in `savestates/` are tied to a specific DuckStation build. Hoard syncs real memory cards by default; if you want states too, add `savestates/` manually and keep DuckStation on the same version on every device.

## Set it up

1. [Install Hoard](/download) on your PC and Steam Deck and sign in to Hoard One Free (2 GB, 3 devices, no card required), or point it at [your own server](/guides/self-host-hoard).
2. Open the **Collection** and check that DuckStation is there. If it isn't, or your install is portable, add it in **Settings → Detection → Watch manually**, under **Emulator**, and point it at your `memcards` folder.
3. Verify both machines use the same Memory Card mode in DuckStation.
4. Play, save in-game and close DuckStation. The first version appears in your history automatically.

## Hoard One, or your own server

Hoard is free and open source (AGPL-3.0). **Hoard One** is our managed EU server, free with 2 GB and 3 devices. If you prefer keeping everything at home, run `hoard-server` on a PC, NAS or Raspberry Pi: no account with us, no telemetry to us and no quota from us. See [how to self-host Hoard](/guides/self-host-hoard) or [back up and sync emulator saves](/guides/back-up-emulator-saves).

<!-- faq -->

## Frequently asked questions

### Does DuckStation have built-in cloud saves?

No. DuckStation writes PS1 memory cards to a local `memcards` folder and does not sync across devices. Hoard watches that folder and syncs it automatically with full version history.

### Can I sync DuckStation saves between Windows and Steam Deck?

Yes. Hoard detects DuckStation on Windows (`%LOCALAPPDATA%` and `Documents`) and inside the Steam Deck Flatpak or EmuDeck paths, matching them into one versioned history.

### Should I use Separate Card Per Game or a Shared Card for syncing?

Separate Card Per Game (Title) is the best choice: each game gets its own `.mcd` file, so versions stay isolated per title. Just make sure every device uses the same setting.

### Does Hoard sync DuckStation save states?

Not by default, because DuckStation save states can break after an emulator update. If you want them synced, add the `savestates` folder manually and keep the same DuckStation version across machines.

### Does Hoard work with DuckStation on Android?

Not today. Hoard currently runs on Windows, macOS, Linux and Steam Deck.
