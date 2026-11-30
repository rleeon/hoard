---
title: "Ludusavi alternative: automatic cloud save sync"
description: "Ludusavi is great for local backups. Hoard adds automatic sync between PCs and Steam Deck with version history, built on the same save database."
order: 5
updated: 2026-11-30
related: game-save-sync-comparison, sync-game-saves-across-pcs, back-up-emulator-saves, sync-saves-steam-deck-pc
published: 2026-06-28
---

If you're looking for a way to back up and sync your game saves, you've probably found **Ludusavi** — and it's excellent. This guide is an honest comparison so you can pick the right tool, and it explains where Hoard fits if you want automatic cloud sync across machines.

## What Ludusavi does well

Ludusavi is a free, open-source tool (made by mtkennerly) for backing up and restoring PC game saves on Windows, macOS and Linux. It has a clean GUI and a CLI, finds saves for thousands of games automatically, keeps versioned local backups, and can push those backups to a cloud you own by configuring **Rclone** (Google Drive, Dropbox, and many others). If you want full control and a do-it-yourself setup, Ludusavi is a fantastic choice — and it's completely free.

Hoard isn't here to replace that. In fact, **Hoard uses the same community save-location database that Ludusavi relies on** to locate where each game stores its saves, so detection quality is on par.

## Where Hoard is different

The gap most people hit with any local-first tool is **syncing across devices**. With Ludusavi you do it yourself: schedule a backup, configure an Rclone remote, then restore on the other PC before you play. That works, but it's manual.

Hoard turns that into **managed cloud sync**:

- **Sign in and go.** No Rclone remotes, no scripts. Hoard uploads your save every time the game writes it and downloads the latest before you start, on every PC on your account.
- **Versioned history in the cloud.** Every backup is kept, so you can roll back to any earlier save — even after a disk failure or a fresh install.
- **Conflict-aware.** Hoard compares timestamps and keeps a local copy of anything it replaces, so a sync never silently destroys progress.
- **Still open source and self-hostable.** Like Ludusavi, you're not locked in — run Hoard One or host the server yourself.

## Side by side

| | Ludusavi | Hoard |
|---|---|---|
| Local backups | Yes | Yes |
| Save detection | Community manifest | The same manifest, plus Steam libraries, running processes and a filesystem scan |
| Cloud storage | Bring your own, through Rclone | Included, or your own server |
| Sync between PCs | Manual: back up here, restore there | Automatic, every time the game saves and before you start |
| Other PC can be off | Only with an Rclone remote | Yes, the save waits on the server |
| Version history | Local backups you prune yourself | Every version kept in the cloud, deduplicated by content hash |
| Emulators | Yes | Yes |
| Interfaces | Desktop app and CLI | Desktop app, CLI, Steam Deck Decky plugin, and an in-game overlay |
| Price | Free | Free tier of 2 GB and 3 devices, Pro above that, no quota at all if you self-host |
| Licence | MIT | AGPL-3.0 |

## When Ludusavi is the better choice

This is the part most comparison pages skip. Ludusavi is the better tool when:

