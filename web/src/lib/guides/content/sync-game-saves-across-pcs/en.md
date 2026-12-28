---
title: "How to sync game saves across multiple PCs"
description: "Play on your desktop, laptop and Steam Deck without losing progress: sync game saves between PCs automatically, with version history. Step by step."
order: 2
updated: 2026-12-28
related: steam-cloud-alternative, back-up-emulator-saves, self-host-hoard, sync-saves-steam-deck-pc, transfer-game-saves-to-new-pc, dual-boot-game-saves, rog-ally-legion-go-save-sync
published: 2026-06-16
---

If you play on more than one computer — a desktop at home and a laptop on the go — Hoard keeps your saves in sync so you always pick up where you left off.

## How sync works

Hoard backs up each save to your cloud and pulls the latest version down on your other machines. When you finish playing on one PC, the newest save is waiting on the next one.

Game saves sync between devices in one of two ways. A store's cloud (Steam Cloud, Epic, GOG) uploads the files a game declares when you quit and downloads them before you launch, but only for games whose developer turned it on, only inside that store's launcher, and only the latest copy. A sync tool works on the save folder itself, so it doesn't matter where the game came from.

Hoard is the second kind. Step by step:

1. It watches each game's save folder. When the game writes a save and the folder has been still for a few seconds, Hoard uploads the files that changed, compressed, to your server: Hoard One or your own.
2. It does it again when you quit the game.
3. Your other machines see the new version and download it before you play there. They don't need to be on at the same time: the newest save waits on the server.
4. Every upload is a version in the history, so the copy that synced is never the only one.

