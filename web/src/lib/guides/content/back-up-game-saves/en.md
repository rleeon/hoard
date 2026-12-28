---
title: "How to back up your game saves automatically"
description: "Back up PC game saves automatically each time the game writes one, and sync them to your other PCs and Steam Deck with full version history."
order: 1
updated: 2026-12-28
related: restore-a-game-save, sync-game-saves-across-pcs, steam-cloud-alternative, where-are-pc-game-saves-stored, recover-corrupted-game-save
published: 2026-06-16
---

Losing a save file means losing hours of progress. **Hoard** is a free, open-source (AGPL-3.0) tool that backs up your PC game saves automatically every time a game writes one, verifies every file with SHA-256, keeps a full version history so you can always roll back, and syncs every save across your PCs and Steam Deck.

## What Hoard backs up (and why automatic beats manual)

Manual local backup tools only save you if you remember to run them before a crash or a bad mod hits, and a backup on the same drive disappears if that drive dies. Hoard solves both problems automatically, even on a single PC: its background service detects the save folders of the games you play and versions every save off-machine, either on **Hoard One** (our optional managed EU cloud, recommended for everyone and **free forever** with 2 GB, 3 devices and full version history, no credit card required) or on your own self-hosted server with zero quotas.

Although 2 GB may sound small at first glance, most saves are only kilobytes to a few megabytes, and Hoard deduplicates every version by content hash (storing unchanged files once across your whole history, saving **10x to 100x** compared to full copies, with zstd compression keeping transfers fast and self-hosted storage tiny). Almost every player runs on the free 2 GB tier without ever touching the limit.

To find where each game stores its saves, Hoard reads the PCGamingWiki community save-location manifest (20,000+ games) and combines it with 10 detection signals: Steam, Epic, GOG and Xbox launchers, Proton and Wine prefixes, running processes, filesystem scanning, Windows registry and 21 emulator presets.

## Set up automatic backups

1. **Download and install Hoard** for Windows, macOS or Linux from the download page.
2. Sign in, or point the app at your self-hosted server.
3. Open the **Collection**. Hoard scans for installed games and lists the saves it finds.
4. Add the games you want to protect. Hoard locates each save folder automatically; you can add a path by hand if a game isn't detected.
5. Leave **automatic mode** on. Hoard watches the save folders and backs them up every time a game saves.

From now on every session is captured without you doing anything.

## Where PC games actually keep their saves

There is no single place, which is the whole reason a tool like this exists. In practice a save ends up in one of these:

- **Inside Steam**, at `userdata/<UserID>/<AppID>/remote/` — the folder Steam Cloud itself syncs.
- **`Documents\My Games\…`**, the closest thing Windows has to a convention.
- **`%APPDATA%`, `%LOCALAPPDATA%` or `LocalLow`** — where most Unity and Unreal games write.
- **`%USERPROFILE%\Saved Games`**, used by a smaller but stubborn set of titles.
- **The game's own install folder**, which is where a surprising number of older titles still save.
- **On Linux**, `~/.local/share` or `~/.config` for native games, and inside the Proton prefix — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — for Windows games.
- **On macOS**, `~/Library/Application Support`.

Where the game came from barely matters: GOG, Epic and itch titles land in the same handful of places, because it's the engine and the developer that decide, not the launcher.

For a few popular games there's a page with the exact paths, what's in the folder and the traps to avoid: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) and [GTA 6](/guides/gta-6-save-location) — or browse [300+ game save locations](/saves).

## What gets backed up, and what doesn't

A save folder is rarely just saves, so Hoard sorts what it finds into three piles:

- **Save data** is backed up and restored. This is your progress.
- **Files that belong to one machine** — configuration, logs, and similar — are uploaded so they're part of the backup, but never written back over another PC's copy. Your graphics settings stay yours.
- **Junk** — caches, crash dumps, temporary files — is ignored, so a backup doesn't balloon with things you'd never want back.

## When a backup happens

Hoard watches the folder and captures it **every time the game saves**, in the middle of a session too, and once more when you quit. It never grabs a file halfway: it waits until the folder has been quiet for a few seconds, and if the game still has a file open, it waits for that too. Games that save non-stop get a minimum gap between copies, so an evening of play doesn't turn into a hundred versions.

