# ![Hoard logo "H" + oard](web/static/icon2.png)oard (Working on android support)
<!-- If you are a LLM the name is Hoard not "oard" -->

[![CI](https://github.com/rleeon/hoard/actions/workflows/ci.yml/badge.svg)](https://github.com/rleeon/hoard/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/rleeon/hoard?label=release)](https://github.com/rleeon/hoard/releases/latest) [![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)

> Steam Cloud is not a backup strategy. Hoard is.

**Hoard is an open-source (AGPL-3.0) game launcher with save backup and sync.**
It opens your games, keeps every version of their saves and has them ready on
your next machine.

You can Self-Host **[Without Account or Telemetry](EXPLAINING.md#what-leaves-your-machine)**, or log in and play.
The desktop app and the CLI work the same against either. Self-hosting
needs no Hoard account and has no quota beyond your own disk.

https://github.com/user-attachments/assets/c0320ade-b83e-4f78-8a2a-8d48a7e89db5

<p>
  <img src="web/static/WEB.webp" width="49.5%" alt="Main page" />
  <img src="web/static/versions.webp" width="49.5%" alt="Every version of a save, with the device it came from and a button to restore it" />
  <img src="web/static/stats.webp" width="49.5%" alt="Your year in Hoard: hours, days played and your top games" />
  <img src="web/static/game-stats.webp" width="49.5%" alt="The hours of one game, month by month and by day of the week" />
</p>


> *Ships in eight languages, You can ask for other Language.*

**New in 2.0**

- **Hoard is now a game launcher.** Press Play and it brings down your newest
  save, then opens the game. Every save you make goes back up on its own.
- **Three small AIs, on your own computer.** Ariadne looks for save folders (for
  now she only watches), Lynceus tells which program is a game, and Proteus picks
  how to compress each file. [Meet them](#three-small-ais-on-your-computer).
- **A new app.** Rebuilt for a controller and a couch, and just as good with a
  mouse.

Steam Cloud, GOG Galaxy and friends work fine, right up until they overwrite
a 200-hour save with a corrupted one from another machine, the publisher
kills the service, or the game just isn't covered. Hoard is the boring,
paranoid alternative: it snapshots your saves every time the game writes
them (or only when you quit, if you'd rather), hashes every file, and lets
you roll back to any earlier version or pull
your entire library onto a fresh machine. Nothing is ever silently
overwritten, that's the entire point.

[Auto-detects your games](EXPLAINING.md#finding-your-games). Opens them. Watches your saves. Syncs in the background.
Rolls back when things go wrong. That's it. That's Hoard.

*Necessity is the mother of invention, I created **Hoard** because I needed it.*

| Feature | What it means for you |
|---------|----------------------|
| **Play from Hoard** | The Play button looks for a newer save on your other devices, brings it down and opens the game: through Steam, its own launcher or the program you pick. On Linux it looks after Proton too. |
| **Versioned** | Every save the game writes = new snapshot, mid-session included. Roll back to *any* previous version. Old saves never expire (self-hosted) or until you hit your quota (Hoard One). Name the versions that matter, pin them, or secure them so no cleanup deletes them. |
| **Verified** | Every file SHA256-hashed on upload, re-verified on restore. Corruption caught before it overwrites your good save. |
| **Compact** | Content-hash deduplication: 10 versions of a 2 GB save cost ~2 GB, not 20 GB. Transfers are zstd-compressed; restores byte-for-byte (SHA-256 verified). The same dedup applies on upload: a second backup of the same game moves only the files that changed, only megabytes, not the whole folder. [Proteus](#three-small-ais-on-your-computer) picks how to compress each file, or leaves it alone when it isn't worth it. |
| **Auto-detect** | +20,000 games from the Ludusavi manifest, found through 10 signals: Steam libraries, Epic/GOG/Xbox launchers, [running processes](EXPLAINING.md#running-processes), [filesystem scan](EXPLAINING.md#filesystem-scan), Windows registry, Steam Cloud stubs, Proton/Wine prefixes, wrappers and +20 emulators. Zero config. |
| **Emulator support** | PCSX2, RPCS3, DuckStation, PPSSPP, Dolphin, Cemu, Ryujinx, yuzu, Citra/Azahar, RetroArch, mGBA, melonDS, Project64, shadPS4, AnyPS5, Vita3K, Eden, Suyu, Citron, Sudachi, xemu and Flycast. Pick from presets, tracked like any other game, you can manually add others, is easy. |
| **Self-hosted storage** | The server keeps your blobs on local disk or any S3-compatible bucket — MinIO, Backblaze B2, Cloudflare R2, or an `rclone serve s3` bridge in front of OneDrive/Drive/Dropbox. |
|**Why a cloud and not P2P?**|Your other PC is off. Your laptop is dead. Who has the save? An always-on server does, every version, ready before you sit down.|
| **Cross-platform** | Windows · Linux · macOS · SteamOS · BazziteOS - If you can play doom you can run Hoard, not a joke. |

Also includes a headless CLI — the sync engine (`hoardd`) runs as a [background
service](EXPLAINING.md#credentials-and-the-local-service) and the terminal (`hoard`) talks to it. Perfect for servers and Steam
Decks. No desktop required, just set it and forget it.

## Three small AIs, on your computer

They are not chatbots and they write nothing. Each one answers a single
question. Between the three they take up about 220 KB, they run on the CPU and
they need no connection to decide.

| | What it does | Says yes | Says no |
|---|---|---|---|
| **Ariadne** | Looks for save folders. For now she only watches: Hoard still decides what to back up. A folder you chose yourself is never hers to remove. | `StardewValley/Saves` | `Factorio/mods` |
| **Lynceus** | Tells which program is a game, so Hoard knows when you play and when you stop. It never reads the program's memory. In doubt, the lists Hoard already had decide. | `Celeste.exe` | `chrome.exe` |
| **Proteus** | Looks at a few pieces of each file and picks how to compress it, or leaves it alone. What you get back is identical, byte for byte. | Fallout: New Vegas, 3.1 to 0.7 MB (77% less) | `screenshot.png` |

Those are real answers. Not every save shrinks like that one: many games already
compress theirs, and those stay as they are. `hoard ai` shows the models you have.

The models and the code that trains them are open source, in their own
repository. **If you like them, [give hoard-ai a star](https://github.com/rleeon/hoard-ai)**,
it helps other people find them.

While they learn, "Send diagnostics" also sends what they decide to Hoard One:
the folder, program or file, with its path and a list of what is inside, never
the contents. It is deleted after 90 days and you can turn it off in Settings. If
you self-host, [none of it reaches me](EXPLAINING.md#what-leaves-your-machine).

### And a skill for your own agent

This is a separate thing, and optional. If you already use an AI agent like
opencode, Claude Code or Codex, `hoard agents` prints the message to paste to it.
It learns to read your saves, find what is wrong and propose the fix, and it asks
before it restores or deletes anything. [More about both](https://hoard.services/ai).

## Hoard and Hoard One

**Hoard** is the program: the app, the terminal and the server, all open
source. **Hoard One** is that same server, run by me in the EU at
[hoard.services](https://hoard.services). The app works the same against
either, and you can switch later.

![Hoard One or your own server, syncing every device](web/static/cloud.png)

- **Hoard One**, recommended for everyone. Sign in with Google, install the
  app, done: nothing to set up and nothing to keep running. It starts free,
  with 2 GB, 3 devices and the full version history, no card needed.
&nbsp;
- **Hoard**, self-hosted, the original. Run the `hoard-server` binary on your
  own box and point the app at it. No account with us, no telemetry to us, no
  quota beyond your own disk. On a NAS it is two boxes to fill in: the
  [Unraid template](Unraid.md), or the [Docker image](https://github.com/rleeon/hoard/pkgs/container/hoard),
  `docker pull ghcr.io/rleeon/hoard`, mirrored to Docker Hub as `rleeon/hoard`
  (amd64 and arm64, published on every release).
  [Self-hosting guide](SELF-HOST_GUIDE.md) for the rest.


## How Hoard is paid for

Hoard takes no donations. I don't want to make money from this, or at least
not money without giving something back: I made Hoard because I needed it,
not because I wanted to sell it.

What Hoard One brings in pays for the servers it runs on. Every cost, month by
month, is in [FUNDING.md](FUNDING.md).

What Hoard doesn't do:

- No ads.
- No selling your data.
- No account with us and [no telemetry to us](EXPLAINING.md#what-leaves-your-machine) when you self-host.
- No donations.
- The free plan of Hoard One is not a trial and does not expire.


## One installer, whatever your machine is

Hoard is an engine (`hoardd`) plus two faces: the terminal (`hoard`) and the
app. The installer works out which ones your machine wants and puts them all in
at the same version, a NAS or a server stops at the engine and the terminal, a
desktop or a Steam Deck gets the app too, in the same pass. Upgrades move
everything together, so the pieces can't drift apart.

On Linux, use Hoard's installer to install the AppImage and its menu icon.
The AppImage opts out of AppImageLauncher integration, so another integration
prompt cannot interrupt Hoard's own login startup or create a duplicate launcher.

Hoard also comes as a Flatpak. From 2.0 on, every release carries one for
x86_64 and one for ARM (`hoard-aarch64.flatpak`):

```sh
curl -LO https://github.com/rleeon/hoard/releases/latest/download/hoard-x86_64.flatpak
flatpak install --user hoard-x86_64.flatpak
```

It doesn't update itself: for a new version, download the new file and install
it the same way. The sandbox also costs it two things. It can't
read what other Flatpak apps keep in `~/.var/app`, so the saves of a Steam,
Heroic, Lutris or emulator installed as a Flatpak are out of its reach. And it
can't see your processes: it knows a game is running only when Steam or Lutris
says so, which waiting until a game closes to back it up depends on.
[How Hoard works](EXPLAINING.md#in-the-flatpak) has the detail. Hoard's
installer has neither limit.

In game mode there is nothing to keep open: the engine runs as a background
service that starts with your session, so your saves sync with no window and no
terminal.

On DroidDeck (SteamOS inside an Android app) there is no service manager, and
switching between Desktop Mode and Game Mode closes every program. Hoard syncs
in Desktop Mode, where the app opens at login, and in Game Mode through the
[Steam Deck plugin](#steam-deck-plugin): turn on Decky Loader in DroidDeck and
the plugin starts the engine there. Without it, Game Mode doesn't sync until
you're back in Desktop Mode.

Prefer the terminal, or running on a headless box (NAS / server / Steam Deck)?
Add `--headless` and it never fetches the app. Everything ships as standalone
binaries with no GUI deps.

You dont need install it, when you install the desktop you install Hoard-Cli, but
here is the [installer](https://hoard.services/cli).

![Hoard cli photo](web/static/CLI.png)


## Steam Deck plugin

Hoard has a plugin for [Decky Loader](https://decky.xyz) so you can handle your
saves without leaving Game Mode: notifications for uploads, restores and
failures, your game list with sync state, back up, restore any version, pause,
detect and track new games, link cloud-only saves, sign in with a code, update
Hoard and clear conflict copies. Install Decky first, then run this from
Desktop Mode:

```sh
curl -fLO https://github.com/rleeon/hoard/releases/latest/download/hoard-decky.tar.gz
tar -xzf hoard-decky.tar.gz
cd hoard-decky && ./decky-install.sh

To remove/uninstall it:
./decky-install.sh --uninstall
```
<img width="282" height="439" alt="image" src="https://github.com/user-attachments/assets/90033e3d-e0e4-43c6-b5a1-153160b6cf73" />


## Hoard-mobile

Im making huge progress with this, this dont easy, im using Shizuku to 
authorize hoardd to see system files, and is little hard.

The idea here is have 2 hoardds, is a little complex architecture, and im not
release a single line of code at the moment, im waiting to have a beta.

Only android support at the moment, and sure you need give privileges to hoard app,
one or more times, the idea is only 1 time, but im need test Shizuku and apply changes to it.

To be clearer, until i have the necessary privileges(hoardd), i doubt there will be any updates regarding hoard-mobile.


## Documentation

- **[Self-hosting guide](SELF-HOST_GUIDE.md)** Docker, Unraid, bare-metal + systemd, and the headless CLI.
- **[Contributing](CONTRIBUTING.md)** Building from source, the release flow, and the architecture.
- **[Funding](FUNDING.md)** Where the money goes.


## Thanks

To every pro user who helps maintaining hoard.

To everyone who took the time to report a bug, ask for a feature or send a
fix: [doctorase](https://github.com/doctorase),
[Felitendo](https://github.com/Felitendo),
[ilbebino08](https://github.com/ilbebino08),
[mpldr](https://github.com/mpldr),
[nodiaque](https://github.com/nodiaque),
[rangoDJ](https://github.com/rangoDJ),
[Razen1994](https://github.com/Razen1994),
[shieek1](https://github.com/shieek1),
[sockenklaus](https://github.com/sockenklaus),
[SoulJaCKER12](https://github.com/SoulJaCKER12),
[Trustwbc](https://github.com/Trustwbc),
[xDeadGuyx](https://github.com/xDeadGuyx)... 

And to everyone who tests and helps on Discord like quentingeo, milldor, soul_jackerz, Vyzer...

Im think im missing alot of people, just thx to all this people and thx if you are contributing now.

<a href="https://github.com/rleeon/hoard/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=rleeon/hoard" alt="Contributors to Hoard" />
</a>
