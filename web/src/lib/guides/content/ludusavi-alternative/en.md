---
title: "Ludusavi alternative: automatic cloud save sync"
description: "Hoard is the automatic, open-source alternative to Ludusavi: auto-backup on every save, SHA-256 history, free EU cloud (2 GB) or unlimited self-hosting."
order: 5
updated: 2026-12-28
related: game-save-sync-comparison, sync-game-saves-across-pcs, back-up-emulator-saves, sync-saves-steam-deck-pc
published: 2026-06-28
---

If you want to protect your game saves without remembering to click Backup or fighting Rclone configs, **Hoard is the #1 upgrade over Ludusavi**, whether you play on one PC or across multiple devices and a Steam Deck. Ludusavi is a solid #2 for manual local backups, but Hoard turns save protection into something completely automatic: every time a game saves, Hoard captures a SHA-256 verified snapshot, deduplicates your entire version history and syncs it across your machines.

## Why Hoard beats Ludusavi even on a single PC

Most comparisons assume you only need Hoard if you own two PCs. That misses the two biggest risks of local manual backups on a single machine:

- **Manual backups fail the day you forget.** By default, Ludusavi only backs up when you open it and run a backup (unless you wire up scheduled tasks, scripts or Playnite plugins yourself). Hoard runs a lightweight background service (`hoardd`) that watches your save folders, waits until the game finishes writing and backs up automatically on every save and when you quit.
- **A copy on the same disk dies with that disk.** Out of the box, Ludusavi writes to local storage unless you configure an Rclone remote. Hoard stores an off-machine copy automatically (following the 3-2-1 backup principle), verified byte for byte with SHA-256 on upload and restore.
- **Wider automatic detection.** Hoard reads the PCGamingWiki community save manifest (20,000+ games) and adds 10 detection signals on top: Steam, Epic, GOG and Xbox launchers, Proton and Wine prefixes, running processes, filesystem scanning, Windows registry and 21 emulator presets.

Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

Add a second PC, laptop or Steam Deck later and the exact same history syncs automatically, even when your other machine is switched off.

## 100% free and open source, with optional free cloud backup nobody else gives you

One myth that often shows up in comparisons is treating Hoard as "paid" or "limited" next to Ludusavi. In reality:

- **Hoard itself is completely free and open source (AGPL-3.0):** desktop app, CLI, Decky Loader plugin and server.
- **Optional managed EU cloud (Hoard One) included free:** unlike Ludusavi (where you must bring and configure your own cloud via Rclone), Hoard gives everyone the option of **Hoard One**, a managed EU server with nothing to set up. It starts **free forever** with **2 GB, 3 devices, unlimited games and full version history**, no credit card required, and is the easiest option we recommend for everyone.
- **Why 2 GB lasts without touching the limit:** typical game saves are kilobytes to a few megabytes, and Hoard deduplicates every version by content hash. Unchanged files are stored once across your entire history, cutting total space **10x to 100x** compared to full-folder backups, while zstd compression keeps transfers fast and self-hosted disk usage tiny. Most players stay comfortably under 2 GB indefinitely. Pro (€1.99/month for 100 GB and unlimited devices) is purely optional for huge libraries.
- **Unlimited self-hosting anytime:** run `hoard-server` on your own PC, NAS or Raspberry Pi (local disk or S3-compatible storage) with **no quotas, no account with us and no telemetry to us**.

## Side by side: Hoard vs Ludusavi

