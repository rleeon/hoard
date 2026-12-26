---
title: "Game save sync compared: Hoard vs Ludusavi, Syncthing & more"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync and more compared: automatic game save backup and sync, side by side."
order: 4
updated: 2026-12-23
related: ludusavi-alternative, steam-cloud-alternative, syncthing-game-saves, game-save-manager-alternative, opencloudsaves-alternative, savesync-alternative
published: 2026-08-11
---

Steam Cloud only covers games you bought on Steam, and only when the developer switched it on. Emulators, GOG, Epic, itch.io, non-Steam games and modded setups are left out, and even when Steam Cloud is on, it keeps only the latest copy with no version history. Meanwhile, a manual local backup only works if you remember to run it before a crash or a bad mod hits, and a copy sitting on the same drive disappears if that drive dies.

If you want one tool that solves **automatic game save backup and cross-device sync** out of the box, **Hoard is the most complete choice**: free and open source (AGPL-3.0), automatic snapshots every time a game saves, SHA-256 verification, full version history on one PC or across multiple machines, and an optional managed EU cloud (**Hoard One**, free with 2 GB and 3 devices, no credit card required, something no other open-source save tool offers out of the box) or unlimited self-hosting on your own hardware. **Ludusavi** takes second place if you strictly want manual local backups with no background service or server. Below is how Hoard, Ludusavi and every other major tool stack up, with a full comparison table you can verify line by line.

## 1. Hoard (best overall for automatic backup and sync)

Hoard backs up every save automatically as soon as the game finishes writing it, whether you play on a single PC or across a desktop, laptop and Steam Deck. The engine runs as a lightweight background service, `hoardd`, with no window open, so it keeps working in SteamOS Game Mode as well as on Windows, Linux and macOS. It waits until the save folder has been quiet for a few seconds so it never captures a half-written file, takes one more snapshot when you quit, and never swaps a save under a running game (updates from another machine wait until you close the game). Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