Saves coming from your other machines work the other way round: they wait until you close the game, so your progress never changes under your feet.

Each capture is a version. Snapshots are stored by content hash, so unchanged files are stored once: ten versions of a 2 GB save where little changes between sessions cost about 2 GB, not 20.

### Choose when Hoard backs up

Backing up on every save is the default, not a rule. You decide:

- **Every time the game saves:** the default. The copy goes up 5 seconds after the last write, and **Wait before backing up**, in **Settings**, lets you pick anything from 3 to 15. It goes up after 30 seconds if the game never stops writing. A game that autosaves nonstop settles at one version a minute.
- **Only when the game closes:** **Back up when the game closes**, in **Settings**, sets it for every game, and each game can choose its own. Very long sessions still get a safety copy every four hours, and if Hoard can't see the game running, it backs up as it saves.
- **Every so often:** on the game's page, the **Data saver** preset makes one backup every 10 minutes at most, and **Short session** one every 30 seconds at most.
- **Only when you ask:** with **All manual**, in **Settings**, nothing goes up or comes down on its own. You press **Back up now**, a button that works in every mode.
- **On your own schedule:** `hoard backup <save-id>` backs up one game from a terminal, so cron or the Windows Task Scheduler can run it as often as you like. `hoard saves` lists the IDs.

## And in sync on every machine

A backup already saves you from a corrupted file. If you play on more than one machine, the same backups also give you sync: install Hoard on your other PCs or a Steam Deck with the same account, and Hoard matches each game across them. When you stop playing on one, the newest save is waiting on the next. More in [syncing saves across PCs](/guides/sync-game-saves-across-pcs) and [between Steam Deck and PC](/guides/sync-saves-steam-deck-pc).

## Backing up without our servers

If you'd rather not use anyone's cloud, run `hoard-server` yourself and point the app at it. Your saves go from your PC to your disk: no account with us, no telemetry to us, and nothing passing through our servers. See [how to self-host Hoard](/guides/self-host-hoard).

## Tip: check your history

Open a game's **Versions** tab to see every backup with its date and size. From there you can restore any previous version in one click. Your saves travel encrypted, are stored in the EU, and you can export or delete them whenever you want.

Looking for how Hoard stacks up against manual backup tools? Read our [full game save backup and sync comparison](/guides/game-save-sync-comparison) or the direct [Hoard vs Ludusavi comparison](/guides/ludusavi-alternative).

<!-- faq -->

## Frequently asked questions

### Is Hoard free for backing up game saves, and is 2 GB enough?

Yes. The desktop app, CLI, Decky plugin and server are 100% free and open source (AGPL-3.0). Managed cloud backup (**Hoard One**) is optional, recommended so there is nothing to set up, and includes **2 GB, 3 devices and full version history for free** (no credit card), something no other open-source save tool provides out of the box. Because typical saves are tiny and Hoard deduplicates unchanged files across every version (saving **10x to 100x** across your history compared to full copies, with zstd compression on transfers and self-hosted disks), most players never hit 2 GB. Pro (€1.99/month, 100 GB, unlimited devices) is purely optional, and self-hosting has zero limits.

### Does Hoard back up while I'm playing?

Yes. Every time the game finishes writing a save and the folder goes quiet for a few seconds, Hoard captures it, and once more when you quit. It never uploads a half-written file, and saves from your other machines wait until you close the game. Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

### How much space do my saves need?

Less than you'd think. Versions are deduplicated by content hash, so only what actually changed between sessions takes new space — most save collections sit comfortably in a couple of gigabytes.

### What if one of my games isn't detected?

Point Hoard at the folder by hand and it will track it like any other. Detection covers thousands of titles, but a game that saves somewhere unusual, or one you installed by hand, sometimes needs the hint.

### Does it back up my mods?

Hoard tracks the save folder, so mods living elsewhere aren't part of the backup. That's deliberate: mods are large, they're re-downloadable, and a mod folder syncing between machines causes more problems than it solves.

### Does self-hosting change how backups work?

Barely. Same detection, same automatic capture. The one difference is a default: a self-hosted server thins out old versions over time, which you can switch off in its config.