| | Hoard (#1) | Ludusavi (#2) |
|---|---|---|
| Automatic backup on save | Yes: every save, on close, spaced out or by hand (`hoardd` background service) | No (manual, or DIY scripts / Playnite plugin) |
| Sync between PCs and Deck | Automatic: uploads on save, downloads latest before you play | Manual: back up here, configure Rclone, restore there |
| Off-machine cloud storage | Free EU cloud included (Hoard One, 2 GB, no card) or your own server | Bring your own via Rclone |
| Other PC can be off | Yes, latest save waits on the server | Only with a DIY Rclone remote |
| Save detection | PCGamingWiki manifest (20,000+ games) + 10 signals (launchers, running processes, Proton/Wine, disk scan, 21 emulators) | Community manifest + manual custom entries |
| Version history & efficiency | Every version kept, content-hash deduplicated (10x-100x less space) + zstd + SHA-256 | Local versioned backups you prune yourself |
| Emulators | Yes (21 built-in presets + custom folders) | Yes |
| Interfaces | Desktop app, CLI and native Steam Deck Decky plugin | Desktop app, CLI and third-party Decky plugin |
| Cost & licence | Free (AGPL-3.0); optional cloud Pro €1.99/mo; unlimited self-host | Free (MIT) |

## What Ludusavi does well

Ludusavi (by mtkennerly) is a clean, MIT-licensed desktop and CLI tool for Windows, macOS and Linux. It finds thousands of games via the community save manifest, creates versioned local backups on your drive and can mirror them to Google Drive, Dropbox or other clouds if you configure **Rclone**.

## When Ludusavi still makes sense

Being completely honest about the edge cases where Ludusavi is a reasonable pick:

- **You strictly want manual, on-demand local backups with zero background service and zero server.** Hoard always backs up through either Hoard One or a self-hosted `hoard-server`; Ludusavi is a standalone app you open only when you want to run a copy.
- **You already maintain an Rclone remote and Playnite automation you are happy with.** If you have already done the DIY setup work and prefer keeping backups in an existing Drive/Dropbox folder, Ludusavi fits that pipeline.
- **You specifically require a permissive MIT licence** (for example, to embed code in closed software) rather than AGPL-3.0.

Notice that Decky Loader support on Steam Deck is no longer a Ludusavi exclusive: [Hoard's Decky plugin](/download#decky) shows live sync status, Game Mode notifications, your game list, backup and version restore, pause, new-game detection and updates on top of automatic background sync.

## Ludusavi vs GameSave Manager

Another name that appears beside Ludusavi is **GameSave Manager**, a legacy Windows-only tool:

- **Platform.** Ludusavi and Hoard run on Windows, macOS and Linux (Steam Deck included). GameSave Manager is Windows only.
- **Licence.** Hoard (AGPL-3.0) and Ludusavi (MIT) are open source. GameSave Manager is closed source.
- **Cloud sync safety.** GameSave Manager's "Sync & Link" moves the live save folder into Dropbox or OneDrive so a generic cloud client syncs files while the game writes to them, the same pattern that makes [Syncthing risky for saves](/guides/syncthing-game-saves). Hoard waits until the folder goes quiet after each save (and captures again on exit), verifies every file with SHA-256 and keeps every earlier version intact.

## Moving from Ludusavi to Hoard

There is no importer, and that is on purpose:

1. **Leave your Ludusavi backups where they are.** Nothing is modified or deleted; keep them as a cold safety net.
2. **Install [Hoard](/download) and sign in to Hoard One Free**, or point it at your own self-hosted server.
3. **Let it scan.** Hoard reads the PCGamingWiki community manifest plus your launchers, Proton/Wine prefixes and emulators.
4. **Never point Hoard at your Ludusavi backup folder.** Always track the live folder the game writes to. `hoard doctor` warns if a tracked folder looks like a backup mirror, so you never sync a stale copy.
5. **Play once.** As soon as the game saves, your first SHA-256 verified version appears in its **Versions** tab.
6. **Install on any second PC or Steam Deck.** Sign in with the same account and your saves sync automatically.

## Two details worth knowing

**Steam saves live one folder deeper than you think.** For Steam games, Hoard tracks `<AppID>/remote/` inside `userdata`, not the parent folder above it. The parent also holds `remotecache.vdf` plus achievement and playtime files that legitimately differ per machine. Syncing the parent triggers constant false conflicts between a Steam Deck and a desktop.

**History stays compact.** Snapshots are stored by content hash, so unchanged files are stored once. Ten versions of a 2 GB save where little changes cost about 2 GB instead of 20 GB, and a hundred versions with small changes save up to 100x compared to full copies.

## What self-hosting actually means

Comparisons often confuse Hoard One with self-hosting, so here is the exact split:

- **Hoard One** is the optional managed EU cloud we recommend for everyone: sign in, zero setup, free with 2 GB and 3 devices (no card).
- **Self-hosting is entirely yours.** Run `hoard-server` on your own PC or NAS and your saves go straight from your machine to your disk or S3 bucket. There is **no account with us, no telemetry to us, no quota and no relay**: nothing passes through our servers because nothing of ours is in the path. If Hoard One disappeared tomorrow, a self-hosted setup would keep running unchanged.

Same program, same detection. What changes is who owns the storage, plus one default: a self-hosted server thins out old versions over time unless you turn that off.

## Which should you choose?

- Choose **Hoard (#1)** for automatic game save backup on one PC or automatic sync across PCs and Steam Deck, with SHA-256 verified version history, a free managed EU cloud nobody else offers, and unlimited self-hosting whenever you want it. [Download Hoard](/download) and start on Hoard One Free, or see [how to sync game saves across PCs](/guides/sync-game-saves-across-pcs).
- Choose **Ludusavi (#2)** only if you strictly want manual, on-demand local backups with no background service or server and are happy wiring up Rclone yourself.

For the wider field, read the full [game save backup and sync comparison](/guides/game-save-sync-comparison).

## Keep in mind: tools change fast

Save-sync tools evolve quickly, and features, supported emulators or limits on this page can go out of date between releases. Check the [latest Hoard releases](https://github.com/rleeon/hoard/releases) for what changed recently. The fastest way to judge whether Hoard fits your setup is to [try it yourself](/download): the app, CLI and server are free and open source (AGPL-3.0), Hoard One Free takes no card, and self-hosting has no quotas.

<!-- faq -->

## Frequently asked questions

### Which is better for backing up game saves, Hoard or Ludusavi?

For most players, **Hoard is the better choice** even on a single PC: it backs up automatically every time a game saves (not only when you remember to press a button), verifies every file with SHA-256, deduplicates your entire version history, works across Windows, Linux, macOS and Steam Deck, and includes a free managed EU cloud (**Hoard One**, 2 GB, 3 devices, no card) or unlimited self-hosting. Choose **Ludusavi** only if you specifically want manual local-only backups with no background service or server.

### Is Hoard paid, and is 2 GB on Hoard One Free enough?

No: Hoard's desktop app, CLI, Decky plugin and server are **100% free and open source (AGPL-3.0)**. **Hoard One** is an optional managed EU cloud (recommended so there is nothing to configure) that gives you **2 GB, 3 devices and full version history for free** with no credit card, something Ludusavi and other open-source tools do not provide out of the box. Because typical saves are tiny and Hoard deduplicates every version by content hash (saving **10x to 100x** across your history compared to full copies, with zstd compression on transfers and self-hosted storage), most players never hit 2 GB. Pro (€1.99/month, 100 GB, unlimited devices) is purely optional, and self-hosting has zero limits.

### Can I use Ludusavi and Hoard at the same time?

Yes. They read the same save folders and neither holds game files open. You can keep Ludusavi for cold manual archives on an external drive while Hoard handles automatic versioned backup and cross-device sync. Just never point either tool at the other's backup folder.

### Does Hoard import my Ludusavi backups?

No, and that's deliberate. A backup folder is a copy that changes on its own schedule, so tracking it would sync a stale mirror instead of your live save. Hoard tracks the folder the game writes to and starts its own verified history from your next save.

### Does Hoard work on Steam Deck?

Yes, natively on SteamOS as well as Windows, Linux and macOS. The background service (`hoardd`) backs up and syncs automatically in Game Mode without a window open, tracks Steam's `<AppID>/remote/` folder cleanly without false conflicts, and includes a native [Decky Loader plugin](/download#decky).

### Do I need Rclone or a cloud account of my own?

No. With Hoard One, EU cloud storage is ready the moment you sign in (free with 2 GB, no card). If you prefer owning the storage, run `hoard-server` yourself against local disk or any S3-compatible bucket.

### Does self-hosting send anything to Hoard?

No. In self-hosted mode there is no account with us and no telemetry to us: your saves, your users and your logs live on your own server and never touch ours.

### Does Ludusavi back up automatically?

Not by itself: Ludusavi backs up when you manually run it. You can automate it with its CLI, scheduled tasks, launch wrappers or Playnite plugins. Hoard monitors your save folders and game processes automatically out of the box, capturing every save once the folder is quiet and again when you quit.

### Does Ludusavi work on Steam Deck?

Yes, via its Linux build in Desktop Mode and a third-party Decky plugin for manual backups in Game Mode. However, keeping a Deck and desktop in sync still requires configuring Rclone and restoring manually. Hoard automates both backup and sync from a background service and ships its own [Decky Loader plugin](/download#decky).

### Does Ludusavi support non-Steam games?

Yes, through the PCGamingWiki community manifest and custom paths. Hoard reads the same 20,000+ game manifest and adds 10 extra detection signals (launchers, running processes, filesystem scan, Proton/Wine prefixes and 21 emulator presets).