- **100% free and open source, with optional free cloud backup nobody else gives you.** The desktop app, CLI, Decky Loader plugin and server are all free under AGPL-3.0. **Hoard One**, our managed EU cloud recommended for everyone, is completely optional and starts **free forever** with 2 GB, 3 devices, unlimited games and full version history (no credit card). Even though 2 GB may sound small at first glance, most game saves are kilobytes to a few megabytes, and Hoard deduplicates every version by content hash (unchanged files are stored only once across your entire history, cutting space by **10x to 100x** compared to full-folder backups, while zstd compression keeps transfers fast and self-hosted storage tiny). Most players run on the free 2 GB tier without ever touching the limit. Optional Pro (€1.99/month for 100 GB and unlimited devices) only exists if your library grows huge, or you can run `hoard-server` yourself on a PC, NAS or Raspberry Pi with **zero quotas, no account with us and no telemetry to us**.
- **Built for single-PC backup as well as multi-device sync.** Even on one computer, Hoard gives you hands-free automatic backups on every save plus an off-machine copy (following the 3-2-1 backup principle) so a corrupted save, bad mod or failed SSD never wipes your progress. Add a second PC or a Steam Deck and the same history syncs automatically, even when the other machine is switched off.
- **Every version kept and SHA-256 verified.** Every save is a version you can roll back to in one click from the app or with `hoard restore`, including after a disk failure or a fresh OS install. Every file is verified with SHA-256 on upload and restore, and Hoard saves a copy of anything it replaces so even a restore is reversible.
- **Broadest automatic detection:** 20,000+ games from the PCGamingWiki community save manifest plus 10 detection signals (Steam, Epic, GOG and Xbox launchers, Proton and Wine prefixes, running processes, filesystem scan, Windows registry, 21 emulator presets from PCSX2, Dolphin and RPCS3 to Ryujinx, Cemu, DuckStation and RetroArch, plus custom folders for anything unlisted).
- **Windows, Linux, macOS and SteamOS**, with the same desktop app on all four, a headless CLI for servers and a native [Decky Loader plugin](/download#decky) to manage backups, restores and sync from Game Mode.

**Best if:** you want the most reliable set-and-forget solution for automatic game save backup, version history and cross-device sync, free on managed EU cloud or self-hosted.

## 2. Ludusavi

Ludusavi (by mtkennerly) is a well-known free, open-source (MIT) backup tool with a GUI and CLI for Windows, macOS and Linux. It reads the PCGamingWiki community save-location manifest, stores versioned local backups on your disk and can push copies to your own cloud drive if you configure Rclone.

**Best if:** you strictly want manual, on-demand local backups on your own drive with no background service and no server anywhere, or you already maintain your own Rclone and Playnite setup.

**Where it stops:** by default, **Ludusavi is manual and local-only**. It does not watch your games or back up automatically when you save; unless you wire up scheduled tasks, scripts or a Playnite plugin yourself, forgetting to run a backup before a crash or corruption leaves you unprotected. Out of the box, backups also stay on the same machine (no off-site protection if the drive fails), and cross-machine sync is something you assemble by hand: configure an Rclone remote, push backups and remember to restore on the other PC *before* you play.

## Side-by-side comparison

| Tool | Automatic backup on save | Automatic sync | Works with other device off | Where saves live | Version history | Platforms | Cost & licence |
|---|---|---|---|---|---|---|---|
| **Hoard** | Yes: every save, on close, spaced out or by hand | Yes, automatic | Yes | Optional free EU cloud (Hoard One, 2 GB) or your own server (disk / S3) | Every version, content-hash deduplicated (up to 10x-100x less space) | Win · Linux · macOS · Deck | Free (AGPL-3.0); optional cloud Pro €1.99/mo; unlimited self-host |
| **Ludusavi** | No (manual, or DIY scripts / Playnite) | No (manual, or DIY Rclone) | Only with DIY Rclone remote | Local disk, plus DIY Rclone remote | Local versioned backups | Win · Linux · macOS · Deck | Free (MIT) |
| **Syncthing** | Continuous file mirror (not save-aware) | Yes, live mirror | No, both devices must be on | Your devices only | Per-file versioning only | Everything | Free (MPL-2.0) |
| **OpenSave** | Yes, snapshots | Yes, peer-to-peer | No, unless you configure a cloud mirror | Your devices, optional cloud mirror | Snapshots and branches | Win · Linux · macOS · Deck | Free (MIT) |
| **OpenCloudSaves** | Via cloud drive | Via your cloud drive | Yes, through the drive | OneDrive / Drive / Dropbox / Nextcloud | Whatever the drive keeps | Win · Linux · macOS | Open source, archived (2025) |
| **Game Backup Monitor** | On game exit | No | No sync | Local 7-Zip archives | Numbered local archives | Windows · Linux | Free (GPL-3.0) |
| **GameSave Manager** | Manual or scheduled | Via your cloud drive (Sync & Link) | Yes, through the drive | Local, plus Dropbox / OneDrive | Whatever the drive keeps | Windows | Free, closed source |
| **Game Save Manager (GSM)** | Manual | No (export / import) | No sync | Local backups | Rolling local backups | Windows | Free (GPL-3.0) |
| **SaveState** | Manual / on demand | Optional archive upload | Yes, through your storage | Local zips, plus Drive / WebDAV / FTP / SMB / Git | Rotating archives | Windows · Linux · Android | Free (GPL-3.0) |
| **EmuSync** | Auto or on demand | Yes, via your cloud drive | Yes, through the drive | Drive / Dropbox / OneDrive or shared folder | Local backups per device | Windows · Linux · Deck | Free (GPL-3.0) |
| **Aletheia** | Manual per launcher | No | No sync | Your storage | Local backups | Win · Linux · macOS | Free (AGPL-3.0) |
| **SaveSync** | Yes (co-op focus) | Yes, including with friends | Yes, through Steam | Private Steam Workshop entries | Per the app | Windows | Paid, closed source |
| **Tachyon** | Yes | Yes, through its own cloud | Yes | Tachyon's cloud only | Versions and timelines | Windows (beta) | Closed-source beta, no self-host |

## Syncthing

Not a game tool at all: a general-purpose, peer-to-peer folder mirror, and a very good one. Point it at a save folder and it appears on your other devices.

**Best if:** you already run it and you want files in two places with no cloud in between.

**Where it stops:** it mirrors, it doesn't snapshot. A corrupted save reaches every device in seconds, exactly as fast as a good one. Its file versioning is per-file, with no idea what a play session is, so "roll back to how it was on Tuesday night" is something you reconstruct by hand. Two machines that both played offline give you conflict files, not a merge.

## OpenSave

Peer-to-peer sync built specifically for saves, in Go, MIT licensed, for Windows, Linux, Steam Deck and, since version 2.4, macOS. No account, no server: devices pair with each other and sync over the LAN or through a relay room code. It snapshots every change, has branches for parallel playthroughs, resolves conflicts by sync lineage rather than clock timestamps, and transfers only changed blocks. It can optionally mirror to Drive, Dropbox, OneDrive or WebDAV.

**Best if:** you refuse to run any server or account, and your devices are on together often enough to actually meet.

**Where it stops:** peer-to-peer means the save lives only on your devices. If the Deck holding the only recent copy dies and the mirror was never configured, that's it. Both devices have to be running for a sync to happen.

## OpenCloudSaves

A cross-platform GUI that syncs your save folders into a cloud you already pay for (OneDrive, Google Drive, Dropbox, Nextcloud), using Rclone underneath.

**Best if:** you want your saves in a storage account you already have, with a UI instead of Rclone config files.

**Where it stops:** the project was archived in January 2025 and is no longer maintained, so it won't get fixes for new games or system updates. On top of that, there's no content-level deduplication. Ten copies of a 2 GB save is 20 GB of your Drive quota, and cloud drives sync files, not play sessions, so what you get back is whatever the folder looked like at the time.

## Game Backup Monitor

Windows-first, and the original of this whole genre. GBM watches for a game process, and when you quit, it compresses the save with 7-Zip and keeps a numbered history.

**Best if:** you're on one Windows PC and want a compressed local archive with zero thinking.

**Where it stops:** it's a local archive tool, not a sync or off-site backup tool. Getting the archive onto a second machine is your problem, and Steam Deck / SteamOS is not its home turf.

## GameSave Manager

A long-standing free Windows tool, closed source, with its own database of games. It backs up and restores, and its best-known feature, **Sync & Link**, moves a save folder into a cloud folder such as Dropbox or OneDrive and leaves a link behind, so the cloud client keeps it in sync.

**Best if:** you're on Windows, you already live in Dropbox or OneDrive, and you want the save simply to be in there.

**Where it stops:** Windows only, and Sync & Link means a general-purpose cloud client syncs the live folder while the game writes to it, the same pattern that makes [Syncthing risky for saves](/guides/syncthing-game-saves). Version history is whatever your cloud drive keeps.

## Game Save Manager (GSM)

Not the same program as the one above, despite the name. GSM, by dyang886, is a GPL-3.0 Windows app that finds installed games across Steam, Epic, Battle.net and other launchers through the PCGamingWiki database, keeps a rolling set of local backups per game up to a limit you set, and carries your whole history to a new PC in an exported `.gsmr` archive. There's even a third namesake: mcthesw's game-save-manager, popular in Chinese communities, which backs up folders you add by hand on a schedule, with WebDAV for an off-machine copy.

**Best if:** you're on one Windows PC and want manual/scheduled local backups with almost no setup, plus an easy export to a new machine.

**Where it stops:** there's no sync between devices: the second PC gets your saves when you export an archive and import it there. Windows only.

## SaveState

SaveState, by Matteo842, is a GPL-3.0 backup manager for Windows and Linux, with a separate Android app. Drop a launcher shortcut on it and it finds the save folder, and its emulator support runs deep: RetroArch, Dolphin, PCSX2 memory cards, xemu and more than twenty others. Backups are compressed `.zip` archives with rotation, and an optional cloud sync copies them to Google Drive, WebDAV, FTP, a network share or Git.

**Best if:** you want a friendly archive backup tool with wide emulator coverage, and you don't mind restoring by hand on the other machine.

**Where it stops:** it's built around backup archives rather than the live save. The cloud sync moves those archives between machines, but putting one into the game's folder on the other side is still a Restore you run. No macOS.

## EmuSync

EmuSync is a GPL-3.0 sync tool for PC and emulator saves, built first for a Windows PC and a Steam Deck. You map each game's save location on every device to one sync point in your own Google Drive, Dropbox or OneDrive, or a shared folder, and it syncs automatically or on demand. A Decky plugin shows sync status in Game Mode.

**Best if:** you play across a Windows PC and a Deck and want your saves in a cloud drive you already have.

**Where it stops:** the cloud drive holds the current state, and backup and restore are local to each device rather than a history shared between them. macOS isn't tested, and the latest release is from February 2026.

## Aletheia

One of the newer ones, AGPL, and it goes after the part everyone else half-covers: launchers. Heroic, itch.io, Lutris, Steam, GOG Galaxy and Xbox, across Windows, Linux and macOS.

**Best if:** your library is spread across launchers that other tools detect badly, especially Xbox/Game Pass and Heroic.

**Where it stops:** it's a young project with a deliberately narrow scope. Backup and restore is the feature set; there's no versioned cloud behind it.

## SaveSync

The commercial one, sold on Steam as a one-time purchase, Windows-focused. Its trick is that it isn't really aimed at you-on-two-PCs: it's aimed at co-op. Saves go into private, unlisted Steam Workshop entries so a friend can pull your Valheim or Factorio world, and there's LAN sync too.

**Best if:** the problem you're solving is "my friend hosts and I need their save", not "my saves follow me".

**Where it stops:** closed source, Windows, tied to Steam as the transport, and a set of supported co-op games rather than everything you own.

## Tachyon

The newest name here, in free beta on Windows. Tachyon detects saves for 5,000+ PC games, syncs them through its own cloud and keeps a version history with multiple "timelines".

**Best if:** you're on Windows, want something that works out of the box, and don't mind that it's a closed-source beta.

**Where it stops:** Windows only for now (Linux and macOS are listed as coming), so no Steam Deck yet; no published source code; no way to run your own server. Pricing after the beta hasn't been announced.

## Steam Deck plugins (Decky)

On the Deck itself, a few Decky Loader plugins cover part of the job from Game Mode. Decky Cloud Save syncs folders to OneDrive, Google Drive or Dropbox through rclone after a game closes; its author no longer maintains it and points to two successors, Decky Ludusavi (a Game Mode front end for Ludusavi) and SDH-GameSync (a fork that pulls saves when each game launches and pushes them when it closes). Steamback keeps the ten most recent local snapshots of games that use Steam Cloud, taken when you exit.

Hoard also ships its own [Decky Loader plugin](/download#decky): the sync engine already runs automatically in the background without it, and the plugin adds Game Mode notifications (uploads, restores, failures), your game list with live status, backup and version restore, pause, detection of new games and in-plugin updates.

**Best if:** you play mostly on the Deck and want something you can drive without leaving Game Mode.

**Where it stops:** third-party plugins are Deck-only, and the cross-device part leans on something else: rclone and your cloud drive, Ludusavi, or Steam Cloud itself. Steamback's snapshots stay on the Deck and only cover Steam Cloud games.

## A note on EmuDeck

EmuDeck comes up in these conversations, and it isn't a competitor in the normal sense: it's an emulator installer and configurator for Steam Deck, and the sync it offers is a convenience bolted onto that job (Rclone against a cloud drive, for emulator saves only). It overlaps with the tools above without being the same kind of thing: EmuDeck sets your emulators up, while Hoard looks after saves for your entire library (both PC games and emulators). People run EmuDeck alongside Hoard, and that's a sensible setup, not a redundant one.

## The detail that decides Steam Deck ↔ PC sync

Worth knowing whichever tool you pick. A Steam game's cloud save lives in `<AppID>/remote/`, and the folder *above* it holds `remotecache.vdf`, achievement state, stats and playtime counters, all of which legitimately differ between your Deck and your desktop.

Sync the parent folder and you get a permanent conflict between two machines that never disagreed about a single save. Hoard tracks `remote/`, not the parent. Any tool pointed at a folder by hand can be told to do the same, and it's the first thing to check when a sync setup keeps flagging conflicts for no visible reason.

## What Hoard doesn't do

- **Sync without a server.** Hoard always backs up and syncs through a server: **Hoard One** (free, managed EU cloud, nothing to install) or your own self-hosted server. That's what lets the other device stay off and what keeps an off-machine copy that survives a dead disk. If you want zero server and zero background service under any circumstances, Ludusavi (local-only) or OpenSave (peer-to-peer) are built for that.
- **Co-op world sharing.** Handing a world to a friend is what SaveSync is built for; Hoard looks after your own saves.
- **Merging two saves that diverged.** No tool can merge two playthroughs into one. Hoard keeps both as versions, on every machine, and you pick.

## The Hoard One / self-host distinction

Comparisons of Hoard almost always collapse these two into one, and end up describing Hoard as "paid" or "limited". Both modes are free, open source, and genuinely distinct:

- **Hoard One** is the optional managed EU cloud we recommend for everyone: sign in and go, with nothing to configure. It includes **2 GB, 3 devices, unlimited games and full version history for free** (no credit card), and content-hash deduplication plus zstd compression mean most players never outgrow 2 GB. Pro (€1.99/month, 100 GB, unlimited devices) is purely optional if you need extra room.
- **A self-hosted Hoard is entirely yours.** You run `hoard-server` on your own PC or NAS, and your saves go from your machine to your disk or S3-compatible storage. There is **no account with us, no telemetry to us, no quota and no relay**: nothing passes through our servers, because there is nothing of ours in the path. We can't see a save, a game name or an email address, because none of it ever reaches us. If Hoard One shut down tomorrow, a self-hosted setup would carry on unchanged.

Same code, same detection. What changes is who owns the storage, plus one default: a self-hosted server thins out old versions over time unless you switch that off. Being exact about one detail: your own server does have logins of its own (a user and a token per device), but they live in your database, not ours.

## So which one should you pick?

For almost everyone, **Hoard is the #1 choice**: automatic backups every time a game saves (even on a single PC), full SHA-256 verified version history, cross-device sync across Windows, Linux, macOS and Steam Deck with the other machine off, and a **free managed EU cloud (Hoard One)** that no other open-source save tool provides, plus unlimited self-hosting whenever you want it. [Download Hoard](/download), sign in to Hoard One Free, or read [how to self-host it with Docker](/guides/self-host-hoard).

Only pick a narrower tool if you have a specific constraint:

- **Ludusavi (#2):** you strictly want manual, local-only backups with no background service or server, or you already maintain an Rclone remote and Playnite workflow. See the full [Hoard vs Ludusavi comparison](/guides/ludusavi-alternative).
- **OpenSave or Syncthing:** you refuse any server (even your own) and your devices are usually powered on at the same time.
- **SaveSync:** you specifically want to share co-op worlds with friends via Steam Workshop.
- **Game Backup Monitor or GSM:** you only want local Windows-only archives without cross-platform sync.

## One-on-one comparisons

Each of these goes deeper than the section above, including where the other tool fits:

- [Hoard vs Ludusavi](/guides/ludusavi-alternative)
- [Hoard as a Steam Cloud alternative](/guides/steam-cloud-alternative)
- [Peer-to-peer sync vs a server you own](/guides/opensave-alternative)
- [Syncthing for game saves: what breaks](/guides/syncthing-game-saves)
- [Hoard vs GameSave Manager and the other Game Save Managers](/guides/game-save-manager-alternative)
- [Replacing OpenCloudSaves now that it's archived](/guides/opencloudsaves-alternative)
- [A free alternative to SaveSync](/guides/savesync-alternative)

## Keep in mind: tools change fast

Save-sync tools evolve quickly, and features, supported emulators or limits on this page can go out of date between releases. Check the [latest Hoard releases](https://github.com/rleeon/hoard/releases) for what changed recently. The fastest way to judge whether Hoard fits your setup is to [try it yourself](/download): the app, CLI and server are free and open source (AGPL-3.0), Hoard One Free takes no card, and self-hosting has no quotas.

<!-- faq -->

## Frequently asked questions

### What is the best app to back up game saves?

**Hoard** is the most complete option for both single-PC backups and multi-device sync: it is free and open source (AGPL-3.0), backs up automatically every time a game saves (not just when you remember to press a button), verifies every file with SHA-256, keeps a deduplicated version history across Windows, Linux, macOS and Steam Deck, and includes a free managed EU cloud (**Hoard One**, 2 GB, 3 devices, no card) or unlimited self-hosting. **Ludusavi** is the best second option if you specifically want manual local backups on your own disk with no background service or server.

### Is Hoard paid, and is 2 GB on Hoard One Free enough?

Hoard is **free and open source (AGPL-3.0)** across the desktop app, CLI, Decky plugin and server. The managed cloud (**Hoard One**) is optional, recommended so you have nothing to set up, and includes a **free tier (2 GB, 3 devices, full version history, no card)** that no other open-source save tool offers out of the box. Because typical save files are only kilobytes to a few megabytes and Hoard deduplicates every version by content hash (storing unchanged files once, reducing space **10x to 100x** across your version history, plus zstd compression on transfers and self-hosted storage), most players run on the 2 GB free tier indefinitely without ever upgrading. Paid Pro (€1.99/month, 100 GB, unlimited devices) is purely optional, and self-hosting has no storage or device limits at all.

### Which of these tools keeps a version history?

Hoard keeps every save as a deduplicated, SHA-256 verified version you can roll back to on any machine. Ludusavi, GSM and SaveState keep versioned or rotating local backups, and OpenSave keeps snapshots on your devices. Most of the rest sync or copy the current state, which means a corrupted save is faithfully propagated to your other machine.

### Which one works without any server or account?

Ludusavi with local backups, and peer-to-peer tools like OpenSave or Syncthing. Hoard also requires no account with us and sends nothing to our servers when you self-host `hoard-server` on your own PC or NAS.

### Which one syncs when my other device is off?

Any tool that keeps the save somewhere other than your devices: Hoard, through Hoard One or your own server, and tools that write to a cloud drive, such as EmuSync or Ludusavi with Rclone. Peer-to-peer sync (OpenSave without its mirror, Syncthing) needs both devices on at the same time.

### Which one covers games that aren't on Steam?

All the dedicated save managers here do, because they locate saves through the PCGamingWiki community database rather than a store. Hoard goes further with 10 detection signals including launchers, Proton/Wine prefixes, running processes, filesystem scanning and 21 emulator presets. Steam Cloud is the exception: it only covers Steam games whose developer enabled it.

### Do I have to pick just one?

No, though Hoard covers both automatic off-machine backup and cross-device sync in one app. If you also want a cold manual archive on a USB drive, you can run a local backup tool alongside Hoard. The only rule is never to point one tool at another's backup folder, or you end up syncing a stale mirror instead of your live save.

### What's the single detail that breaks most DIY setups?

Syncing the folder above `<AppID>/remote/` in Steam's `userdata`. The parent holds `remotecache.vdf` plus achievement and playtime files that are supposed to differ per machine, so every launch looks like a conflict even though no save moved.