- **You only play on one PC.** Cloud sync solves a problem you don't have. A local backup is enough, and Ludusavi does local backups very well.
- **You already have an Rclone remote you trust.** If your storage is wired up and working, Hoard's main advantage is a setup step you've already paid for.
- **You want manual, one-button backups inside Game Mode.** Both tools have a Decky Loader plugin on Steam Deck: Ludusavi's triggers local backups on demand, while [Hoard's Decky plugin](/download#decky) shows live sync status, notifications and a Manual Upload button on top of automatic background sync.
- **You want a permissive licence.** Ludusavi is MIT, Hoard is AGPL-3.0. If you intend to build something on top and not publish the result, that difference matters.
- **You don't want anything running.** Self-hosting Hoard means keeping a small server up somewhere, even if it's the same PC. Ludusavi is an app you open when you want it.

## Ludusavi vs GameSave Manager

The other name that comes up next to Ludusavi is **GameSave Manager**, a long-standing Windows tool. They solve the same problem in different ways:

- **Platform.** Ludusavi runs on Windows, macOS and Linux, Steam Deck included. GameSave Manager is Windows only.
- **Licence.** Ludusavi is open source (MIT). GameSave Manager is free to use but closed source.
- **Finding saves.** Ludusavi reads the community manifest built from PCGamingWiki, around 20,000 games. GameSave Manager ships its own database.
- **Getting saves to the cloud.** Ludusavi copies its backups to a remote through Rclone. GameSave Manager's "Sync & Link" moves a save folder into a cloud folder such as Dropbox or OneDrive and leaves a link in its place, so the cloud client syncs the live folder.

That last point is the one to weigh. A live folder synced by a general-purpose cloud client is the setup that turns a half-written save into a broken save on every PC, and the [Syncthing guide](/guides/syncthing-game-saves) goes through why. Hoard sits on the other side of that line: it waits until the folder goes quiet after each save (and captures once more when you quit), uploads a version, and keeps the old ones.

## Moving from Ludusavi to Hoard

There's no importer, and that's on purpose. The steps:

1. **Leave your Ludusavi backups exactly where they are.** Nothing is migrated or deleted. Keep them as a safety net for the first few weeks.
2. **Install Hoard and sign in**, or point it at your own server.
3. **Let it scan.** It reads the same manifest, so the list of detected games should look familiar.
4. **Don't point Hoard at your Ludusavi backup folder.** Track the folder the game itself writes to. A backup folder is a copy that changes on a schedule rather than when you play, and syncing a copy of a copy is how you end up restoring yesterday's progress. Hoard tries to catch this on its own — `hoard doctor` flags a tracked folder that looks like a backup mirror — but it's easier never to track it.
5. **Play once.** When you quit, the first version appears in the history.
6. **Repeat on the second PC.** Sign in there and the versions are already waiting.

## Two details worth knowing

**Steam saves live one folder deeper than you think.** For Steam games, Hoard tracks `<AppID>/remote/` inside `userdata`, not the folder above it. The parent also holds `remotecache.vdf` and achievement and playtime files, and those legitimately differ from machine to machine. Sync the parent and every launch looks like a conflict even though no save actually moved. It's the most common reason a hand-rolled Steam Deck ↔ desktop setup ends up fighting itself.

**Versions are cheap.** Snapshots are stored by content hash, so unchanged files are stored once. Ten versions of a 2 GB save where little changes between sessions cost about 2 GB, not 20, which is why Hoard One can keep the full history instead of pruning it.

## What self-hosting actually means

This is the point most comparisons get wrong about Hoard, so it's worth being exact. There are two ways to run it, and they are genuinely different:

- **Hoard One** is the managed option, and the one we recommend for everyone: you sign in, and your saves are stored on our servers, in the EU.
- **Self-hosting is entirely yours.** You run `hoard-server` on your own PC or NAS, and your saves go from your machine to your disk. There is **no account with us, no telemetry to us, no quota and no relay** — nothing passes through our servers, because there is nothing of ours in the path. We can't see a save, a game name or an email address, for the simple reason that none of it ever reaches us. If Hoard One disappeared tomorrow, a self-hosted setup would carry on unchanged.

Same program, same detection. What changes is who owns the storage, plus one default: a self-hosted server thins out old versions over time unless you switch that off.

## Which should you choose?

- Choose **Ludusavi** if you want a free, local-first backup tool and you're happy to wire up your own cloud with Rclone.
- Choose **Hoard** if you want backups *and* automatic sync across PCs to just work, with a versioned cloud history, while keeping the option to self-host.

Many people start with Ludusavi for local backups and move to Hoard once they're playing the same games on more than one machine. If that's you, see [how to sync game saves across PCs](/guides/sync-game-saves-across-pcs) or just [download Hoard](/download) and sign in. For the wider field, there's a [comparison of every save sync tool](/guides/game-save-sync-comparison).

## Keep in mind: tools change fast

Save-sync tools evolve quickly, and features, supported emulators or limits on this page can go out of date between releases. Check the [latest Hoard releases](https://github.com/rleeon/hoard/releases) for what changed recently. The fastest way to judge whether Hoard fits your setup is to [try it yourself](/download): the app, CLI and server are free and open source (AGPL-3.0), Hoard One Free takes no card, and self-hosting has no quotas.

<!-- faq -->

## Frequently asked questions

### Can I use Ludusavi and Hoard at the same time?

Yes. They read the same save locations and neither one holds the files open. Plenty of people keep Ludusavi for local archive backups and let Hoard handle sync between machines. The only rule is not to point either tool at the other's backup folder.

### Does Hoard import my Ludusavi backups?

No, and that's deliberate. A backup folder is a copy that changes on its own schedule, so tracking it would sync a stale mirror instead of your live save. Hoard tracks the folder the game writes to and starts its own history from your next session. Keep the Ludusavi archive as a safety net.

### Is Hoard free?

Hoard One has a free tier with 2 GB of storage and 3 devices, which covers most save collections; Pro raises both. Self-hosting the server is free and has no quota at all. Everything is open source under AGPL-3.0.

### Does Hoard work on Steam Deck?

Yes, on Steam Deck and any Linux desktop, as well as Windows and macOS. The Deck is exactly the case that needs the `remote/` detail above, because a Deck and a desktop write different achievement and playtime files next to the same save.

### Do I need Rclone or a cloud account of my own?

No. That's the main practical difference: with Hoard One, storage is already set up when you sign in. If you'd rather own the storage, run the server yourself against an S3-compatible bucket or a plain folder on your own machine.

### Does self-hosting send anything to Hoard?

No. In self-hosted mode there is no account with us and no telemetry to us: your saves, your users and your logs live on your own server and never touch ours. That's the whole point of the mode, and it's why the server is built from the same open-source code we run ourselves rather than a cut-down version.

### Is Ludusavi safe to use?

Yes. It's open source, widely used, and all it does is copy save files to a backup folder and back again; it doesn't touch game files. The one thing to watch is true of any backup tool: restoring an old backup over a newer save replaces it, so check the date before you restore.

### Does Ludusavi work on Steam Deck?

Yes. There's a Linux build you can install in Desktop Mode, and a Decky plugin to trigger backups from Game Mode. What it doesn't do on its own is keep the Deck and your desktop in step: you back up on one and restore on the other. Hoard does that part automatically, from a background service, so there's nothing to trigger. Hoard also ships its own [Decky Loader plugin](/download#decky) for Game Mode notifications and manual uploads.

### Can Ludusavi back up to Google Drive or another cloud?

Yes, through Rclone: you set up a remote for Google Drive, Dropbox, OneDrive or any other provider Rclone supports, and Ludusavi copies its backups there. With Hoard there's no remote to set up, and if you'd rather own the storage you point it at your own server.

### Does Ludusavi back up automatically?

Not by itself: it backs up when you run it. You can automate it with its command line and a scheduled task, or wrap a game's launch command so it backs up when the game exits. Hoard notices when a game closes, with no wrapping, and backs up then.

### Does Ludusavi support non-Steam games?

Yes. The manifest covers games from GOG, Epic, Xbox and other launchers, plus many sold without a store, and you can add custom entries for anything missing. Hoard reads the same manifest and adds a filesystem scan for games it doesn't list.
