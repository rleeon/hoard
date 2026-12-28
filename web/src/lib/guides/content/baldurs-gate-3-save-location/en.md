---
title: "Baldur's Gate 3 save location (PC & Steam Deck)"
description: "Where Baldur's Gate 3 keeps its saves on Windows, Steam Deck and Mac, what's a save and what's mods or settings, Honour Mode, and how to back up and sync."
order: 23
updated: 2026-12-28
related: sync-game-saves-across-pcs, restore-a-game-save, steam-cloud-alternative
published: 2026-10-03
path_windows: %LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story
path_macos: ~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story
---

On Windows, Baldur's Gate 3 keeps its saves in `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`, one folder per save. That's the path Larian gives in its own support FAQ. Below are the Steam Deck and Mac paths, what sits next to the saves, Honour Mode, and how to keep it all backed up and in sync between your PC and Steam Deck.

## Where Baldur's Gate 3 keeps its saves

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (native build, the default since September 2025): `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck with Proton, and other Linux PCs:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Since Hotfix 34, in September 2025, the Steam Deck runs a native build of the game that saves outside Proton, in the first folder above. Larian only supports that build on the Steam Deck: other Linux PCs keep running the Windows version through Proton, with the saves inside the Proton prefix Steam keeps for it; `1086940` is the game's Steam app ID. Saves made before the switch stay in that prefix. With Steam Cloud on, the latest ones reach the new folder on their own; without it, copy the `Savegames` folder across once in Desktop Mode. If the game is on the microSD card, that prefix's `compatdata` folder is on the card.

## What's a save and what isn't

Each save is **a folder** inside `Story`, holding an `.lsv` file and a thumbnail. Everything else around it is something else:

- **`Mods`** (under `Baldur's Gate 3`) holds mod files.
- **`modsettings.lsx`** (under `PlayerProfiles\Public`) is the list of mods that are switched on, and their load order.
- **Settings** such as graphics and controls are config files next to the profile, not part of a save.

The one that catches people is mods. A save made with mods expects the same mods to be active when it loads. If you move a modded save to another PC, bring the mod list with it, or the game warns you about missing mods and the save may not load as expected.

## How big Baldur's Gate 3 saves get

One save on its own is small enough. The catch is that every save you keep, manual, quick or auto, is another folder in `Story`, and they pile up over a long campaign. It's common for the `Story` folder to pass 1 GB, and some reach several.

To slim it down, delete the saves you'll never load again from the game's load screen, or delete their folders from `Story` with the game closed. Keep the newest few and any you'd want to go back to before a big choice.

## Honour Mode

Honour Mode keeps a single save that the game overwrites as you play, and if your party falls, the Honour run is over (you can carry on in Custom Mode, without the Honour). Backing up that save is your call: a copy taken before a hard fight is technically a way back, and some players want exactly that after a crash or a bug, while others consider it cheating the mode. A backup tool keeps the versions either way; whether you ever restore one is between you and the dice.

## Does Baldur's Gate 3 have cloud saves?

Yes. On Steam it uses Steam Cloud, which keeps the latest saves in step between machines on the same account. It holds the current state only: if a save gets corrupted or a mod update breaks it, that's the version that syncs.

## Back it up by hand

1. Close the game completely.
2. Copy the whole `PlayerProfiles` folder from the path above (it contains `Savegames` and `modsettings.lsx`).
3. To restore, close the game and copy it back.

## Keep it backed up and in sync with Hoard

[Hoard](/download) backs up the save folder every time the game saves and again when you quit and keeps every version, so a save broken by a mod update or a bad patch is one restore away. It also keeps the folder in sync between your PCs and a Steam Deck. Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

1. Install Hoard and sign in to Hoard One, recommended for everyone, or point it at [your own server](/guides/self-host-hoard).
2. Open the **Collection**. Baldur's Gate 3 is detected from your Steam library and the community save database.
3. Play. The first version appears in the history soon after the game saves.

Each backup adds a version with every save in it. To go back, open the history and [restore an earlier version](/guides/restore-a-game-save); what's on your PC right now is backed up first, so trying an old one is never a one-way trip.

### Big save folders

Hoard treats the whole `Story` folder as one save, so the size that counts is the folder's. Every save inside it is its own file, though, and a backup only uploads the files that are new or changed: the saves already stored aren't sent or stored again, so ten versions of the folder take little more than one, not ten times as much.

On Hoard One's free tier a save can be up to 1 GB, and you can raise that to 1.5 GB in the app under **Account**, **Per-save size**. [Pro](/pricing) takes it to 10 GB per save and 100 GB in total. On your own server the limit is yours: `max_snapshot_size_mb` in its config, 4 GB in the example file. If the folder is over the limit, Hoard tells you and waits until the folder changes; nothing on your PC is touched.

<!-- faq -->

## Frequently asked questions

### Where are Baldur's Gate 3 saves on Steam Deck?

With the native build, the default since September 2025: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. If you forced Proton in the game's properties, they're inside its prefix instead: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### Can I move a modded save to another PC?

Yes, as long as the other PC has the same mods installed and switched on in the same order. Copy `modsettings.lsx` along with the save, and install the same mod files.

### Can I back up an Honour Mode save?

The save is an ordinary folder, so yes, any backup tool can copy it. Whether restoring it fits the spirit of the mode is up to you.

### Why isn't my Baldur's Gate 3 save backing up?

Usually the `Story` folder has grown past the per-save limit, 1 GB on Hoard One's free tier. Delete saves you no longer need from the game's load screen, or raise the limit to 1.5 GB under **Account**, **Per-save size**.

### Why does my save say mods are missing?

It was made with mods that aren't active now. Turn the same mods back on, in the same order, and it loads normally.