Prefer backups only when the game closes, every 10 minutes at most, or only when you ask? [Choose when Hoard backs up](/guides/back-up-game-saves#choose-when-hoard-backs-up).

## Set up sync

1. Install **Hoard** on every PC you play on (Windows, macOS or Linux).
2. Sign in with the **same account** on each machine, or connect them to the same self-hosted server.
3. Add the same games to your **Collection** on each PC. Hoard matches them by game, so a save backed up on one shows up on the others.
4. Keep **automatic mode** on. Hoard uploads every time the game saves and downloads the latest before you start.

## Coming from Ludusavi?

Ludusavi handles manual local backups and can push copies to a cloud drive via Rclone, but both automation and cross-device sync are DIY: you have to schedule backups, set up an Rclone remote and remember to restore on the other PC before playing.

Hoard automates the whole workflow out of the box. It combines the PCGamingWiki community manifest (20,000+ games) with 10 detection signals, uploads automatically every time a game saves and pulls the latest version before you play, with deduplicated SHA-256 history across every PC on your account. No Rclone remotes, no scripts, free EU cloud included (**Hoard One Free**, 2 GB, 3 devices, no card) and unlimited self-hosting whenever you want it. See the full [Hoard vs Ludusavi comparison](/guides/ludusavi-alternative).

## Avoiding conflicts

Hoard is conflict-aware: it compares modification times and keeps a local copy of any replaced save, so a sync never silently destroys progress. If a game is still running or a save was touched in the last few seconds, Hoard waits.

## Steam Deck and desktop

The most common two-machine setup is also the one that breaks most often when it's wired by hand, and nearly always for the same reason.

On Windows, a game's save might sit in `Documents\My Games\…` or inside Steam's `userdata`. On a Steam Deck, that same Windows game runs through Proton, so its save lives inside a compatibility prefix: `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Two very different paths, one game, one run of progress. Hoard reads the Proton prefixes as well as the native locations and matches what it finds by game, so the Deck save and the desktop save become two versions of one history instead of two unrelated folders.

The detail that decides whether any of this works: for Steam games Hoard tracks `<AppID>/remote/` inside `userdata`, **not** the folder above it. The parent also holds `remotecache.vdf` and per-machine achievement and playtime files, which are supposed to differ between your Deck and your desktop. Sync the parent and every launch looks like a conflict even though no save actually moved. That single mistake is what makes most hand-rolled Deck ↔ PC setups feel broken.

## Games Steam Cloud doesn't cover

If every game you played supported Steam Cloud, you wouldn't need any of this. In practice:

- **Games from anywhere but Steam.** GOG, Epic, itch, Battle.net, the Xbox app, and anything you installed by hand.
- **Steam games where the developer never turned it on**, or turned it on for one platform only.
- **Emulators.** RetroArch, Dolphin, PCSX2, RPCS3 and the rest save where they like, and Steam knows nothing about it.
- **Games that write outside the folder Steam watches**, which is more of them than you'd expect.

Hoard doesn't care who published a game or where it came from. It tracks the folder that changes when you play.

## When two PCs edit the same save

Play on the laptop without letting the desktop finish syncing and you get the classic problem: two saves, both newer than the last common version.

Hoard never overwrites blind. It compares modification times, keeps a local copy of whatever it replaces, and holds off while a game is running or the save was touched in the last few seconds — a save file being written is not a save you want to upload halfway. Every earlier version stays in the cloud history, so picking the wrong one costs you two clicks, not a weekend.

The honest limit: **Hoard does not merge two divergent saves.** No tool can — a save file is opaque, and there is no correct way to blend two different afternoons of play. What you get instead is every version, on every machine, and the ability to choose.

## Do settings sync across PCs?

Saves do. Settings, by default, don't, and that's on purpose. The Steam Deck shows why: it runs at 1280×800 on a handheld GPU, while your desktop may run at 4K on something far bigger. Copy the desktop's `graphics.ini` onto the Deck and the game starts at a resolution the screen can't show, with settings the hardware can't hold.

So Hoard sorts what it finds in a save folder:

- **Saves** sync between machines, every time the game writes one.
- **Settings files** (`graphics.ini`, `settings.cfg` and the like) are kept in every backup, so they're never lost, but a restore doesn't write them over another machine's copy. If the game's entry in the save database says a `.ini` *is* the save, it's treated as a save.
- **Clutter** such as crash dumps, temporary files, engine logs like `Player.log` and Steam's own bookkeeping isn't backed up at all, so simply opening a game doesn't create a new version.

When you do want the settings to travel, tick **Also restore settings files** when you restore a version, or tick their type in **File types**, in the game's **Versions** tab on both PCs, so every restore brings them, automatic ones included. Useful when both PCs share the same screen and you've tuned the game once.

## Syncing without our servers

Worth being explicit, because it's the part most comparisons get wrong. There are two ways to run this:

- **Hoard One** is the managed option, and the one we recommend for everyone: you sign in, and your saves are stored on our servers, in the EU.
- **Self-hosting is entirely yours.** You run `hoard-server` on your own PC or NAS and your machines sync through it. There is **no account with us, no telemetry to us, no quota and no relay** — nothing passes through our servers, because there is nothing of ours in the path. See [how to self-host Hoard](/guides/self-host-hoard).

Same program, same detection. What changes is who owns the storage, plus one default: a self-hosted server thins out old versions over time unless you switch that off.

## Tip

Start the game with **Play** in Hoard: it looks for a newer save on your other devices, brings it down and only then opens the game. If you start it some other way, give Hoard a moment to finish first; the **Collection** shows the state of each game.

<!-- faq -->

## Frequently asked questions

### How many PCs can I sync?

Three on the free tier, unlimited on Pro, and unlimited when you self-host — your server, your rules.

### Do both machines have to be online at the same time?

No. Your save goes up to the server every time the game writes it and comes down when the other machine asks for it, so the second PC can be switched off for a week and still get the latest version when it wakes up.

### What if I play offline?

Fine. Hoard notes what changed while you play offline and uploads the latest save on its own once the machine has a connection again.

### Does it sync my mods and settings too?

Saves, yes. Files that belong to one machine — configuration, logs, and similar — are uploaded so they're in the backup, but are not written back over another PC's copy, because a graphics setting that suits your desktop is rarely the one your laptop wants.

### Does self-hosting send anything to Hoard?

No. In self-hosted mode there is no account with us and no telemetry to us: your saves, your users and your logs live on your own server and never touch ours.

### Can I copy my settings to the other PC anyway?

Yes. Tick **Also restore settings files** when restoring a version, or tick their type in **File types**, on both PCs, to bring them on every restore. On the command line, `hoard restore --allow-ini` does the same.
