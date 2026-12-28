# Changelog

All notable changes to this project will be documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).
Entries are reviewed line by line by the [maintainer](https://github.com/rleeon) pushing the release.

## [Unreleased]

## [2.0.0] - 2026-12-28

The whole app is new. It is built for a controller and a couch and works just
as well with a mouse: your games on the left, the one you pick filling the rest
of the window with its own art. Hoard now opens your games too, after checking
that you have the newest save, and on Linux it looks after Proton for them.
Each game shows which version your other devices hold, and versions can be
named, pinned and secured so no cleanup deletes them. Games that share one
emulator folder are backed up one by one, and a console's games share one tile.
Three small AI models run on your own computer: Lynceus tells games from other
programs, Proteus picks how to compress each file, and Ariadne looks for save
folders, for now only watching. The sync service takes far less memory, the
hours it counts are right again, and self-hosted servers behind a proxy get
their uploads in parts.

### Added
- **A new app, for the controller and the mouse.** The Panel, the Library and
  History are now one screen, the Collection: every game in a list, and the
  one you pick opened beside it with its versions, its hours and everything
  you can do with it. The bar at the bottom says what each button does where
  you are, with the letters or shapes of your own controller, and there is an
  on-screen keyboard to write with. Everything grows with the window, so it reads
  the same on a Steam Deck and on a 4K television. Settings are in four
  groups, and nearly every control explains itself when you point at it.
- **Play from Hoard.** The Play button opens a game through Steam, its own
  launcher (Epic, GOG, Xbox, Heroic, Lutris) or the program you pick, and
  before that it looks for a newer save from your other devices and brings it
  down. The Launch tab sets arguments, variables and programs to run before and
  after. Hoard can also stand in front of a game in Steam, so the same happens
  when you start it from there; with Steam open, it waits for you to close it.
  When a game won't start, it says why and, when it can, offers the fix. From a
  terminal: `hoard play`, `hoard run` and `hoard launch`.
- **Proton, looked after.** On Linux, Hoard installs and updates GE-Proton and
  umu, picks the Proton build Steam uses for a game, and has switches for
  native Wayland, WineD3D, NVIDIA's features, esync, fsync, GameMode, MangoHud,
  gamescope and a frame limit. The Compatibility tab shows ProtonDB's rating and
  whether the anti-cheat lets the game run. Only the game's Steam id is sent, to
  ProtonDB. `hoard compat` does the installing from a terminal.
- **What your other devices have.** Each game lists your other devices, with
  the folder it uses on each one and the version it holds. It works on Hoard One
  and on your own server, and a device shows up once it runs 2.0.
- **Name, pin and secure versions.** Click a version to name it, pin it to keep
  it at the top in the order you choose, or secure it with the shield so
  no automatic cleanup deletes it: not for its age, not for the version cap,
  not to make room. You still can. `hoard snapshots mark` does the three.
- **Three AI models, on your computer.** They are small (about 220 KB across
  four files for the three models), run on the CPU and need no connection.
  - **Lynceus** tells whether a running program is a game. In doubt, the lists
    Hoard already had decide.
  - **Proteus** looks at a few pieces of each file and picks how to compress it,
    or leaves it alone when it isn't worth the work.
  - **Ariadne** looks for save folders. She starts out only watching: Hoard
    still decides what to back up, as always. If she proves right often enough
    we can switch her on without an update, and then you can be told each time
    she starts or stops tracking a game. A folder you chose yourself is never
    hers to remove.

  Settings > About lists the three with a button to look for newer models, which
  come signed; `hoard ai` does it from a terminal. While they learn, "Send
  diagnostics" also sends what they decide on Hoard One: the folder, program or
  file, with its path and a list of what is inside, never the contents. It is
  deleted after 90 days, and turning that switch off stops all of it.
- **Games that share one folder are backed up one by one.** An emulator that
  keeps every cartridge save in the same folder was one save for all of them.
  Scan that folder and each game gets its own versions, and restoring one never
  touches the rest (#125). Point Hoard at a whole RetroBat or portable RetroArch
  and it goes to the saves by itself.
- **A console's games share one tile.** Forty SNES games were forty tiles;
  now they are one, with a picture of the console, that opens to show them, and
  "Back up" there does them all (#145).
- **RetroBat and AnyPS5.** RetroBat's saves are found emulator by
  emulator. PS5 games converted with AnyPS5 are found wherever you keep them,
  one save per game, with the cover the game carries. Their trophies stay out.
- **Covers and backgrounds for nearly everything.** Games that aren't on
  Steam get theirs from the Microsoft Store, GOG and VNDB, console games get
  their box, and with a free key of your own SteamGridDB is searched too (#140).
  From the game's page you can look for another by name, see how it would
  look, or use an image of yours. 18+ art stays hidden unless you turn it on.
- **Statistics.** Your hours by game, by month and by weekday, streaks and
  records, one year at a time and with every device added up, and a card to
  share in the colour of your most played game.
- **Latest notices.** Settings > Notifications ends with a list of the last
  ones, the ones you turned off included, with a way to go to the version or the
  folder each one is about. Hoard also says when a tracked folder has
  been gone for two minutes. `hoard notifications list` shows the same.
- **Space on this device.** See what your saves and the copies kept from
  conflicts take up, and delete those copies, all of them or one game's.
- **Remove games, one or many.** Pick several and take them off this device or
  delete them from the cloud in one go. Online games without saves can go
  too. The ones you remove are in Settings > Detection, and `hoard games
  ignore`, `unignore` and `ignored` do it from a terminal.
- **Skip folders and single files.** Tell Hoard which folders not to search,
  and leave single files out of a backup, not only whole types.
- **Choose how long Hoard waits before a backup.** From 3 to 15 seconds after the
  game last wrote, in Settings > Sync or with `hoard config set backup.wait`.
- **Which games another cloud already has.** A game's page says when Steam Cloud
  keeps its saves, and the Collection can show only the ones no store syncs.
  `hoard games steam-cloud` and `hoard games cloud` answer the same.
- **The Steam Deck plugin does the daily work.** Without leaving Game Mode: the
  list of games and the state of each, back up, restore any version, pause, find
  and track new games, link the ones that are only in the cloud, sign in with a
  code, update Hoard, and clear conflict copies.
- **On a Mac,** notifications arrive with the app closed, games in CrossOver and
  Whisky bottles are found and recognised while they run, and Hoard leaves the
  Dock while it lives in the menu bar (#134).
- **A Flatpak in every release,** for x86_64 and ARM (#135).
- **Uploads in parts, for servers behind a proxy.** Files over 64 MB go up
  to a self-hosted server in pieces, so a proxy that caps or buffers request
  bodies no longer stalls them, and a dropped connection repeats one piece, not
  the whole file. `storage.upload_part_size_mb` changes the size, and 0 turns
  it off (#136). Both the server and the app need 2.0.

### Changed
- **Alt+H opens Hoard itself.** Over the game and full screen; press it again to
  go back. It used to open a small panel that could only be read.
- **The sync service uses far less memory.** On a Windows PC with 38 games it
  went from 156 MB to 44. On Linux a search for games takes about a third of the
  CPU it did. The catalogue is only downloaded when it has changed, and the
  service's log no longer grows without end. A hidden window gives all its
  memory back after a minute, on Windows too, and comes back where you left it.
- **Smoother with an NVIDIA card on Linux.** Debian, Ubuntu, openSUSE and the
  AppImage painted every frame on the CPU. Hoard gets past it: a heavy test page
  went from 6 frames a second to 60. If that path fails, Hoard leaves it by itself.
- **The Collection opens without waiting for the server.** What is on this device
  shows at once, and the rest arrives when the server answers. On a bad
  network it could stay empty for a minute.
- **Smaller uploads to a self-hosted server.** Files that hold compressed data,
  such as PNG images and zipped saves, are now opened up to find what
  changed inside. Devices still on an older version download them as before.
- **Every language, gone over.** The eight translations were read whole and
  corrected, notices and the installer included.
- **The game catalogue is updated** to 9 December 2026, 22,289 entries.

### Removed
- **The seasonal looks and the accent colours.** Christmas, Halloween and the
  colour of the gem went with the old app: each game's art sets the look now.
  Ctrl and the mouse wheel still change the size of everything.

### Fixed
- **Playtime came up a quarter short.** Hoard dropped the leftover of a second
  every time it looked, about 25% of every session, and hours played after
  midnight could land on the day before. A game opened from Hoard now always
  counts, whatever its program is called. The hours already lost can't be
  brought back.
- **Installing Hoard again from scratch could erase that computer's hours from
  the cloud** as soon as you played something. They stay now, and the new ones
  are added to them.
- **A save arriving from another device rewrote the whole folder.** Hoard made a
  full copy of the save on disk to bring in the files that had changed: 1.6 GB
  written for 66 MB of news, once a minute, with a big Factorio folder. Files
  that are already right now stay where they are.
- **A big save that changes every minute could reach your other devices minutes
  late.** Hoard One counted the whole save against the transfer limit each time,
  1.6 GB for a 33 MB download, and after about nine versions made the device
  wait. It counts only what is downloaded now.
- **A restore cut short could break a save.** With a full disk, or if the computer
  went off halfway through an automatic restore, the save was left incomplete,
  went up as the newest version and replaced the good one on your other devices.
  Now every file changes or none does.
- **Games that keep their save in a single file** were never updated from your
  other devices, and that device stopped uploading.
- **A conflict that can't be solved** was tried again every ten minutes, forever.
  Hoard waits longer each time and, after the fifth, stops and tells you.
- **A file the game never stops writing held back the whole save.** The rest goes
  up now, and that file follows once the game leaves it alone.
- **On Windows, some games never uploaded** while they kept their save open,
  because Windows gives the old size of an open file.
- **Two devices uploading the same game at once could mix their versions.** One
  device's upload could be closed with the other's files. Each upload now has a
  name of its own.
- **Conflict copies piled up by the gigabyte.** With a game open on one PC, saving
  every minute, the other one kept a copy of each version it replaced, though
  they were all in the cloud already. It keeps one only when the file has
  something the cloud doesn't.
- **The service could grow to 2.7 GB of memory** after restoring a folder of large
  files many times.
- **A restored version could go up again** as a new one after a restart.
- **Restoring a game that keeps its save in a single file skipped the copy made
  first,** and said nothing about it.
- **An update cut short on its way to the disk** was installed as if it were whole.
- **An empty folder that was never uploaded** no longer asks the server for a
  restore every hour, forever.
- **Dolphin's Wii saves were dropped.** Adding Dolphin by hand only tracked
  the GameCube folder. The two are separate now, and Wii games are named one by
  one (#123).
- **Folders that belong to a tool were taken for games.** Steam emulators,
  engine plugins, launchers and the inside of a console emulator (`dev_hdd0`,
  `ux0`, `nand`) are no longer offered as a game.
- **A save could be filed under another game** when two studios use the same
  folder name. Steam's own id decides now.
- **Another computer's folder, seen over the network,** is no longer linked by
  itself to the save it already belongs to.
- **ROMs stay out of the backup** when the emulator keeps them beside the saves.
- **On a Mac, the menu bar icon was a white square** (#133).
- **On Linux, the app closed as soon as the pointer entered it** on desktops
  whose cursor size is set to 0.
- **"Hoard is being updated right now" could stay for ten minutes** when the
  installer had died halfway.
- **An AppImage opened from Downloads took over the start at login,** and that
  copy never updates. The installed one keeps it.

## [1.3.1] - 2026-12-02

Games can be pinned to the top, one save can keep a second folder on the same
PC in step, and a game can back up once it closes instead of every time it
saves. Each save's folder gets a list of file types to tick per device, and a
folder that holds the whole game now backs up only what the game writes while
you play. Lutris and Faugus Launcher games are found, games under Proton are
recognised while they run, the Flatpak sees Steam and Lutris games running,
saves sitting in the exact folder the catalogue names stop being missed, and
logs and browser caches stop going up with the saves. A controller plugged
into a PC moves around the app, notifications are set in one place for the
app, the CLI and the Steam Deck plugin, and from December 1 the app dresses up
for Christmas. An "All manual" mode leaves every backup and restore to you,
the tray backs up every game at once, the Panel and the Library page their
games and draw far less, and the CLI reaches everything the app does.
Backups and downloads get through on connections that can't reach Hoard One's
storage. In the coming days Hoard One starts keeping the last ten automatic
versions of each new game, and every tenth one as a backup, unless you pick
another number. Self-hosted servers can sign people in to the panel through
their identity provider, and get a fix for save labels that every one of them
should take.

### Added
- **Pin games to the top.** A pin next to each game in the Library, and in
  the three-dot menu of each Panel card, keeps it ahead of the rest. Pinned
  games carry a number you can type to set their order.
- **A second folder for the same save.** When one game saves in two places on
  this PC (the same game in two emulators, say), History can add the other
  folder and Hoard keeps the two identical, copying locally without using
  the network or your quota. If both changed since they last matched, it
  asks which one to keep, and whatever it replaces goes to the conflict
  copies first.
- **Back up when the game closes.** Settings has a switch, and each game in
  History its own choice, to upload once you quit instead of every time the
  game saves. It needs Hoard to see the game running; when it can't, it
  backs up as the game saves. A game Hoard believes open for hours still
  gets a copy every four hours. The CLI has it too: `hoard config set
  backup.when closing` and `hoard save backup-when <id> closing`.
- **Choose which file types a save backs up.** In History, "Restore
  settings" is now a **File types** button. It lists every type in the save's
  folder with what Hoard does with it, and a box per type: a ticked type is
  backed up and syncs between the devices where it is ticked too, an unticked
  one stays out. It goes per folder and per device, so a PC and a laptop on
  the same monitor can share `graphics.ini` while the Steam Deck keeps its
  own. Telemetry folders stay out whatever is ticked. From a terminal: `hoard
  save files <id>` lists them, and `--include`, `--exclude`, `--auto` and
  `--reset` change them.
- **A folder that holds the whole game backs up only its saves.** When the
  folder tracked for a game is its installation, or keeps its mods,
  screenshots or caches beside the saves, Hoard uploads what the catalogue
  names plus the files it sees the game write while you play, not the whole
  folder. History lists them, and files can be added or taken out by hand. A
  folder that was backed up whole before keeps everything it uploaded except
  mods, screenshots and caches; a new one waits until you play once, and the
  app says so. On a self-hosted server, automatic mode offers a catalogue
  folder bigger than 3 GB instead of adding it on its own; the limit is in
  Settings, next to the server.
- **All manual.** A new operating mode, above "Backup only" in Settings:
  nothing is uploaded or downloaded on its own, and backups and restores
  happen only when you ask. Games are still detected (that is Automatic Mode,
  apart), and the Sync switch leaves the sidebar while it is on.
- **Back up everything from the tray.** "Back up everything now" asks the
  sync service to back up every game it syncs on this computer, and one notice
  says how many went and which couldn't. `hoard sync backup --all` does the
  same from a terminal.
- **A version cap per game on Hoard One, with a backup every ten versions.**
  History shows how many automatic versions of a game are kept and lets you
  change or remove it; past the cap the oldest automatic one goes, except every
  tenth, which stays as a backup (the last ten of them), so the history still
  reaches about a hundred versions back. Manual copies and pinned versions
  don't count. When your account has a cap too, the stricter one wins. Games
  new to your account will start at ten once Hoard One switches it on in the
  coming days; games you already had keep every version they have. The
  number is the app's, and the server keeps one per game, so every device
  sees the same. The CLI sets it with `hoard snapshots max-versions <n|off>
  --save <id>`, and `hoard snapshots list` marks the backups.
- **Controllers on a PC.** A controller that Steam isn't translating into
  keys, such as one plugged into a desktop, now moves around the app: the
  d-pad and left stick move, the bottom button presses, the right one goes
  back and the bumpers change page. On Linux it is read from the system's
  input devices, because WebKitGTK has no Gamepad API; on Windows and macOS
  the page reads it itself. Arrow navigation also goes in layers now: Enter
  steps into a group (the Panel's toolbar, a game card), Escape steps back
  out.
- **Lutris and Faugus Launcher games are found.** Hoard reads Lutris's games
  and Faugus Launcher's `games.json` (Flatpak installs too), finds each
  game's Wine prefix wherever it lives and matches it against the catalogue,
  so their saves are detected like any other launcher's.
- **Saves kept inside a game's own folder are found for games no launcher
  installed.** A game copied into `D:\Games`, unpacked from an archive or set up
  by an offline installer had no install folder Hoard knew of, so the saves it
  keeps next to its executable were never found. Hoard now learns the folder the
  first time it sees the game running, and looks one level inside the usual
  games folders (`Games`, `Juegos`, `GOG Games` and Program Files, on every
  internal drive and in your home), where a folder only counts when it is named
  like the game and holds its executable. Network drives stay out.
- **The Flatpak sees Steam and Lutris games running.** Its sandbox hides the
  rest of the machine's processes, so no game ever read as running there, and
  backing up once the game closes fell back to backing up as it saves. It now
  follows what Steam writes to its log about every game it starts and stops,
  and the file Lutris keeps while a game runs. If Steam dies with a game open,
  the game reads as closed within 30 seconds. A Steam or Lutris installed as a
  Flatpak stays out of reach, and so do other launchers; Settings says so
  under the switch.
- **Logs stay out of the backup.** A game that rewrites its log every few
  seconds while it runs cut a new version every minute and uploaded the log
  with it (one Unreal game: about 200 versions in four hours). `.log` files,
  rotated ones (`game.log.1`, `latest.log.gz`) and text files inside a `Logs`
  folder are no longer uploaded. Anything else in that folder still is, and
  so are a database's write-ahead log (`000003.log`, where Electron and
  Bedrock games keep their latest writes) and the logs that a game's
  catalogue entry names as its save. The first backup after updating cuts
  one version per affected game, the same save without its logs; nothing is
  uploaded again.
- **Browser caches stay out of the backup.** Games built on Electron keep
  Chromium's caches next to the save (`GPUCache`, `Code Cache`,
  `GraphiteDawnCache` and others); they change while the game runs, made
  uploads fail with "changed while it was being uploaded" and are no longer
  uploaded. `Local Storage` and `IndexedDB`, where those games keep the
  save, still are.
- **One set of notification switches for the app, the CLI and the Steam
  Deck plugin.** The sync service keeps them, so turning one off anywhere
  turns it off everywhere; `hoard notifications on|off <switch>` changes
  them from a terminal. Each notice goes out once, through Decky in Game
  Mode or through the system elsewhere, a problem that keeps happening is
  repeated at most every six hours, and notices name the game. Two new
  switches: games starting and stopping (off) and updates. Windows
  notifications now show Hoard's name and icon.
- **Games get their real name more often.** A folder named after the studio
  or the engine, or a process name cut short (`WebKitWebProces`), no longer
  names a game: Hoard recognises it by the catalogue path the folder sits in,
  and the helper processes of web engines never name one.
- **Covers for more games.** Emulator saves get their emulator's cover, and
  games Steam keeps no art for get one from Hoard's own list.
- **Live activity can float inside the window.** Drag it by its header,
  resize it from any edge, and double-click it or drop it by the corner to
  dock it again. Where you leave it is remembered per device.
- **The CLI reaches everything the app does.** `hoard sync backup <id>` is
  the app's "Back up now", with the same rules (file types, second folders,
  the plan's cap); `hoard scan --refresh` and `scan --folder`, `hoard games
  diagnose`, `games played` and `games catalog`, `hoard upgrade --snooze`,
  `hoard config set detection.scan_interval` and `detection.backup_interval`
  (the same ranges as the sliders) and `hoard cloud max-save-size`. The new
  read commands speak `--json`, and a `not_found` exits 3 as the server's
  does.
- **Christmas.** From December 1 to January 6 the app dresses up: a penguin
  in the sidebar, lights on the title bar, snow, fireworks on New Year's Eve
  and New Year's Day, the Kings' star on the night of January 5, and a hat
  on the tray icon. Settings > Appearance > Special mode chooses it at any
  time.
- **Sign in to Hoard One with Discord, GitHub or Twitch**, besides Google and
  email. And when a device you haven't used before signs in to your account,
  Hoard One sends an email saying so, with a link to stop those emails.
- **Sign in to the panel through your identity provider.** Behind Authelia,
  Authentik, oauth2-proxy or another authenticating reverse proxy, set
  `panel.trusted_header` (for example `"Remote-User"`) and the panel opens
  without a password: `POST /panel/auth/proxy` trades the header for an
  ordinary browser session. The header counts only from a peer in
  `server.trusted_proxies` (header login refuses to start if that list is
  `any` or empty) and only when it arrives once. Everything else is opt-in:
  matching names without minding case, creating accounts on first sign-in,
  admin rights that follow a group, short sessions that renew through the
  proxy, turning the password form off, and a logout page to send people to.
  Accounts can now be created without a password (`hoard-admin user create
  --no-password`, or a blank password in the users tab while header login is
  set up), and usernames may contain `@` and `+`.
- **Sign in to the panel with OpenID Connect.** No proxy needed: set
  `[panel.oidc]` with your provider's issuer and a client id, and the sign-in
  page gets a "Sign in with ..." button for Authelia, Authentik, Keycloak,
  Google or any other OpenID Connect provider. The authorization code flow
  with PKCE, ID tokens checked against the provider's published keys, and the
  same opt-in account options as the header login: matching without minding
  case, accounts created on first sign-in, admin rights from a groups claim.
  The first sign-in links the account to that person at the provider, and
  from then on nobody else gets in under its name, even with the same
  username there (`hoard-admin user unlink` frees it). Accounts named by
  `email` need the provider to say the address is verified.

### Changed
- **Unlinking a device signs it out of Hoard One.** Removing a device from
  your account let it go on syncing until its session ran out; now its session
  ends at once and it has to sign in again. The app also stops renewing a
  session the server has ended, which left an unlinked machine retrying with a
  dead token for about a minute.
- **The Panel and the Library show games a page at a time, and draw less.**
  With a thousand games the Library drew at 10 to 15 frames a second on Linux,
  where WebKitGTK paints on the CPU with NVIDIA drivers (#105). Pages hold 36
  tiles, the first one the pager, and coming back from a game's history lands
  on the page it was on. Covers load only near the screen, the blurred
  background behind a wide cover is made once in Rust, card shadows no longer
  animate, the "uploading" pulse runs only while something uploads, the clock
  ticks once a minute unless there is a countdown, and if WebKit's renderer
  dies on Linux the window reloads instead of staying blank.
- **A new icon,** with rounded corners, in the app, the tray, the installer
  and the menu. An update puts it over the old one in the menu of an AppImage
  install and on Windows shortcuts.
- **The "Free up space" dialog on Hoard One opens in about three seconds**
  instead of fifteen or more, and the Panel asks for it less often.
- **The game catalogue is updated** to 30 November 2026, 22,250 entries.
- **The per-IP rate limit only believes `X-Forwarded-For` from a trusted
  proxy.** Without `server.rate_limit.client_ip_header` it took the leftmost
  `X-Forwarded-For` entry from whoever sent it, so a client changing it on
  every request was never limited, and one writing someone else's address
  used up that person's limit. It now finds the client the same way as the
  panel's login throttle: the header counts only from a peer listed in
  `server.trusted_proxies`, and otherwise the connection's own address does.
  A reverse proxy that reaches the server from another address (a Docker
  container, another box on the LAN) and is not listed there now puts all of
  its clients into one bucket; the server logs a warning the first time it
  sees that. The reverse-proxy section of the self-hosting guide shows what
  to add, Docker included. Hoard One is unchanged: it keys on
  `fly-client-ip`.
- **The Panel gets every game's version count in one request.** It asked once
  per game, a thousand requests at once for a library of a thousand games.
  Self-hosted servers already sent the count with each save and the app uses
  it now; a server that can't answer in one is still asked game by game.
- **The email saying your storage is full comes once a week** while backups
  keep being refused, instead of only once. A link in it turns the repeats off,
  leaving one email each time you run out of room.

### Fixed
- **The app froze on its first scan with a network drive attached.** The
  window asked for the Steam libraries while the sync service was sweeping
  the same NAS, and waited on it. The window now asks the service, every
  drive is swept on its own with a 20-second limit, and NAS recycle bins
  (`#recycle`, `@eaDir`) are skipped. Network drives are still searched.
- **A new PC could overwrite a self-hosted save as if it were newer.** Its
  first upload of a game that already had versions became the next version,
  and the other PCs downloaded it over their progress, parking theirs in
  the conflict copies. The server now treats it as starting from nothing,
  the way Hoard One already did.
- **"Backup in 0s" stayed on screen.** When a backup found nothing to upload
  the app never heard back. And "this device v7, cloud v9" could stay
  forever after a restore that found the files already identical, and come
  back after a restart.
- **Saves in the exact folder the catalogue names were missed.** A
  catalogue folder whose name doesn't sound like saves was dropped, and a
  path ending in a store user id climbed one folder too high, so those games
  needed a folder picked by hand. `**` in a catalogue path now also matches
  no folder at all, and a folder the catalogue tags as both config and save
  (a campaign kept in `.cfg` files) is backed up and restored as a save.
- **A version taken one folder up or down is no longer restored.** Restoring
  it nested a copy of the save inside itself; automatic and manual restores
  now refuse it.
- **Restoring with a safety copy failed on Hoard One** with "non-fast-forward
  (head N, base 0)" on any game with history, before anything was downloaded.
  The safety copy now goes up on top of the latest version, and in manual mode
  the restored files are backed up after it, so another device doesn't pull
  the safety copy as the newest.
- **Games under Proton and Wine are recognised while they run.** On Linux the
  system names Wine's own loader as the executable of every Windows program,
  and Hoard never takes that loader for a game. So a Proton game read as
  running only when its `.exe` was on the save's list of processes, and the
  list of running processes to pick from left it out. Hoard now finds the
  game's `.exe` among the files Wine has loaded and matches it by name, folder
  and catalogue entry like any other game. Wine's and Proton's own programs,
  and the Steam runtime's, stay out.
- **Process names longer than 15 characters on Linux.** Linux keeps only the
  first 15, so `hollow_knight.x86_64` ran as `hollow_knight.x` and never matched
  a longer name from the catalogue. Hoard takes the whole name from the
  executable, and names already saved cut short still match.
- **Games named like a program are no longer taken for one.** The list of
  programs that are never games matched them anywhere in a name, and 275 of the
  catalogue's 31,076 game executables fell to it, `Steam Marines.exe`,
  `Waylanders.exe`, `horrorwine.exe` and `bravehand.exe` among them. It now
  names the programs themselves, which leaves 24, 16 of them installers.
  Inside a game's Steam folder an executable named exactly like a program, such
  as the game Chrome's `chrome.exe`, counts as the game. And macOS's own
  programs in `/System` were never filtered out: the check compared a
  lowercase path with an uppercase folder.
- **System processes taken for games.** Busy background programs on Linux
  (`udisksd`, `snapd`, `apport`, `unattended-upgr`) and a few others could
  read as a game running.
- **Steam emulator folders taken for games.** Folders such as `RUNE` or
  `CODEX` in `Public/Documents/Steam` hold an emulator's bookkeeping for every
  game it runs, and one could be offered as a game of its own and backed up
  over and over. Only the numbered folders inside are read as Steam games now,
  their `.ini` and `playtime.txt` bookkeeping doesn't count as a save, and the
  container itself can't be tracked, inside Wine and Proton prefixes too.
- **A game found twice on disk no longer reads as certain.** Two finds from
  scanning the disk, in two prefixes or for two users of one, raised a game to
  high confidence as if a launcher had vouched for it. Only a launcher does
  that now.
- **Saves in a subfolder, and folders of screenshots.** A folder whose saves
  sit in a subfolder such as `autosave/` could be dismissed as holding only
  logs or images, and a folder of screenshots could be taken for a save
  because a game wrote to it while it ran.
- **The warning that one tracked folder copies another** could pair two
  different games that only shared a name. They have to sit side by side, or
  one inside the other, now.
- **Busy system programs no longer start a scan.** A root process whose
  executable can't be read, such as `dpkg` or `postgres`, counted as a heavy
  game starting. Catalogue patterns match without minding case and stop after
  a bounded number of folders, and what Hoard learns about running programs is
  written whole and at most every 15 seconds per save.
- **Electron games no longer offer a bare browser profile as the save.** A
  game built on Electron keeps Chromium's files in its folder, and when the
  folder held nothing else it was offered as the save. Hoard now offers the
  folder inside the profile that holds the save when there is one, stops
  putting a bare profile forward, and leaves Chromium's own state (`Local
  State`, `Network Persistent State`, `TransportSecurity` and the like) out of
  the backup.
- **A backup could start while the game was still writing.** The check that
  runs every two seconds didn't wait out the pause Hoard leaves after a write,
  so a save could go up halfway through a burst of writes. It waits now; "Back
  up now" doesn't.
- **Three backups in a row every ten minutes.** With a game saving without
  pause, the limit on bursts reset when its ten-minute window ran out and let
  three uploads through back to back. It carries on across the window now.
- **A save could stop backing up until the service restarted.** After too many
  conflicts in a row, or with the engine's queue full, the end of a backup
  could go missing and the save stayed marked as uploading.
- **Updates waited on the wrong upload, or skipped one.** The service counts
  the transfers in flight per save, so a repeated or unmatched end no longer
  lets an update replace it during another save's upload.
- **On Windows, a file the game holds locked** no longer goes up mid-session,
  and a tracked single file is matched without minding case. When one tracked
  folder sits inside another, a change goes to the inner one.
- **A file that couldn't be read is picked up later.** If a file was locked or
  unreadable during a backup, the version went up without it, and as its size
  and date didn't change it was never read again. Hoard now keeps checking it
  until it can.
- **A save whose id on this computer differed from Hoard One's** logged "cloud
  save id diverged" on every backup. It is linked to Hoard One's id, matched
  by game and label, and saves not uploaded yet are left alone.
- **Temporary upload files** get names of their own and are removed when an
  upload fails.
- **Saves get through when Hoard One's storage can't be reached.** Some
  internet providers stop routing to the storage that keeps Hoard One's saves
  for hours at a time while everything else works, and every backup and
  download failed until it came back. The app gives that connection five
  seconds and, when it can't open one, sends the same request through
  `blobs.hoard.services` for the next five minutes, then tries the direct way
  again.
- **An account could go past its storage.** Backups finishing at the same
  moment were each checked against the same figure, so together they could go
  over the limit. Only the one that fits gets in now, and what the others
  uploaded is removed.
- **"Continue to sign in" could open nothing and say nothing.** On DroidDeck,
  SteamOS inside an Android app, no browser came up and the app gave no sign
  of it. The app now waits to hear whether the browser opened: if it didn't,
  it tries the phone's browser, and failing that shows the link to open by
  hand, also when the sign-in hasn't come back after 20 seconds. A browser
  started from the AppImage no longer inherits the app's GTK theme, input
  modules or X11 fallback.
- **Signing in from the AppImage on Linux.** The `hoard://` link that brings
  the sign-in back to the app is registered by the app itself, since the
  plugin that did it stopped before registering it inside an AppImage.
- **Sync on machines where systemd isn't running.** Having `systemctl` was
  taken for having systemd, so in DroidDeck's proot or a container the switch
  to sync in the background at login failed with a D-Bus error instead of
  saying it can't, and the unit it left behind passed for login start: after
  an update the engine stopped to wait for a restart that never came.
  `hoard sync start` and `restart` now start the sync anyway and say it won't
  come back at the next login. On DroidDeck the window's login entry goes
  through DroidDeck's own launcher, and the Steam Deck plugin starts the
  engine in Game Mode, where nothing else would.
- **A locked keyring on Linux could heat the machine.** On a PC that keeps
  Hoard running with nobody logged in, the app asked the keyring every
  minute for a session the service already had on disk, and each ask was an
  unlock prompt that failed and leaked a file descriptor in gnome-keyring
  until it spun at full CPU. The session on disk is used without asking, a
  locked keyring is noticed without raising a prompt, and a call that hangs
  no longer queues others behind it.
- **The window could crash on exit on Linux.** WebKit's renderer aborted
  while closing its graphics device as the app quit; it is now closed first.
- **Console windows flashing up on Windows.** Opening Settings, Hoard Setup
  and the service each started a command that showed a console for a moment.
- **Notifications and the tray menu in the system's language.** With no
  language picked in Settings, the service took it from variables Windows
  doesn't set and spoke English while the window spoke yours.
- **Arrows and controllers in the sidebar and History.** Enter on the sidebar
  no longer steps into the page, and Escape at the top of History goes back to
  the page and the card you came from.
- **`hoard login --token` with the service stopped left the app signed
  out**, asking to sign in while the engine synced.
- **`hoard --json` said 1 when the server could not be reached** from
  `whoami` and `snapshots list`. They now exit with 6, the code for network
  errors, like the other commands.
- **`hoard track` rejected long hand-typed names.** It made the game's id its
  own way, without the length cap the rest of Hoard uses.

### Security
- **Self-hosted: a save's label could reach outside its folder.** A label
  with `..` or an absolute path pointed a save's old folder anywhere, and
  deleting that save removed what was there, up to the server's whole data
  directory. Labels that leave their folder are now ignored for that, and a
  session whose expiry can't be read counts as expired. Update self-hosted
  servers.
- **Upload links on Hoard One can no longer overwrite a stored file.** The
  app sends the headers a link is signed with and reads "already there" as
  stored, so the server can give it links that only write a file that isn't
  there yet. Older apps keep the old links for now. When two devices upload
  the same file at once, the app records only what it stored itself, and
  Hoard One checks the doubtful ones against the bucket before confirming the
  version, so a file is never read back with the wrong compression.
- **Restores no longer use `tokio-tar`.** It could be made to read hidden
  entries from an archive through a PAX size header (RUSTSEC-2025-0111).
  Hoard now uses the maintained fork that fixes it.
- **`url` 2.5.9.** The earlier version could overflow the stack on a URL with
  thousands of nested `blob:` prefixes (RUSTSEC-2026-0592).

## [1.3.0] - 2026-10-25

Hoard Cloud becomes Hoard One and Pro can be bought as a single year. The
Steam Deck gets a Game Mode plugin, arrow-key navigation and detection for
games added to Steam as shortcuts. Uploads get faster and lighter, one file
can be pulled out of any old version without restoring it, and sync keeps
running on Linux machines that nobody has logged in to.

### Added
- **A Steam Deck plugin for Game Mode.** Gamescope shows no desktop
  notifications, so in Game Mode nobody could tell whether a save went up or
  failed. The new plugin for [Decky Loader](https://decky.xyz) shows a toast
  when a save is backed up, fails or is restored, and adds a Hoard panel to
  the Quick Access menu: whether the sync service is running, the latest
  events, a Manual Upload button and a switch that tells you when Hoard sees
  a game start or stop. It is not on Decky's store: each release carries
  `hoard-decky.tar.gz`, and `./decky-install.sh` inside it installs, updates
  or (`--uninstall`) removes it.
- **A year of Pro, paid once.** Next to monthly and yearly, Pro can be bought
  as one payment for twelve months that never renews. The account says when
  the year ends, an email reminds you 30, 7 and 1 days before, and once it
  ends Pro stays on for one more month on us before the account goes back to
  Free.
- **Download a version without restoring it.** History has a Download button
  next to Restore: it copies that version's files into a new folder (in
  Downloads unless you pick another) and leaves the game's save folder
  alone. For when you only want one file back out of an old version.
- **Move around the app with the arrow keys.** The arrows take you to the
  nearest button, switch or field, inside the open dialog when there is one,
  and Enter presses it. Ctrl+Up and Ctrl+Down scroll the page. Handy on a
  handheld, or with a controller that sends arrow keys.
- **Games added to Steam as shortcuts are found.** A game added to Steam by
  hand or by another launcher and run through Proton keeps its saves in a
  prefix named after the shortcut, which Hoard could not tie to any game, so
  it was offered with low confidence and automatic mode never tracked it.
  Hoard now reads Steam's shortcuts, and the games a launcher such as
  Unifideck installed, and gives those prefixes their game.
- **Halloween, from 24 October to 3 November.** Orange all over, a green
  title bar with a garland, a pumpkin logo and a spider in the sidebar.
  Settings can turn it off. Outside those dates the app looks as it always
  did.
- **Hoard-help can attach your server's log.** A self-hosted server now also
  keeps seven days of its log as plain text in its data folder, and an admin
  sending a report from Hoard-help can attach the end of it, with secrets
  taken out. It is off unless you switch it on in the report.
- **Notifications for downloads from the cloud.** Two new switches in
  Settings: one tells you when a newer version from another machine lands on
  this one (off by default), the other when a download keeps failing on the
  same version after its retries. That second one used to follow the backup
  failures switch, and starts with whatever you had chosen there.

### Changed
- **Hoard Cloud is now Hoard One.** Only the name changes: same server, same
  account, same Free and Pro plans, nothing to do on your side.
- **Faster, lighter uploads.** Small files go up sixteen at a time, files
  that did not change are no longer hashed again on every pass, and when the
  server offers it a large save file that changed a little uploads only the
  difference instead of the whole file.
- **Panel cards fit the screen.** Until you drag a size yourself, the Panel
  picks the card width that fills its row on that screen, small handheld
  screens included.
- **Hoard One learns which parts of the app get used.** Under the same
  telemetry setting as the error reports, the app notes when it is opened,
  when a copy is restored by hand and the steps through the Pro screens.
  Never with your own server, never your files. The setting's description
  says exactly this.

### Fixed
- **"Back up now" did nothing after a run of failures.** Once an upload had
  failed five times in a row the save waited ten minutes, and the button
  answered OK and waited too. A manual backup now lifts that pause, up to
  twenty times an hour per save. It never skips a limit set by the server,
  such as a full account or a "slow down".
- **The app opened and closed at once on some Linux handhelds.** On a few
  GPU and compositor pairs (seen on a Snapdragon handheld under KDE) the
  window died on its first frame with `Error 71 (Protocol error)`. The app
  now notices that error and opens through XWayland, or with simpler
  rendering, from the next start on. If you set `GDK_BACKEND` or the WebKit
  variables yourself, Hoard leaves them alone.
- **The AppImage would not open in sandboxes such as firejail.** Its folders
  came out readable by their owner only.
- **The app could show nothing in the Steam Deck's Game Mode.** 1.2.2
  stopped opening it through X11, and since then a Deck in Game Mode could
  get no window at all. Under gamescope it opens through X11 again, as it
  did up to 1.2.1.
- **The app sometimes switched to the system language.** After the window
  was rebuilt or reloaded, the language picked in Settings could lose to the
  system's. The one you picked wins now.
- **Sync stayed off on Linux machines where nobody had logged in.** The
  service starts at boot, before any login unlocks the keyring, so it could
  not read its session and waited for the app to be opened. When the service
  runs at boot it now keeps a copy of the session in a file only your user
  can read, and starts without the keyring. A keyring that is still locked,
  or whose prompt was dismissed, is tried again when you open the app. On
  image-based systems such as Bazzite, uninstalling gives you the
  `rpm-ostree` command instead of failing on `rpm -e`.
- **Changing a setting in History could freeze the window for a minute.**
  Every change reloads the sync service, which first asks the server which
  saves are archived, and for accounts with long histories the server took
  over 30 seconds to answer. The server answers in a few seconds now, the
  service only asks for the archived list, and it never waits more than
  three seconds: it goes by the last answer instead.
- **Pro could drop to Free for a moment at each renewal.** The subscription
  was checked at the exact renewal time, and the payment notice arrives a
  second later, sometimes minutes. In between the account fell to Free, with
  its goodbye screen and its storage limit. A renewal now has seven days to
  arrive.
- **"Change plan" could start a second Pro subscription.** It sent Pro users
  to the pricing page, where paying again opened another one. The server now
  refuses a new subscription while one is still being paid, and the account
  shows the one that is.

## [1.2.2] - 2026-10-13

### Added
- **What Pro is, inside the app.** Every Upgrade button opens a page in the
  app that puts Free and Pro side by side, monthly or yearly, with the same
  numbers and words as the website. The card form only opens from its
  Continue button. Until now the button went straight to the payment form,
  which answered "what is Pro?" with a request for a card.
- **An app downloaded on its own gets a proper install.** An AppImage, `.exe`
  or `.app` taken from the release page and opened without Hoard Setup ran
  with nothing recording it: the service never updated it, and the bare
  Windows `.exe` had no service to sync with at all. The first time it opens
  it hands its own file to Hoard Setup, which records it and puts the engine
  from the same release beside it, without downloading the app again. Once
  per machine.

### Changed
- **One installer, one Hoard per machine.** Hoard Setup is now the way Hoard
  gets onto a machine, updated and taken off, and the scripts and `hoard
  install` run the very same steps. The engine and the terminal live in one
  place only (`~/.local/bin`, `%LOCALAPPDATA%\hoard\bin`), and the app is a
  file Hoard Setup puts beside them: an AppImage on Linux, a plain `.exe` on
  Windows, the `.app` on macOS. Updates no longer ask for a password, so they
  apply on their own everywhere; the one prompt left is the offer to take an
  old `.deb` or `.rpm` off, once, and a no keeps it. The `.deb`, `.rpm`, NSIS
  and MSI packages are gone from the download page.
- **Installing or updating takes over from any older Hoard.** Up to 1.2.1 the
  app packages carried a second copy of the engine, and a machine that went
  through two installers could end up with the app on one version and the
  sync engine on another, for good. Now every install stops whatever Hoard is
  running, takes off what older releases left (the package, the old Windows
  folder, stray copies of the engine), starts the service from the new engine
  and checks that the engine answering is the version just installed. A
  package that needs a password is offered for removal the next time somebody
  opens the app, through Hoard Setup, once. Keeping it is fine: it stays the
  app, and the engine beside it goes on updating itself.
- **Uninstalling from Windows Settings removes everything.** The entry in
  "Installed apps" runs Hoard Setup now, which removes the app, the engine, the
  login task and the shortcuts. The old uninstaller only knew its own folder,
  and the sync kept running after it.
- **Dropdowns, covers and storage, redrawn.** Every dropdown in the app is
  Hoard's own now, with the keyboard and type-ahead, instead of the list GTK
  or Windows painted over the theme. A game with no cover gets a "Please
  stand by" card on the Panel and an outline in the Library. The storage
  figure says whether it is your server's or the cloud's, and the Panel's
  total is what the saves take up on this disk. Settings, under About, says
  how this copy was installed (Flatpak, AppImage, `.deb`…), which tells two
  installs on one machine apart.
- **The tour explains storage and sync.** New steps say why the two storage
  numbers differ (this disk holds the current version, the cloud keeps the
  history too) and what Sync does while a game is running. The first-run
  steps show where you are with dots.
- **Three exports a day on Hoard Cloud.** A fourth account export within 24
  hours is refused with `export_limit` and a time for the next one. A failed
  export doesn't count, and asking again while one is running still returns
  that one.
- **The Hoard Cloud rate limit keys on the real address.** It read the
  leftmost `X-Forwarded-For` entry, which the client writes, so a client
  changing it on every request was never limited. It reads the address the
  proxy saw now (`server.rate_limit.client_ip_header`, `fly-client-ip` on
  Fly). A self-hosted server behind a proxy that overwrites a header, such as
  nginx with `proxy_set_header X-Real-IP $remote_addr`, can use the same
  setting.

### Fixed
- **Hoard Setup no longer asks for an administrator on Windows.** Windows
  takes any program described as "Setup" for an installer and demanded
  elevation before running it, although everything it installs goes into the
  user's own folder. It now says so in its manifest and opens like any other
  program.
- **The install scripts no longer fail behind a shared address.** They read
  the latest version without GitHub's API, which allows 60 requests an hour
  per address, and they refuse a download whose checksum is missing instead
  of installing it unchecked.
- **The Panel could eat all the memory on Linux.** On WebKitGTK 2.54, the
  version the Flatpak gets on the GNOME 50 runtime, the frosted chips and
  buttons on the Panel made the page grow by about 280 MB a second until RAM
  and swap were gone and the whole desktop froze, with the Panel sitting empty
  and "loading" all along. Linux drops every backdrop blur now, as the sidebar
  and the cards already did for WebKitGTK's black rectangles, and the Panel
  holds at about 300 MB with the GPU still drawing it. Windows and macOS keep
  the glass.
- **The Flatpak broke the login entry on the host.** Every start of the
  Flatpak rewrote `~/.config/autostart/Hoard.desktop` on the host with
  `/app/bin/hoard-desktop`, a path that only exists inside the sandbox, so
  nothing opened at the next login; on a machine with the .deb as well, it was
  the native app's own entry that broke. Inside the Flatpak the window no
  longer registers itself: login start there belongs to "Sync in the
  background at login", through the desktop portal, and Settings hides "Open
  the Hoard window at login" and "Start minimised", which it can't honour.
- **The Flatpak no longer offers updates it can't install.** It showed the
  "new version" button like any other copy, and the button fetched Hoard Setup
  into the sandbox, where Setup refused to run. Flatpak updates the Flatpak.
- **Two Hoards on one machine no longer trade accounts.** A Flatpak and a
  native Hoard read and wrote the same keyring item, so signing in on one
  switched the account the other's service ran on while its files stayed put:
  a save added in the Flatpak went into one account's list, the engine
  watched another's, and it never uploaded. The Flatpak keeps its own item
  now and takes its session from the shared one once, only when it is the
  same account (a native Hoard signed into that account has to sign in
  again). The app also follows the account of the token the service lends
  it, so what it writes and what the service watches land in the same place.
- **Automatic mode respects what you take away.** Turning it on runs a
  detection pass at once, and each pass tracked again the games you had just
  stopped tracking, under a new id every time: one player removed the same
  17 games five times. A game you stop tracking or delete while automatic
  mode is on is remembered and left alone; adding it by hand brings it back.
  The service log says whether automatic mode is on and why each pass ran.
- **Detection takes less that isn't a save.** An Unreal game's `Saved`
  folder is taken only through its `SaveGames`, without the logs, crash
  dumps and shader caches beside it (2.9 GB for one game). A browser, AMD's
  and MSI's overlay tools and a few other helpers are no longer taken for
  games, and a running emulator is recognised as itself instead of as a game
  that shares its executable's name.
- **Signing in no longer hands over the previous account.** Signing out and
  back in with another account a few seconds after a token refresh gave the
  new session the old account's tokens, and the service ran on that account
  until the next refresh, 45 minutes later. Right after every sign-in the
  engine also started twice, and the second start cut the first sync short.
- **The sign-in tokens no longer reach the log.** The `hoard://` link the
  browser hands back carries the session's tokens, and the app wrote the whole
  link to its log, which travels with diagnostics and with Hoard-help
  reports. Only the scheme and path are logged now.
- **A crafted sign-in link can't send the session elsewhere.** The web
  sign-in passes the session to the app at `http://127.0.0.1:<port>`, and the
  port came from the link unchecked: `?port=1@example.com` would have
  delivered it to another host. Only a bare port number is accepted now. The
  page also waits longer for the session: it says it is still working after
  10 seconds and that something went wrong after 20, and still delivers a
  session that arrives late.
- **AppImageLauncher no longer stops Hoard at login.** With AppImageLauncher
  installed, every start of the AppImage (the login entry, a `hoard://` link,
  a relaunch after an update) brought up its offer to integrate the file
  instead of opening Hoard, and accepting it left a second launcher in the
  menu. The AppImage now says, inside itself, that it is not to be
  integrated: Hoard Setup already gives it its menu entry and keeps it up to
  date.
- **Signing in on SteamOS opened Discover.** From the AppImage, "Sign in"
  reached the stub `firefox.desktop` SteamOS ships to offer installing
  Firefox, even with the Flatpak Firefox installed. The browser is now picked
  with the session's own order.
- **The self-hosted panel's login throttle held behind nginx.** With a
  trusted proxy, the address was read from the left of `X-Forwarded-For`,
  which nginx's stock line leaves to the client. It is read from the right
  now: the last address one of your proxies vouched for.
- **macOS: a failed install no longer leaves the sync off until the next
  login.** Bringing the service back after a failed step asked launchd to
  restart an agent it had just unloaded; it loads it again now.
- **Hoard Setup on Linux minds its own user.** It counted another account's
  Hoard as this one's: it waited for it to close and reopened an app that had
  not been open.
- **Windows no longer asks about the app on every start.** The app copied out
  of Downloads kept its "came from the internet" mark.
- **`hoard upgrade` says when the install has to be moved first,** and points
  at `hoard install`, instead of reporting an update that was "not downloaded
  yet".
- **Escape in a dropdown no longer closes the dialog around it,** along with
  whatever had been typed in it.

## [1.2.1] - 2026-10-03

   Hoard now can send you emails, a new detection upgrade, removed hoard-screen,
   the new titlebar in windows now is in linux in this new version.

### Added
- **The service can write to you.** Hoard Cloud ships with transactional
  email now, sent through Resend, and dark until an operator turns it on: with
  no `[cloud.email]` in the config nothing is sent and the same news still
  reaches the app. Five situations mail the account — a cleanup that started
  deleting old versions, an account out of space, a save over its cap, an
  archived save about to be deleted, and every device on the plan taken — and
  the export is mailed too. Pro accounts get none but the export one. Each
  notice is sent once, on a row that turns the loop of retries into a single
  message; a cleanup notice repeats once a day while it is still deleting, and
  everything stops when the situation clears. Each email carries a mute link
  that silences that one notice for a fortnight, then expires on its own, and
  points at its own page on hoard.services in all eight languages.
- **Hoard Cloud enforces its device allowance now, one machine at a time.**
  The plan's device count (three on Free, Pro unlimited) was shown and kept,
  never imposed. It is imposed now, behind an opt-in switch
  (`cloud.devices_enforce` in the server config), because a refusal has to
  land in clients that explain it before the server starts refusing. A machine
  the account has already seen always gets through, whatever the count says; a
  never-seen fingerprint is turned away with `device_limit_reached` and a mail
  naming the machine the account is out of room for. Devices unseen for 90
  days are swept, which opens a slot and re-arms the notice. Self-hosted
  servers already pruned on the same 90 days.
- **Upgrading to Pro stays in the app.** The upgrade button — the same one in
  the sidebar and on the account page — used to open the pricing site and
  ask for a second sign-in. It now asks the server for a check-out tied to
  the signed-in account and opens it straight away, and the price (€1.99 a
  month, taxes not included) hangs off the hover where the wall of text used
  to sit. Abandoned check-outs land in the audit log as `checkout.requested`,
  by whom and for which plan, so a funnel that nobody finishes reads as a
  funnel instead of as buyers who never clicked.
- **The export emails of an install can be re-sent.** `hoard-admin
  resend-export-emails --finished-before <RFC3339> --dry-run` mails the
  exports that finished while email was off — eight of them, on six accounts,
  when mail went live on 19-sep-2026 — and a link that would die before the
  message is opened is left out.
- **The web sign-in asks whether you want offers.** Every service email ends
  with a pitch for Pro, and the law (LSSI art. 21) wants the refusal offered
  where the address is collected: a checkbox on sign-in, carried across the
  identity-provider round trip, and the working `/notices/no-offers` link at
  the foot of every message. Refusing silences the pitch only — the notices
  keep coming — and the refusal is stored as a date, when it was given, along
  with the token the footer carried.
- **The panel says when a folder is not a save folder.** A tracked folder that
  turns out to be a game's installation, an installer or repack, or a whole
  Wine prefix gets a banner saying which, with the save folders Hoard found
  instead and a button to switch to one. Picking a folder by hand gets the
  same advice before it is added, and an emulator's folder suggests the save
  folders inside it. The dialog also says when a folder holds only disc
  images, installers or archives (which would go up as they are), when it is
  a code project, and when it is empty. It advises and never refuses: a game
  that has not saved yet has an empty folder too. `hoard track --path` prints
  the same advice.
- **A warning when part of a folder is a link.** Hoard does not follow
  symbolic links inside a save folder (a Proton prefix links `z:` to `/`), and
  it used to skip them without a word, so whatever a link pointed to was left
  out of the backup with nobody told. The panel says so now, per game, and
  names the way out: track the folder the link points to. The links Wine lays
  in every prefix to its own drives (`z:` to `/`, `c:` to `drive_c`) are left
  out of the warning, since following that advice would mean tracking the
  whole disk; the ones out to your home, such as `Documents`, are not.
- **RetroArch states, and RetroArch the way EmuDeck sets it up.** Save states
  get an entry of their own, RetroArch States, apart from the in-game saves.
  Both are looked for where `retroarch.cfg` says (`savefile_directory`,
  `savestate_directory`) and not only in the default folders, which is where
  EmuDeck moves them, and the links EmuDeck lays from `~/Emulation/saves` into
  the emulator's own folders are followed, since they are its save roots.
- **Hoard-help: tell us from inside the app.** A page in the sidebar sends a
  bug report or an idea straight to the people who make Hoard, with
  screenshots, videos or any other files (dropped in, pasted with Ctrl+V or
  picked; up to 10, 90 MB each and 250 MB in all) and, if you tick it, the
  latest lines of the app's and the service's logs with your user name taken
  out of every path, which the page shows before anything leaves. A way to
  reply is optional; on Hoard Cloud an empty one means the account's email.
  It always goes to Hoard Cloud, whatever server the install syncs with, and
  it is the only thing a self-hosted install ever sends to us, only when you
  press Send. Reports are read by us alone and deleted with their files after
  90 days.
- **Delete a game from the panel.** Each card has a bin now, opposite the
  history button. For a game both here and on the server it asks where: *This
  machine* stops tracking it here and leaves the server's copies alone; *The
  server* deletes every version stored there, after a second confirmation,
  and stops tracking it here too. A game only on the server goes straight to
  that confirmation, and one only on this machine is offered *This machine*
  alone. The files on disk are never touched. The card says "Removing…" while
  it goes, and stopping tracking no longer waits on the service, which kept
  the button spinning for 10 seconds after the change was already written
  (in the Library too). The bell that promised per-game notifications in a
  future release is gone from the card.

### Changed
- **Your own title bar, on Linux too.** The bar the app paints for itself was
  a Windows thing; Linux drops the system bar now and shares the same one,
  with grips sized to the platform and the blur turned off where WebKitGTK
  would paint it as a black rectangle. Two ways back to the system bar: a
  switch in Settings, and under gamescope — where the app paints on top of a
  full-screen compositor that cannot float a bar of its own — the system bar
  stays automatically. macOS keeps its own window chrome and has no toggle.
- **A broken installer can be re-shipped without a new version.** A
  `reship` workflow rebuilds Hoard Setup from a release that already exists
  and swaps it in, installer, minisig and checksum — written for the Linux
  installer of 1.2.0, which panicked on its first frame while every other
  file in the release worked, and an identical app beside it.
- **The web moves under the pointer.** Hovering a nav item now leaves a glow
  trail and the icon pops or hops, tuned to match the desktop sidebar so both
  halves of Hoard feel the same under the cursor. The pricing cards say taxes
  are not included, and the check-out page says what the money is for, who
  handles the card (Polar, not Hoard) and that cancelling is one click away in
  the account.
- **A game's installation no longer goes up as its save.** On 26 September
  2026, 90 of the 3,125 saves on Hoard Cloud had a whole game installed inside
  them, and they made up 312 of its 391 GB. When the catalogue names a single
  save file, Hoard tracks the folder that holds it, and that folder was
  sometimes the installation. A folder that is an installation now backs up
  the catalogue's save files plus whatever does not look like the game itself;
  an installer or repack is skipped; a Wine prefix leaves Windows' own folders
  out. Detection stops offering installers, prefixes, and installations it
  knows no save pattern for. Run over 3,354 real saves before shipping, the
  filter took out nothing a save needed. A version uploaded before the filter,
  with the installation in it, restores the same way: the saves are written
  and the game is left alone, so a restore can no longer put an old
  executable over the one installed.
- **One game tracked under two names on two machines now syncs.** A name
  typed by hand stayed as typed, so one machine's `cd` and another's
  `crimsondesert` (or `dispatch` and `dispatch-2025`) were two saves of the
  same game that never synced with each other. Names are matched to the
  catalogue's now, and in automatic mode the twins join: by a rule both
  machines apply the same way, one of them switches to the other's save
  through an ordinary restore, with conflict copies for anything the two
  disagree on. The save left behind keeps its history.
- **Wrapped, redrawn.** The recap and its shareable card drop the gradient
  headers, the halos and the coloured shadows, and hovering changes a border
  and nothing else. The dashboard loses its pulsing "Live agent watching"
  line, which said nothing the sidebar does not.
- **Detection telemetry keeps the folders you pick by hand.** When you track a
  folder that detection had not offered for that game, the detection report
  says so, along with what detection had offered instead, and the server keeps
  that pair for good instead of dropping it after 180 days with the rest of the
  report: it is a game's real save location, told by the person who knows it.
  It travels on the same diagnostics switch as before, with your user folder
  replaced by `<user>` before it leaves the machine.

### Removed
- **Hoard Screen is gone.** The in-game overlay is no longer built or shipped:
  its crate, its sidecar in every installer and its page in the app are out,
  and so is the Pro padlock in the app, which only ever guarded it. Updating
  over an older install deletes the leftover overlay binary. The Alt+H HUD,
  the service's live log over the game, stays. Pro keeps its 100 GB and
  unlimited devices.

### Fixed
- **A game whose manifest names whole files was never offered.** When a
  catalog entry points at files rather than folders, the folder that actually
  holds them was discarded on a name rule, so games writing a single save
  file — 1,918 of the 5,581 templates live under `AppData/LocalLow` — came
  back as installed but with nothing to back up, which is all of issue #10
  ("all my games in AppData\LocalLow are not being found"). A folder the
  manifest names save files in is kept as a save root now, unless it also
  holds foreign subdirectories where the file it named would be one of many.
- **Heroic and Wine prefixes on another disk went unseen.** Prefix discovery
  looked under the home directory, so a second disk full of games — or a
  Flatpak sandbox, whose `/var` is on its blocklist — did not exist for
  detection even when the drive was mounted inside it: issue #39, a Heroic
  prefix under `/var/mnt` on Bazzite. Prefixes are now searched on every
  mounted drive the engine already knows, including `/var/mnt` where the
  rpm-ostree distros keep them, a mount point is a root even when it has
  folders under it, and a prefix whose `drive_c` sits one level deeper under
  `pfx/`, the shape Heroic writes, is recognised instead of being named "pfx".
  The Flatpak opens `/var/mnt` too.
- **The Linux installer said nothing when you closed its password prompt.**
  pkexec exits with 126 when the prompt is dismissed, which read like any
  other failure. It has its own sentence now — the prompt closed before you
  could answer, try again — and the installer no longer panics before its
  first frame when the session needs D-Bus.
- **The web had accepted terms from the app alone.** Web sign-in sent the
  terms acceptance without a JSON content type, the server answered 415, and
  the failure was only logged: the 105 acceptances on file by 19-sep-2026
  were every one of them from the app. The header is explicit now.
- **A value could reopen an email's knots.** Offer sections were cut after
  the message was assembled, so a device or game name carrying the section
  markers could close an offer section early, or splice the reader's own
  opt-out token into a message. The cuts happen on the template before the
  values land.
- **A restore could leave a good save half overwritten.** Restoring by hand,
  with `hoard restore` or from the History page, wrote each file into the
  save folder and checked its SHA-256 afterwards. A download cut short, which
  Hoard Cloud's storage does now and then, left the folder part new and part
  old, and the files still downloading were cancelled. The version is now
  downloaded whole into a staging folder under Hoard's state folder (not
  `/tmp`, which is memory on Fedora and Arch), every file is verified, and only
  then is it placed. The files it replaces are kept first in the conflicts
  folder, and put back if placing fails halfway. While a restore runs, the
  sync service holds that save, so it cannot upload a half-written folder as a
  new version, and when it is done the restored folder becomes the next
  version instead of losing a merge against the cloud. A version uploaded from
  Linux with both `Save.sav` and `save.sav` is refused where case folds
  (Windows, macOS, a Wine prefix) rather than one written over the other. On a
  self-hosted server, an upload is written under a name of its own and renamed
  once verified, and a commit can no longer reuse a file the trash purge is
  removing, which used to leave a version that committed fine and could never
  be restored. Ctrl+C during `hoard restore` cancels it and clears its
  staging folder; only the brief moment of placing files waits for it to
  finish. Reported privately by ProveCore.
- **Deleting a save on Hoard Cloud could leave its space counted.** The space
  was released file by file inside the request, the app gives up on a request
  after 60 seconds, and whatever was not released by then never was. Ten Free
  accounts carried about 3.8 GB that no longer existed, one of them 945 MB of
  its 1 GB from a single save it had deleted. The accounts were corrected on
  27 September 2026, and the release now happens in one transaction, apart
  from the request. Deleting the last version of a save, which answered 500,
  works too.
- **Deleting a save on a self-hosted server never gave its storage back.** The
  rows went, the stored files stayed on disk and in the quota. Deleting a save
  releases them now, and a pass at start-up and once a day recounts every
  file's references and removes what nothing uses, a week after first finding
  it unused and never anything less than a day old. Installs already carrying
  leftovers mend on their own. `[retention] repair_refcounts = false` turns the
  pass off, and `hoard-admin storage status` shows what it found.
- **A disk that moved to another machine read as a deleted save.** On a Steam
  Deck and an Ally X, both on Linux, sharing a microSD card and an external
  drive, the machine without the disk took each missing folder for a deleted
  one and tried to restore it under `/run/media`: 72 failures across 8 games,
  each with its own notification, and every attempt downloaded the save before
  failing (a 1 GB one, 8 times in 27 minutes). When the disk a folder lives on
  is not mounted, or its Windows drive letter is missing, the restore now
  waits without a word, and the destination is checked for writing before
  anything is downloaded. A restore that leaves a folder empty no longer
  retries every hour for ever; it stops until a new version arrives. And a
  network that is down, as it is for a moment after waking up, no longer
  raises a failed restore for every save during its first hour.
- **Steam on Linux passed for a game.** The `steam` process was missing from
  the list of programs that are not games, and the catalogue names `steam` as
  a launcher of one game, so on Steam Deck and Bazzite folders of Splasher,
  Valheim and others were put down to "Stygian: Reign of the Old Ones".
  Launcher names shared by many games no longer point at any one of them.
- **Another tool's backup folders were offered as saves.** A folder of copies
  made by Ludusavi (a `mapping.yaml` beside `drive-N` folders) holds a game's
  files in that tool's layout, and restoring it anywhere writes nothing a game
  reads. One account downloaded seven of them about once an hour: 999
  downloads and 11 GB in 32 hours. The automatic scan leaves them out now;
  picking one by hand still works.
- **Restoring into a Wine prefix could miss the file the game loads.** Under
  Wine `Savegame.sav` and `SaveGame.sav` are one file, and on Linux they are
  two, so a restore wrote the synced save next to the one the game used and
  the game kept loading its own (Silent Hill: Townfall on two Bazzite
  machines). Inside a prefix, a restore now reuses whatever spelling is already
  there.
- **The command line ignored a Hoard Cloud sign-in (#40).** After `hoard login`
  with Hoard Cloud, `hoard save list` answered "not logged in" and `hoard
  status` went looking for a server on `localhost:12421`: the one-shot commands
  had been written for a self-hosted server and only knew its token. They
  follow the same session as `hoard track` now. `save list` and `save show`
  read the account's saves, each with a `state` (`synced`, `backup_only` or
  `archived`) and the size of its latest version; `backup`, `restore`,
  `snapshots`, `devices` and `whoami` work against either kind of server;
  `games` searches the local catalogue; `status` checks the server you are
  signed in to; and `save pause`, `resume`, `preset`, `path`, `untrack` and
  `scan` stop editing the self-hosted context, which is why they answered
  "isn't tracked". Hoard Cloud keeps no trash, so deleting a version there is
  final, and the command says so before it asks. Under `--json`, having no
  session at all is `no_session` with exit code 2.
- **Emails could name a game by its id.** The first run of the notice for a
  save over its cap put four ids in subject lines where the game's name should
  have been. The name now comes from what the app declared, then from the
  save's row, and failing both the email says "one of your games".
- **Dates followed the system's language instead of the app's.** An English
  interface on a Spanish desktop printed "domingo, 21 de septiembre" between
  English sentences, and relative times kept the language the screen was first
  drawn in. Dates and times now follow the language picked in the app, with
  English written day first, as the rest of the app does.
- **Windows: a read-only save could not be restored.** Some saves are marked
  read-only, by their owner or by a launcher guarding them, and Windows will
  not replace a read-only file: every restore of one failed with "access
  denied". The mark is lifted for the swap and put back afterwards, so the
  save stays read-only. A game holding its save open stops the restore with a
  sentence saying why, and whatever had already been swapped goes back as it
  was.
- **Linux, installed from Hoard Setup: no menu icon, and no tray on a bare
  system.** The menu entry asked for an icon called `hoard` that nothing
  installed, so it showed blank; the entry now installs its own icon, and
  removing Hoard takes it away again. The AppImage carries the tray library
  and what it needs, so a system without it (a stock CachyOS, reported on
  Discord) gets a tray anyway, and the `.deb` and `.rpm` recommend the
  distribution's package.
- **A tracked Wine prefix walked the whole disk every few seconds.** Watching
  a folder for changes followed its links, which the backup never does, and
  inside a prefix `dosdevices/z:` leads to `/`. On Linux the watch ran into
  the first folder it could not read and failed, and it was tried again on
  every tick, walking the disk and logging two lines each time. A folder with
  links to directories is now watched one real directory at a time, none of
  them reached through a link, and a watch that fails waits ten minutes
  before the next try.
- **The self-hosting guide had no way through on Synology.** It fetched the
  files with `git`, which DSM does not ship, and Container Manager stopped on
  `Bind mount failed: '/hoard/config' does not exist`, because it does not
  create a mounted folder by itself. A Synology section now walks through it
  without `git`, starting with the empty `config` folder, both in the guide on
  GitHub and on hoard.services.
- **A self-hosted quota of 0 refused every upload.** The panel and the desktop
  app read 0 as no limit, and the server read it as zero bytes. It is no limit
  on the server too now, and the panel shows "unlimited" and says what 0
  means where the quota is set.
- **Log shipping could hammer a self-hosted server.** A self-hosted server
  asks its apps for their debug lines, and on a machine whose keyring kept
  refusing (as it can after the desktop hands its session to the service),
  reading the session for each batch logged a line, and that line was the
  next batch: 772 requests a second, cut to 20 by the server's limiter, for as
  long as the service ran. A batch turned away with a 429 was followed by the
  next one at once, at 86% of a core. Nothing logged on the shipper's own
  thread is shipped now, and a 429 or a 5xx makes it wait, as long as
  `Retry-After` says when the server sends one. Hoard Cloud asks for warnings
  and above, and was not affected.
- **A crash could leave the session file empty and stop syncing for days.** A
  Windows machine that hung on 29 September 2026 came back with an empty
  `cloud.toml`, and the engine stopped on it at every start, self-hosted
  session or not: nothing synced for four days. An unreadable session file is
  moved aside now and read as no file (the tokens are in the keyring too, and
  the next sign-in writes a new one), and session files are written whole,
  flushed to disk and only then put in place, so a power cut leaves the old
  file or the new one. On Linux and macOS they are created readable by you
  alone from the first byte.
- **`hoard restore --remember` uploaded what it had just restored.** A save
  new to the machine had no record of the version its folder held, so the
  service found a folder it had never synced and sent it straight back: an
  identical version under the next number. The restored folder is recorded as
  holding the server's latest version now. Restoring an older one still goes
  up as the next version, which is the point of restoring it.
- **A busy thread or a compiler could pass for a game.** Linux lists every
  thread as a task, so a busy `tokio-rt-worker` in some server was taken for
  a game, and compilers and build tools (`rustc`, `cargo`, `cc1`, `cl.exe`,
  `link.exe`, `ld`) burn a core for minutes and set off a detection scan on
  every build. Neither counts as a game now.
- **"The sync service is stopped" over a service that was running.** A
  deliberate restart, when the desktop hands its session to the service at
  sign-in or an update swaps it, reports the service stopped for a moment,
  and the panel put up the banner over a service that was already back. It
  waits for a stop to last three seconds now. And Settings, opened after
  signing in during onboarding, said "Loading…" for good where the server's
  version goes; it asks again.

## [1.2.0] - 2026-09-17

### Added
- **The size limit per save is yours to set.** Free stays at 1 GB by default and
  Pro at 10 GB, but the number is no longer fixed: there is a pencil next to
  "Per-save size" on the account screen, and it opens a slider that goes from
  100 MB to 1.5 GB on Free (Pro can lower its own from 10 GB). It exists for one
  shape of save the old ceiling handled badly: a single monolithic file that
  clears 1 GB on its own. Trimming a save like that to fit means uploading none
  of it, so the game with the biggest save is the one that never synced whole.
  The account still holds 2 GB in total on Free, so what changes is how you are
  allowed to spend the room you already had, not the room.
- **Hoard finds new games with the window closed.** Detection, automatic mode
  and the Ludusavi catalogue moved into `hoardd`, the sync service that keeps
  running when the window is gone. Until now a game installed while the app was
  closed went unnoticed until somebody opened it, and the catalogue refreshed
  only with the window up, which on a machine that runs Hoard from the tray or
  the terminal could mean never. The service runs the automatic pass every 10
  minutes (30 games in about 4 seconds on a real Windows install) and refreshes
  the catalogue once it is a day old, and the window asks it instead of loading
  a copy of its own, which was about 50 MB. The catalogue is also read one game
  at a time now: parsing the 17.5 MB manifest in one go peaked at 488 MB, and
  the service, which never exits, used to keep 125 MB of that for good.
- **The log viewer shows the sync service too.** Everything that talks to the
  cloud (token refresh, uploads, restores) happens in `hoardd`, which writes its
  own `hoardd.log`, and the viewer and its copy button read only the window's
  `agent.log`, so a bug report gathered with them could not show a failed token
  refresh. Both are merged in time order now, each line tagged with the process
  it came from, and Settings points at the logs folder instead of one file.
- **Windows: a title bar that belongs to the app.** Windows drew a light grey
  caption with square corners, which on a near-black window read as a strip of
  tape across the top. The app paints its own now, with minimise, maximise and
  close, and drags and resizes like any other window. If the system bar cannot
  be dropped it stays, so there are never two stacked. GNOME and macOS keep
  theirs.
- **`hoard restore --remember`.** `hoard restore --to <folder> --remember`
  keeps that folder as the game's home, the way `hoard backup --remember`
  already could, and the sync starts watching it straight away (with
  `--dry-run` it checks without writing anything). `backup --remember` takes
  effect without restarting the sync, too. Restoring from the History page
  follows the same rules, which closes a hole where it could take over a folder
  that belonged to another game (#34).
- **Uploads are compressed before they leave your machine.** Files go up
  compressed with zstd, to Hoard Cloud and to a self-hosted server alike, and
  restores bring them down compressed and unpack them locally, so less travels
  over the wire. Hoard tastes the start of each file first and sends anything
  already compressed as it is, and never compresses for a server too old to
  decode it. Deduplication still goes by the original content, so identical
  files are still stored once. `HOARD_UPLOAD_COMPRESS=0` turns it off.
- **The self-hosted panel says what to do about a forgotten password.** The
  sign-in screen now ends with the command that resets it:
  `hoard-admin user passwd <user>`, run on the server.
- **A star that opens Hoard on GitHub.** A small yellow star beside the
  activity toggle (in the title bar on Windows) opens the repository page in
  your browser. Starring needs a GitHub session the app does not have, so the
  star itself is given there. It hides when the sidebar folds into its icon
  rail.

### Changed
- **Free's transfer window goes from 3 GB to 5 GB per 15 minutes.** The window
  exists so one game rewriting its autosave cannot spend an afternoon's worth of
  bandwidth in a minute, and 3 GB was sized against a 1 GB per-save cap. With
  the cap movable to 1.5 GB it left room for a single upload and a half, so the
  second copy of a big save met a 429 for no reason anybody could see. Pro's
  15 GB is unchanged.
- **The window gives its memory back while it is hidden.** Closed to the tray,
  it used to hold on to everything it had drawn. On Windows the webview drops to
  its low-memory mode when hidden (the renderer goes from 25 to 6.7 MB and comes
  back in under 200 ms with its state intact). WebKitGTK has no such mode, so on
  Linux the webview is torn down after 10 minutes hidden (77 MB to 8) and
  rebuilt on the page you left, in about 90 ms, when you open it again. Covers
  are scaled to the size they are drawn at instead of decoded at 600×900: 25
  small icons went from 58 MB to 3. And the in-game HUD (Alt+H) is no longer
  built just to be hidden: it is prepared when a game starts.
- **Changes from your other devices arrive through Hoard's own server.** The
  near-instant push used to come from the database host watching the `saves`
  table, and it had nothing left to watch once the database moved (17 September
  2026). The sync service now keeps one connection open to `GET /v1/events` on
  the Hoard server, which sends a frame the moment another device of the account
  commits a version, and the save is pulled within about a second, as before.
  Every reconnection starts with a catch-up pull for whatever landed while it
  was not listening, and a server without the stream is left to the one-minute
  poll. Self-hosted servers already had this stream; Hoard Cloud has it now.
  The Eye panel's device list and the bell are no longer pushed and refresh once
  a minute. Older versions keep syncing, on that one-minute poll.
- **A visual refresh across the app.** Hoard has one look now, the dark one:
  the Quartz and Auto themes are gone, and the gem you pick tints the greys and
  the surfaces as well as the accent, where a ruby or a sapphire used to sit on
  greys that still leaned green. The cards no longer lean under the pointer and
  the background has a single finish, so "Depth on hover" and "Atmosphere" left
  Settings, whose "Themes" section is "Appearance" now. The sidebar's icons move
  when what they stand for changes (the bell rings, the sync arrow turns, a
  scroll unrolls) and the settings icon is a vault door that rolls away when
  you point at it. Your email is masked everywhere it shows, the account page,
  the settings card and the sidebar, because that is what ends up in a
  screenshot or a stream; one eye reveals it in all three at once. The plans
  screen is gone: its prices and limits had drifted from the real ones, so a
  padlocked feature now opens its own page, where the one-week trial starts or
  the lock is explained, and the plans live on hoard.services. Scrollbars are
  thin and translucent instead of the system's wide light strip on Windows, and
  changing the interface scale (the slider, Ctrl + wheel, Ctrl +/-/0) flashes
  the new percentage in the corner.

### Fixed
- **Opening the window took the sync service out of login start, and stopped
  it.** On a machine set up from the terminal, `hoard sync start` installed the
  service and it came back after a reboot; then opening the app once left it
  gone, and gone after the next reboot too. The app kept its own copy of "start
  at login" and pushed it onto the service at every launch. Reaffirming it *on*
  was a harmless rewrite, so nobody noticed that reaffirming it *off* ran
  `systemctl --user disable --now` and deleted the unit: opening a window did
  what `hoard sync stop` does. It read "off" because a `prefs.json` written
  before that field existed answered "off" to a question it had never been
  asked, and because the switch, once off, was never written again.

  Whether the sync starts at login is no longer a preference anybody keeps a
  copy of. It is whether the service is registered, and both halves of Hoard
  read and write that same registration: a switch of its own in Settings, and
  `hoard sync autostart` in the terminal. The app's own entry went back to
  meaning what its label says, which is that the window opens at login.

  Taking the sync out of login start no longer stops the sync that is running
  either, on any of the three platforms. `systemd` can say that in one word;
  `launchctl bootout` and the Task Scheduler cannot, so there the service is
  brought back the way a client brings it up. Stopping it now is still
  `hoard sync stop`, which says both things and means both.
- **Windows: turning on sync at login could leave you with no sync at all.**
  When `hoardd` was reachable only through `PATH`, the scheduled task was
  written with its bare name, and the Task Scheduler does not search `PATH`: the
  task failed at every logon with `0x80070002`. Turning the switch on had
  already stopped the running sync to hand over to that task, so the machine was
  left with none. The task gets the full path now, and if the service does not
  take over, or does not come back after a restart, the sync that was running
  is brought back up.
- **Windows kept the Cloud session in a file instead of the Credential
  Manager.** The Credential Manager caps a secret at 2,560 characters and an
  access token plus its refresh token do not fit, so on every Windows machine
  the session fell back to the file for its whole life. The refresh token, the
  long-lived half, goes into the Credential Manager now, and the access token,
  good for an hour, stays in the file.
- **Windows: the window could go black and stay black.** Reopening the app
  right after quitting it from the tray could leave a window that painted for an
  instant and then went black, title bar included, until you quit again. The
  webview's engine process had died, and WebView2 does not restart it on its
  own: every update the app sent it failed with `0x8007139F` while `hoardd` went
  on syncing behind a dead window. The app now notices the engine dying and
  brings the window back by itself, a reload when only the page's renderer went
  and a rebuild when the whole engine did (about 70 ms), and a window that was in
  the tray stays in the tray. After three recoveries in ten minutes it stops
  trying rather than rebuild in a loop, and the log says which process died and
  why.
- **"Sign out" left a Hoard Cloud session behind.** The buttons on the
  dashboard and in the tray only closed a self-hosted session, so a Cloud user
  who pressed them got the sync stopped, a toast saying it was done, and their
  session still on disk. One user spent an hour trying to sign out of a stale
  token that way. Every sign-out button now closes both sessions, whichever is
  open, without a network call, so it works offline too, and the tray asks
  before doing it.
- **One network hiccup could cost an hour of "token rejected by server".** The
  session renews every 45 minutes and a token lives about an hour, so a renewal
  that failed on a bad connection waited out the full 45 minutes, and
  everything in the gap came back 401 until the next attempt healed it without
  a word. A failed renewal is retried after 1 minute, then 5, then every 15, and
  the log says why it failed instead of only naming the URL it failed on.
- **The upgrade link in quota errors led nowhere.** The `upgrade_url` in every
  402, and in the 413 for a save that is too large, pointed at
  hoard.services/upgrade, which has never existed. It points at /pricing now.
  The app never followed it, but self-hosted admins and scripts reading the JSON
  did.

## [1.1.6] - 2026-09-03

### Added
- **The app itself now ships for ARM.** The core tarball (`hoard` + `hoardd`)
  has been built for `linux-aarch64` and `windows-aarch64` for a while, but the
  desktop app was x86-only, so an ARM handheld or an ARM SteamOS device got the
  terminal half of Hoard and nothing else. The release now carries an ARM64
  `.deb`, `.rpm` and AppImage for Linux, and an ARM64 installer for Windows.
  Both build on native runners, and ARM Linux joined CI so an aarch64 build is
  no longer first attempted on a tag. The download page picks the right
  architecture for you and lists the rest; the in-app updater already refused to
  install a bundle from the wrong architecture, and now finds the right one.

- **Hoard can be installed and updated as a Flatpak.** A
  `services.hoard.saves` manifest builds the same `.deb` this repository
  already builds and unpacks it into the sandbox, rather than compiling Rust
  and the frontend a second time. Two things a sandboxed install cannot assume
  got their own path: starting at login asks the desktop portal instead of
  writing a systemd unit nothing would read, and the credential store falls
  back to an encrypted file when the sandbox cannot reach the session's secret
  service. The updater already knew an install like this cannot replace itself
  and leaves new versions to whichever remote it came from. The manifest and
  the store listing live in the repository now; the Flathub submission itself
  is the next step, so this is a Flatpak you can build and install, not yet a
  Flathub entry.

- **Windows, Linux and macOS get a real installer, called Hoard Setup.** It is
  drawn with Slint rather than a webview, since an installer is the one thing
  that has to run before WebView2 or WebKitGTK exist to run anything else, and
  it speaks the same eight languages as the app from translations compiled into
  the binary. It decides nothing on its own: which components a machine wants,
  which release asset matches it, and how each package is fetched, verified and
  applied all stay in the same code `install.sh`, `hoard upgrade` and the
  in-app updater already go through. A machine that already has Hoard is
  offered update or uninstall instead of a second install. A few details it got
  right only by being run on a real machine: the taskbar icon is embedded
  rather than left blank, the window opens centred on whatever monitor it
  actually landed on, and the close button sits a hand's width from the top
  right corner instead of exactly where an aimless click lands. The download
  page leads with it now, ahead of the per-platform packages.

- **Accounts are managed from the web panel.** Creating a user, renaming one,
  setting a password, deleting an account and issuing a device token were all
  `hoard-admin` subcommands, so on a NAS the second person to use the server
  meant opening the container's console. The Users tab does all five now. The
  irreversible one asks you to type the name, and shows how much it is about to
  delete before you do: an account's saves go with it.
- **A device token can be issued from the panel.** The container prints one for
  the first PC on first boot; every PC after that needed a shell. The token is
  shown once — only its SHA-256 is stored — with a copy button that falls back
  to selecting the text, because `navigator.clipboard` does not exist on the
  plain-HTTP origin a NAS panel is reached over.

- **A save's history says what actually changed now.** Each version carries
  which file inside the folder changed and by how much, chosen from the newest
  file that both changed and looks like real player data rather than a rotating
  autosave slot, so `world 47.zip` no longer hides behind `_autosave1.zip`. The
  history page groups versions by day with that day's playtime, leads each row
  with the save's own name instead of a size and a timestamp, and cleans that
  name of the ids and markers games bury in it, so The Universim's `murray
  heath_31852938(m)` reads as `murray heath`. It is derived once on the server
  for both deployments, which also backfills versions a self-hosted server
  accepted before this shipped. `hoard snapshots list` gains a SAVE column.

- **A broadcast message can carry more than one button.** The bell's messages
  carried a single action link, so a message that wants to point at both the
  repository and a way to support it had nowhere to put the second one. A
  message can carry a short list of buttons now, each naming an icon from a
  fixed vocabulary the app owns, so an unrecognised name falls back to a plain
  button instead of taking the bell down. A message can also target a single
  account rather than everyone, which is what makes it possible to see a new
  message rendered for real, with its real buttons, before it goes out to
  anyone else.

- **The CLI can be driven by a script, or by an assistant, without guessing.**
  `--json` on the commands that support it prints one envelope on stdout and
  nothing else, with a stable `error.code` and an exit status grouped by what
  the caller should do about it: wait, ask the user, or give up. The new `hoard
  doctor` checks every tracked save against mistakes Hoard has actually shipped
  before, a folder that no longer exists, a backup mirror tracked instead of
  the real save, a row named after an installer, and prints the exact command
  that fixes each one; it reads only local state and changes nothing itself.
  `hoard agents --skill` prints a skill file that teaches an assistant the
  commands, the safety rules around `restore` and `delete`, and how to tell it
  has gone stale against a newer Hoard.

- **The self-hosted server image also publishes to Docker Hub.** Every release
  has published a multi-arch image to GHCR since 1.1.4; the same job now
  mirrors it to Docker Hub for anyone who would rather pull from there.
  Nothing changes for an existing GHCR pull.

### Fixed
- **The download page offered files no release had.** Hoard Setup and the ARM
  bundles are newer than the page that lists them, and every link was built from
  the naming convention rather than from what the release actually publishes —
  so the buttons pointed at `HoardSetup-x86_64.exe` on a release whose newest
  asset is `Hoard_1.1.5_x64-setup.exe`, and a download that 404s wearing a
  plausible filename looks exactly like a broken site. The page now lists a file
  only when the release names it, so each of those rows appears by itself on the
  first release that carries it, and nothing on the page is a guess.

- **On Debian 12, Ubuntu 22.04 and Mint 21 the engine and the terminal could
  not start at all, and the installer said it had finished.** One release
  shipped `hoard` and `hoardd` at two different glibc floors, and which one you
  got depended on how you installed: measured on the published 1.1.5
  artifacts, the pair inside `Hoard_1.1.5_amd64.deb` needs GLIBC 2.34 and the
  pair inside `hoard-1.1.5-linux-x86_64.tar.gz` needs 2.39. The desktop
  workflow has always built on 22.04; the core one was on `ubuntu-latest`,
  which is 24.04 now. The whole 2.39 floor is two symbols, `pidfd_spawnp` and
  `pidfd_getpid`, which std links whenever the headers offer them, and nothing
  in the source asks for either, so pinning the runner drops the floor with no
  code change. The tarball is the half everything else reads, since
  `install.sh`, `hoard upgrade` and Hoard Setup all take it, and it failed
  quietly: `install.sh` runs `hoard install` behind a `|| warn` and exits 0,
  and Hoard Setup ignored the result of `autostart::install`, so both reported
  a finished install over binaries that could never run.

- **The AppImage could reach nothing at all on SteamOS, Bazzite and other
  Arch-derived systems.** Every HTTPS call died with `certificate verify
  failed`, the error naming a `stat(/usr/lib/ssl/certs)` nobody asked for: TLS
  went through the OpenSSL of the machine that builds the release, which carries
  Ubuntu's cert-store path baked in, and the AppImage bundles that library and
  travels. Nothing lives at `/usr/lib/ssl` on an Arch base, so the app had no
  root certificates and no way to say so. TLS is rustls now, with the Mozilla
  roots compiled into the binary — no path on disk to get wrong — and the
  system's own store still read on top, so a self-hosted server behind a private
  CA keeps working. The `.deb` and the tarballs were never affected.
- **Self-hosted clients never auto-pulled a save that was ahead on the server.**
  After ADR 0021 the engine only restores when `cloud_ahead` is true (or the
  folder is empty). That flag is fed from a head cache the cloud poller fills
  via `/v1/cloud/sync`. Self-hosted skipped that observation entirely, and the
  SSE `force-restore` nudge ignored the event's `version_num`, so a non-empty
  folder stayed stuck on the local version. The engine now lists `/v1/saves`
  on the same cadence as cloud, and a `save` SSE frame merges that version
  into the cache before reconcile.
- **Deleting a user left every byte of their saves on disk.** `hoard-admin user
  delete` removed `data_dir/<user_id>`, a path nothing has written to since the
  content-addressed store landed, and reported success. The blobs and chunks are
  now deleted through the storage backend, driven off the index and before the
  row cascades away — which also means it works on an S3-compatible bucket,
  where there was no directory to remove and the objects stayed for good.
- **`hoard-admin user delete` would delete the only admin.** The panel refuses
  to demote the last one, because the admin flag guards its own route and a
  server with zero admins needs a shell to come back. The command that runs on
  that shell had no such check, and would happily leave the server without one.

- **A save could go silently blind for weeks over one 409.** When a save's
  local id drifted from the one the server had for it, after a re-detected
  folder or a rebuilt state file, the server kept translating uploads by game
  and label and accepting them, but the client could no longer find itself in
  anything the server handed back: reconcile searched for the local id, found
  nothing, decided the server had no snapshots, and parked the upload for good.
  One Windows save stayed like that for two weeks. A 409 now arrives carrying
  the head version and the canonical id it was rejected against, and every
  lookup that used to search by local id goes through the same resolution, by
  id and then by game and label, that the server itself uses.

- **Uploads for a save whose cloud row had been deleted failed forever, with no
  way out.** A save that had existed on the server and was then dropped from it
  kept a local version number from its previous life. The next upload minted a
  fresh row at head zero, saw its own old number look newer than that, and got
  refused as a non-fast-forward; the refusal rolled back the very row it had
  just created, so the next attempt started from the same nothing and failed
  the same way, forever. A rejection naming head zero on a row with no version
  history is not a real conflict, since there is nothing for another device to
  have gotten ahead of, so it is accepted now as version one of a save whose
  history is genuinely gone. A client too old to get the fix from the server
  learns the same thing from the shape of the rejection itself.

- **A push that already carried everything the server's head had was still
  refused as a conflict.** Rejecting a push that has fallen behind exists to
  stop it burying a version it never saw; a push whose manifest lists every
  file the head lists cannot bury anything, since that content is about to
  become the next version's content too. The server accepts a push like that
  outright now, instead of waiting for the client to notice the rejection's
  head number and rebase on its own, which is what left one save stuck on both
  1.1.4 and 1.1.5, refused every ten minutes for ten days straight.

- **A save with enough files could never finish uploading to a self-hosted
  server, no matter how long it waited.** A save uploads one request per
  missing blob, and that count is the server's own choice rather than the
  client's: it is exactly what `cas/init` answered was missing. With the
  shipped rate limit a 173-file save drained the whole burst in well under a
  second, and every retry took a fresh upload id and resent everything, so it
  hit the same wall on every attempt. Blob uploads are exempt from the per-IP
  limiter now; login, the panel and polling stay behind it, which is where a
  limiter is actually useful. Two smaller faults compounded it on Windows:
  answering an oversized or rejected upload without reading the rest of its
  body reset the connection before the client ever saw the real error, and a
  connection that died that way mid-upload was treated as a hard failure
  instead of the pacing signal it usually is, which could cancel every other
  file in the same batch over one reset.

- **The app could say the sync service was stopped while it had been running
  for hours.** The status banner painted on the store's default value before
  anything had actually answered, so it read "stopped" for the moment between
  opening the app and the first real reply, and a status read that fails is not
  the same fact as one that succeeds and says stopped, so the two get different
  messages now. Two related faults surfaced in the same report: an engine that
  was only down because the keyring kept refusing a saved session did not wake
  up the moment that session became readable elsewhere, and signing out of a
  self-hosted server tore down the Cloud engine too, since the two sessions
  share one store but only one of them was actually ending. `keyring: refused`
  gets its own sentence now, in all eight languages, instead of the generic
  keyring failure that never mentioned a dismissed unlock prompt.

- **A game's mods folder could get adopted as part of its save.** A catalog
  entry that names a single save file widens to that file's parent folder,
  which is right when the parent holds only saves and wrong when it also holds
  the game's own mods, workshop downloads or cache. Teardown's save is a few
  kilobytes at `savegame.xml`; its parent also holds `mods/`, so every backup
  carried 42 MB of promotional art as if it were save data. A parent that holds
  added content or heavy cache directly below it is treated as the game's
  folder now, not its save's folder, and the single file the catalog named is
  tracked on its own. The evidence has to be real to count: the folder must
  actually be populated, and a log directory does not qualify, because a folder
  full of save slots keeps one of those just as readily as a game's root does.
  Both halves matter, since answering yes here narrows to one file and every
  sibling save in that folder silently stops being backed up.

- **Folders that held no save at all were still offered as one.** A folder
  existing where the catalog said it would is not the same as that folder
  holding a save, and detection treated the two as one: SiNKR's real save sits
  in a `saves` subfolder, and what got offered instead was its parent, full of
  engine logs. Every candidate is looked inside now, against the manifest's own
  file patterns, and a folder that turns out empty is still offered rather than
  hidden, just ranked behind any sibling that actually holds something, since a
  game installed and never played has a real, empty save folder waiting.

- **A game whose catalog path did not resolve had no fallback at all.** The
  name a game is sold under and the folder it installs into are not always the
  same string: Aven Colony installs into `prj_juniper` and saves inside it, and
  a catalog entry with no Linux path meant nothing ever searched for that word.
  The install directory, already parsed off the same manifest that reports
  whether a game is installed, is tried now when the catalog comes up empty.

- **A Steam library could be counted twice, and so could its Cloud saves.**
  `~/.steam/steam` is a symlink to `~/.local/share/Steam` on every standard
  Linux install, and both were probed as if they were different libraries: one
  machine listed the same Steam Cloud save under `userdata` twice, 34 duplicate
  paths across 24 games, indistinguishable in the UI from two real folders. The
  symlink is resolved before it is used as a key now, so the two collapse into
  the one library they always were.

- **A Steam Cloud save that skips the usual `remote/` folder was missed
  entirely.** The documented layout is `userdata/<id>/<appid>/remote/`, and
  that was the only shape detection looked for; Mojo: Hanako writes straight
  into the `<appid>` folder with no `remote/` inside it, so the only save it
  has came back as a game with nothing to back up. The `<appid>` folder is the
  fallback now when `remote/` is missing, gated on actually holding player data
  so the bookkeeping file every Cloud-enabled game has does not pass for one.

- **Hitting the per-save size cap rediscovered the same limit on every
  autosave.** The only way a client learns its plan's per-save cap is to be
  rejected with a 413 that names it, and the number was used once and thrown
  away, so the very next autosave built the full snapshot again, got trimmed
  again, and warned again: five users generated almost 13,000 copies of the
  same warning in a week. The limit is cached now and applied before the upload
  is even built, for thirty minutes, short enough that upgrading to a bigger
  plan does not leave old copies trimmed against a cap that no longer applies.

- **Saves named `user`, `game` or a bare number kept reaching the server.** The
  check that catches a save named after a plumbing folder instead of the game
  already existed, but it only ran once the save was loaded back from disk, by
  which point it had already been created, uploaded and given a server row. The
  same check runs now where a save is first tracked or adopted, which is where
  naming it wrong can actually be prevented, and a poisoned name is reported
  once per run instead of on every reload, which used to bury the rest of the
  log under thousands of copies of the same warning.

- **Playtime only reached the server when someone opened the recap screen.**
  The store has always tracked hours correctly; sending them was wired into the
  Wrapped screen, so an account that never opened it showed real hours locally
  and zero on every device that reads them from the server. The engine ships
  them itself every thirty minutes now, on its own opt-in switch rather than
  the general telemetry one, since that one promises never to send a game's
  name and playtime is a game's name by construction. Turning it off stops the
  upload; the local history keeps accruing either way.

- **`hoard scan --json` could not be parsed reliably, and hid what it found.**
  The human table joins a save's folders with `, `, in a column whose real
  values already contain a comma, so the two could never be told apart by
  splitting on it. And `--json` without `--verbose` returned the summary counts
  with no games at all. Every detected game also carries `needs_folder` now, so
  a caller can tell "installed, but nothing to point at yet" apart from
  "installed and trackable".

- **Three bugs in the shared install code surfaced while building the new
  installer.** Running an installer and asking where the app landed returned
  the path of the installer's own temporary file instead, which is swept away
  within minutes, so "Open Hoard" would have relaunched the installer and an
  uninstall would have found nothing to remove. Uninstalling on Windows could
  also report success while the files were still being deleted, since an NSIS
  uninstaller relaunches itself detached and returns immediately. And
  installing put the core tools on the Windows `PATH` without ever taking them
  off again on uninstall, so a later reinstall found a stale entry already
  there and skipped adding its own.

- **`h2` is on a patched release.** RUSTSEC-2026-0258: the version behind
  hyper and reqwest queued empty DATA frames without a limit, so a stream
  nobody drained could grow memory or overflow a length. Low severity, and the
  copy that carries the live networking stack is updated. A second, older copy
  reaches the tree through the AWS SDK's legacy client and has no patched
  release on its own line; it waits on that stack moving forward.

## [1.1.5] - 2026-08-24

### Added
- **The server installs itself on a NAS.** An Unraid template ships in
  `templates/`, so Hoard can be installed from the Apps tab: the ports and
  folders come filled in, and the only two boxes to type into are an admin
  username and a password. The container does the rest of what used to be a
  shell session — it writes a working `config.toml` if the config folder is
  empty, creates that first admin when the database is new, and prints a device
  token in the log, once, for the desktop app to paste. `HOARD_ADMIN_USERNAME`
  and `HOARD_ADMIN_PASSWORD` do the same for anyone running the container by
  hand; they are ignored from the second start on.
- **An emulator is tracked one game at a time.** An emulator's save root is a
  shelf with one folder per title on it, not a save, and tracking it whole broke
  twice over: the name came off the emulator's own plumbing — rpcs3's
  `dev_hdd0/home/<profile>/savedata` became a game called `dev-hdd0` — and the
  backup could never run, because a shelf has no save files of its own. One
  rpcs3 root logged "nothing to back up" 224 times and was still logging it this
  month; RetroArch, Ryujinx, Dolphin and Yuzu have the same shape. Each title
  inside is now offered as its own row, named the way the "add emulator" dialog
  names them, and the root itself is offered only when it holds saves directly —
  RetroArch's flat `.srm` files in `saves/` are the save. The roots are
  recognised by the tail of their path rather than the whole of it, so an
  emulator installed somewhere unexpected, or a second profile whose id isn't
  the first one, is still identified. Pointing at a title folder and pointing at
  the shelf above it now give the same answer.
- **Appearance gets a gem, a backdrop and a size.** The accent used to be a bare
  0–359 hue slider, which is not how anyone thinks about colour; it is now seven
  named gems, each swatch drawn with the exact maths the app will apply, with
  the wheel one click away behind Custom for anyone who wants it (and opening by
  itself if your saved hue matches no gem). The pure-black canvas was a
  deliberate call for WOLED panels — no glow, so black stays genuinely off — and
  a good default is a bad decree: there are now four backdrops, with today's
  look still selected for everyone who never opens the setting. And the whole
  interface scales, from the slider or with Ctrl + wheel / Ctrl +/- / Ctrl+0.
  All three are per-machine, like the theme.
- **A game's history page shows its cover.** The one page dedicated to a single
  game was the only place that never showed which game it was, drawing a tile
  with the first letter of its name while the Library and the dashboard both
  showed the art. The initial stays as the fallback for a game with no cover.

### Changed
- **The mode is called Self-Host, everywhere.** Onboarding said "Self-hosted",
  the guides said "Autohost" and the Unraid page said something else again —
  three names for the one card you have to click. One name now, in the app and
  in all eight translations of the guides.
- **Self-hosting no longer reads as "clone the repo and build it".** Every
  release tag publishes a multi-arch server image, so the short way goes first
  in the guide: one `curl` for the compose file, one command to start it, and
  the container writes its own config. Cloning stays as the alternative. How to
  update is written down too, which is the half that silently doesn't happen —
  `pull` without `up -d` leaves the old container running and the health
  endpoint still reporting the old version, and `git pull` updates nothing at
  all, since what runs is the published image and not the checkout.

### Fixed
- **One save folder could be backed up twice, every time it changed.** The same
  directory can end up tracked under two save ids — the one this machine minted
  and the one the server considers canonical for that game — and nothing ever
  collapsed them: both got a watcher, both hashed the folder, both uploaded the
  same bytes. Nothing looked wrong on the server, because the upload path
  already redirects both to the canonical id; the whole cost landed on the
  machine doing the work and the connection carrying it. A folder is now watched
  once no matter how many rows name it. Deliberately narrow, so it cannot take
  anything real with it: the same game tracked in two different folders is a
  slot and keeps both, and two different games sharing one folder keep both too.
- **A game you had frozen went on being backed up, hourly, saying nothing.**
  Parking a game in the archive frees its space on the server and the server
  then refuses to accept new versions of it — which is the point. The client
  never learned that, so every reconcile decided to back the game up, hashed the
  whole save folder, sent it and got turned away: 30 times in two days in the
  report that found this, with "Backing up…" appearing in the activity feed each
  time and nothing ever following it, because that particular refusal was the
  one outcome that told the app nothing. Frozen games are now left alone, the
  same way a paused one is — no hashing, no attempt, no line in the feed.
  Freezing or restoring a game takes effect immediately instead of at the next
  restart. If the server can't be asked which games are frozen, everything stays
  watched exactly as before.
- **Accent colours left a green square in the middle of the ramp.** The chosen
  gem repointed most of the emerald scale but not all of it, so anything using
  one of the shades it missed stayed green while everything around it turned
  purple, amber or blue. Most visible in the playtime heatmap, whose lowest
  level is one of those shades: four squares followed the gem and the fifth did
  not. The whole scale follows now, which also fixes the selected chips in the
  recap and the overlay, the toasts, and the badge counters.
- **A game with many save files could never finish uploading to a self-hosted
  server.** A save folder travels as one request per file, so a game keeping
  dozens of slots — 46 in the report that found this — sends more requests
  back-to-back than the server's per-IP limit allows. That limit answers "you
  are going too fast", which is a request to slow down, but the client read it
  as "this upload does not fit" and threw away the whole attempt, including the
  files that had already arrived. The next attempt started from zero and hit the
  same wall, forever: one user's game retried 105 times over two days without a
  single version ever being saved. Uploads now slow down instead of failing —
  each file waits its turn and the upload finishes, taking seconds rather than
  never. Size was never the problem: the same server had accepted a 3.8 GB game
  the day before, because a few big files arrive slowly enough to stay under the
  limit.
- **An account that was out of space kept trying forever, and stopped saying
  so.** After a handful of refusals the server asks that account to stand down
  for an hour, which is the polite version of the same "you are out of space"
  message. The client answered that pause with a five-minute one of its own,
  came back twelve times before it was welcome, and — because the pause arrives
  in a different shape from the first refusals — stopped showing the "free up
  space or go Pro" prompt at exactly the point the problem started repeating. So
  the wall went up and the sign explaining it came down. One account spent four
  days bouncing off it at around 170 refusals an hour, day and night, without
  ever completing a backup. The wait the server asks for is now the wait that is
  taken, the prompt stays on screen with the plan and the numbers behind it, and
  twenty games hitting one wall still read as one message. The same cap comes
  off restores, which can ask for anything from fifteen minutes to a day.
- **One unreadable file lost the entire backup.** A file the system refuses to
  hand over — most often a cloud-storage placeholder that hasn't been downloaded
  — aborted the whole snapshot instead of being skipped, so a single stray file
  inside a GTA San Andreas Definitive save meant 3,934 attempts across 13 days
  and not one version uploaded. The rest of the save is worth more than nothing
  at all, so the file is skipped and the backup goes through — out loud: the
  game's card carries an amber warning naming how many files were left out, and
  keeps it until a complete backup lands. A save where nothing at all is
  readable still uploads nothing, because an empty version would bury the last
  good copy.
- **A save could give itself up and go on retrying for weeks, with nothing on
  screen.** When the server says "you're behind" but there is nothing newer to
  pull — the version it was pointing at was deleted, or two machines raced — the
  answer to the question never changes, and asking again on a flat ten-minute
  timer is just noise. Production had 1,701 of those, one save stuck at roughly
  four and a half attempts an hour for 14 days, across three app versions, and
  never a word about it. The wait now backs off (10 → 20 → 40 → 80 minutes), and
  after five of them the save stops and says so: a red state on its card with
  what to try next. Anything that could actually change the answer clears it —
  the cloud moving on, a successful backup, or pressing "back up now". Nothing
  is lost while it waits; the pending changes stay pending, so a restore can't
  overwrite them.
- **Settings and tracked games could vanish after a hard shutdown.** Both files
  were written by emptying them first and filling them afterwards, so a process
  that died in that window — a closing laptop lid, an update replacing the
  binary — left a zero-byte file that reads exactly like a file that was never
  valid. One user's telemetry carries 917 "settings were corrupt, resetting to
  defaults": 917 times losing every preference they had set. On the state files
  the same accident costs the manual paths and exclusions, or the entire list of
  tracked saves — the app opens to an empty library and every game has to be
  adopted again. Those files are now replaced whole or not at all: the new
  contents are written beside the old ones, flushed to the disk, and only then
  swapped in.
- **What was being backed up was the game's own backup copy.** Some games mirror
  their save into a sibling folder every few minutes (`SaveGamesBackup`,
  `SavesOld`, `…-bak`), and detection was happy to pick the mirror — so the only
  thing syncing was the game's private archive, and because every copy counts as
  new content, none of it deduplicated and the quota drained. A folder whose
  name ends in a backup suffix is now graded down, but only when it also looks
  like a rotating mirror, so a real save folder with an unlucky name doesn't get
  punished for it — and the suffix has to be at the end: `BackupSaves` is a save
  folder with an odd name. Games already tracked that way get a warning naming
  the sibling that looks like the real save and what the mirror is costing in
  the cloud, with an offer to repoint or archive; moving a save stays your call.
  The reason a folder was picked now reaches the screen, so "why THIS folder?"
  has an answer.
- **63 games came back with no save folder at all.** The catalog writes some
  save paths relative to "wherever the store put it", and the only store Hoard
  knew how to resolve was Steam — so every Ubisoft launcher title looked inside
  Steam's folder, found nothing, and reported no saves: the Assassin's Creed,
  Far Cry and Watch Dogs lines among them, leaving the folder to be found by
  hand. Non-Steam storefronts are resolved now, natively and inside a Proton
  prefix, and adding another one is a single line.
- **Saves named `user`, `steam`, `cd` or a bare number.** When a save's own
  folder is a plumbing directory, the name was taken from whatever sat above it,
  and the climb could land on a path segment that names nothing: production
  carries saves called `user` on 13 accounts, `steam` on 11, plus loose
  `settings`, `local`, `logs`, `game` and raw Steam ids. The single biggest
  source was a Windows machine whose account is literally named `user`. Those
  names are now refused at the moment of naming rather than quarantined later,
  and the check reads your own home path as well as a fixed list, so it also
  catches the segment that only means something on your machine.
- **A phantom game called "storage" on a Linux handheld, always running and
  impossible to close.** A front-end keeps its emulator trees under a folder by
  that name, so a save was minted from it — and on an image-based distro, every
  containerised process also runs out of a path containing `storage`, so that
  name then matched half the process table and the game never stopped playing.
  Names like that can no longer be minted, are quarantined if already on disk,
  and never count as evidence that a game is running.
- **Blacklisting a game left it being backed up.** The button filtered the game
  out of future scans and did nothing about the save already tracked under that
  name, which went on being watched, synced and counted as playing — so the
  user who blacklisted a phantom game saw nothing change and had no way to tell
  why. It now stops tracking it too, in one step, and the confirmation says how
  many tracked saves that will be before the click rather than afterwards.
  Nothing is deleted from the server: the versions stay and the game can be
  tracked again from the Library.
- **A game tracked for months kept being offered as a new find, every ten
  minutes.** Two unrelated causes. Certain repacks leave a bookkeeping file in
  the folder that would hold cloud saves, and a folder with a file in it isn't
  empty, so it passed the only test there was — the folder now has to hold
  something that isn't known bookkeeping. And the warning that fires when a busy
  program looks like a game asked "is this executable listed on a tracked save?"
  of saves that were tracked by folder and so list no programs at all; it
  corroborates by the game's identity now, before deciding anyone needs
  bothering.
- **Start-at-login asked for an administrator, or was refused outright.** 142
  reports across 14 users where the sync service never got registered to start
  with the machine. On Windows, registering the scheduled task can be refused
  without an elevated console, and all Hoard had to offer was "re-run this from
  an administrator PowerShell" — which is asking someone to open an admin shell
  so their game can save itself. The task is still tried first, since it is the
  better mechanism, but when it is refused a normal per-user startup entry is
  written instead, which never needs elevation. On an AppImage there was no way
  in at all, because the program runs from a mount that is gone by the next
  login; it now points at an installed copy of the engine when there is one, and
  otherwise stages its own. And when there is genuinely no way in, the switch
  says so under itself instead of reading "on" while the sync only ever ran with
  the window open.
- **The sync service could die on every single launch at login.** Priming its
  clock did arithmetic that doesn't exist on a computer that has been on for
  less than a minute, so the loop crashed, was restarted, and crashed again on
  the same sum — which is exactly the machine that starts Hoard at login.
  Telemetry caught four of those with the loop having run for zero seconds.
- **A Linux keyring that misbehaved could take the session with it.** Seven
  users signed out of Cloud with nothing to go on: no keyring daemon at all, a
  locked one, a damaged entry, and Hoard's own five-second timeout all produced
  the same blank "the sync service is offline". Each of those now says which one
  it was and what to do about it. More seriously, saving the session trusted the
  keyring's word: a keyring that accepts a write and then can't decrypt what it
  holds left the machine with its only copy in a store that would never give it
  back, and nothing on disk to fall back to. Every write is now read back before
  the on-disk copy is dropped, which is what makes "sign in again" real advice
  instead of another lap of the same loop.
- **The dashboard undercounted what a game was costing.** It showed the size of
  the newest version and called it the total, while the storage bar beside it
  showed real usage — so a game with history disagreed with itself on screen,
  35 MB of saves reporting 79 MB of quota, with nothing explaining the gap. Both
  numbers now come from the game's whole deduplicated footprint, and sorting by
  size ranks on that, since "biggest" has to mean "what is eating the quota".
  The newest version's size is still worth knowing — it is what a fresh restore
  would pull — so it stays as a subtitle when history makes the two differ.
- **"You've hit the bandwidth limit" when nothing had hit any limit.** The
  client treated every kind of "too many requests" as the account running out
  of bandwidth, so a server merely asking it to slow down produced a message
  that sent people looking at their plan for a problem that was not there, and
  a wait of a fabricated 60 seconds — the real wait was a fraction of a second.
  The two are now told apart and each says what it actually is.
- **Storage that couldn't be reached read as though Hoard was down.** On Cloud
  the files go straight to storage and never through Hoard's server, so when
  that address stops answering the failure has nothing to do with Hoard — but
  the message was the raw network error wrapped around a 400-character signed
  URL, with Hoard's own name nowhere in it. It now names the host that wouldn't
  answer and says the server itself replied fine. It also stops retrying: a
  connection that cannot be opened will not open on the next attempt either, and
  six timeouts a round, four minutes at a time, only delayed the moment anyone
  found out. Found on a machine whose internet provider had stopped routing to
  the storage endpoint while every other address at the same provider answered
  in 20 ms.
- **An unplugged Steam library filled the log with the same line.** One user
  produced 553 entries in 48 hours, every one of them the same "no such device"
  about a different game on the same absent external drive. The drive is asked
  once now, before anything inside it is opened, and the first device-level
  failure abandons that library instead of asking it about the next thirty
  games — one line per library per sweep, saying how many were skipped.
- **Uploads that started and never finished were charged for, forever.** An
  upload that gives up halfway is invisible and harmless to look at, and nothing
  ever cleaned up behind one: production was carrying 22 of them across 14
  accounts, 45,506 database rows describing versions that will never exist, plus
  whatever files each had managed to send — bytes on the meter that belonged to
  nobody and no cleanup could see. Both are swept now, and only for an account
  with nothing in flight, so a healthy upload in progress can't be mistaken for
  an abandoned one.
- **A container on a NAS could never write its own data.** Bind-mounted folders
  arrive owned by root and the server does not run as root, so the very first
  write failed and the container restarted forever. It now takes ownership of
  the two mounted folders at startup and drops root before the server runs —
  `PUID`/`PGID` say who to become (`10001:10001` as before, `99:100` on Unraid,
  where it matches the rest of appdata). Starting the container with an explicit
  `--user` skips all of that, exactly as it used to behave.
- **Mounting an empty config folder stopped the container instead of filling
  it.** The example config lived at the one path a config mount hides, so the
  container had nothing to copy from and exited with instructions. It now keeps
  its copy out of reach of the mount and bootstraps.

## [1.1.4] - 2026-08-20

### Added
- **A web panel for your own server.** Point a browser at your server and it
  answers: every game, save and version with its real size, what deduplication
  saved you, which machine each version came from, your machines and what they
  are playing, and the log of everything the server did. Any version can be
  downloaded or trashed from there. Admin accounts also get server-wide storage,
  users and quotas, and the diagnostic logs the clients upload. It ships inside
  the binary — nothing to deploy, no build step — translated into the same eight
  languages as the app, and it can be turned off with `[panel] enabled = false`.
  Five wrong passwords shut that account's door, twenty from one origin shut it
  for every account, and both counters key on the address the request actually
  came from: `X-Forwarded-For` is believed only from a peer listed in the new
  `server.trusted_proxies` (default `loopback`, which covers a reverse proxy on
  the same machine — name your proxy's address there if it reaches the server
  from a container or another box, and the server prints what it trusts at
  startup). Without that the counters would be decoration, since anyone can
  write that header and a fresh value means a fresh counter.
  It also shows the trash: a deleted version stays listed, struck through, with
  the way back one click away — the server has always kept those bytes for
  thirty days and the CLI could already undelete, but nothing said so where you
  were doing the deleting. And it updates itself while you watch: the push the
  server has published since 1.1.2 finally has a reader, so a version landing
  from another machine repaints the page.
- **The password you set when creating a user finally does something.** It has
  been stored, hashed, since the first release and read by nothing: the API
  authenticates with tokens. It is now what you type into the panel, so an
  account made two years ago can sign in today. Pasting a `hoard_v1_…` token
  works too, and it is traded for a session instead of being kept in the
  browser. New: `hoard-admin user passwd`, and `user promote` / `user demote`
  for the admin flag, which until now needed an UPDATE by hand in SQLite.
- **The account page finally shows your own server.** Running your own box
  meant a permanent "Sign in" in the sidebar — an invitation to join the
  service you had deliberately not joined — while your backups were reaching
  your own disk perfectly well, and the page behind it pitched Pro instead of
  showing the server you were actually signed in to. It now renders that
  session: the address it points at, its uptime, the disk in use, and the
  three limits the operator sets. Those limits had no way of reaching the
  client at all — the only way to learn `storage.max_snapshot_size_mb` existed
  was for a backup to bounce off it with a 413. They travel on `whoami` and
  not on `/v1/health`, because an operator's ceiling is nobody's business
  until they authenticate, and a server too old to report one shows a dash
  rather than a zero. Raising a limit and restarting shows up on the next
  poll. Cloud still wins when both sessions exist, and the self-hosted card
  stays in Settings for that case.
- **A game that keeps one folder per save can be tracked by the folder that
  holds them.** Cyberpunk 2077 writes `AutoSave-0/sav.dat`,
  `ManualSave-3/sav.dat` — no save files of its own, one subfolder per slot —
  and that shape slipped through all three detection paths at once. The
  catalog pointed straight at the game's folder and it was dropped whole,
  because none of the subfolders inside is spelled like a save directory;
  what was left were the loose folders rescued one by one, a separate "game"
  per slot, and only the ones the game had written to lately, so the manual
  saves could not be backed up at all. The nest is recognised now and kept
  whole, on all three paths. It is deliberately conservative, because the
  expensive mistake is the opposite one — swallowing an install directory, or a
  container of several games, as if it were one save. So: at least two
  subfolders holding data, every one of them named like a save slot, none of
  them spelled exactly like a save directory (a child called `saves` means the
  folder is a container of saves and the answer is to go into it), no files of
  its own alongside them, and never a profile root, a system folder or a whole
  Proton prefix — checked structurally, so the Windows rules that live under
  `drive_c` are seen on Linux too. Run over 129,383 real directories on a
  development machine before shipping, which is how the install-directory case
  turned up. And when slots from before are still tracked one by one, adding
  the parent names them instead of refusing flatly.

### Fixed
- **"Back up now" with nothing changed did nothing at all.** The button went
  through the same two gates the watcher does — cheap signature, then content
  hash — and both said the bytes match the last autosave, so the engine
  skipped it: no version, no error, nothing on screen, just an INFO line in a
  log nobody opens. Those gates exist to stop a watcher re-cutting identical
  snapshots on a timer, and that is not what a person pressing a button is
  doing: a deliberate copy is a marker placed on purpose — right here, before
  the boss — and whether it happens to be byte-identical to the last automatic
  one is beside the point. It costs no transfer, because storage is
  content-addressed and the blobs are already up there. The safety copy taken
  before a restore counts as deliberate too; skipping that one is worse, since
  it is what lets you undo a restore you didn't want. The notification answers
  a button press even with "notify on success" off, which was meant to silence
  the engine narrating every autosave, never to ignore you when you press a
  button.
- **A game that rewrites its autosave every few seconds no longer eats its own
  history.** Without a preset there was no minimum interval at all, so every
  rewrite became a cloud version: one save reached 2,233 versions in a day,
  1,027 uploads in four and a half hours, and a history meant to let you go
  back a week held about four. A fixed floor for everyone was tried before and
  had to be reverted — it was invisible, and it read as "Hoard isn't picking
  up my changes" — so this one only appears once the save itself proves it
  needs it: three commits inside ten minutes, one single step of 60 s, and the
  count reopens from zero as soon as the burst stops, so the floor lasts
  exactly as long as the burst does. An explicit interval always wins:
  `short_session`'s 30 s belongs to a game that wipes its folder between
  rounds, where losing one copy is losing the run, and `data_saver`'s 600 s is
  someone paying for bandwidth. And it says so while it waits: the deadline
  goes into the "next copy in" the overlay and the diagnostics already show,
  and the activity feed gets one "queued, waiting" row per wait rather than one
  per tick. Invisible waiting is exactly what earned the first floor its
  reversal.
- **The save folder is looked for by name before the install directory gets
  walked.** The order was backwards. A game whose catalogue path didn't
  resolve went straight to the aggressive walk of its installation, and that
  walk is good at finding *a* folder that looks like saves — so it confidently
  offered a directory inside the installation (3.6 GB of game data, in the
  case that exposed this) while the real save folder sat one `read_dir` away
  in LocalLow. The standard save roots are checked by name first now, and the
  walk is only the fallback. It also runs for games with neither an install
  directory nor a Wine prefix, which used to be dropped before anything was
  looked at — that is every game that doesn't come from Steam.
- **A refused upload now names who refused it, and quotes a number that
  exists.** Every client surface read a 413 as "upgrade to Pro", so a
  self-hoster who hit their own `storage.max_snapshot_size_mb` was told to buy
  a plan for a service they had chosen not to use, and the sentence quoted a
  limit of 0 B — the plan cap it was reading does not exist on their server.
  There are three possible refusers and three different places to go and fix
  it: the plan, the operator's `config.toml`, or a reverse proxy in front of
  the server that Hoard has no say over at all. The size was wrong too, in a
  way that read as precision: a rejection at `cas_init` happens before a
  single byte has moved, and it was announcing "3.6 GB sent before it
  stopped". Bytes received and bytes declared are separate fields now, and a
  413 that arrives before any transmission mentions no bytes at all.
- **A server URL written with credentials made login impossible.**
  `http://insider@ubserver:12421` is how people write an address they also
  reach over ssh. Nothing in this API uses HTTP Basic — the access key is a
  bearer token — but the HTTP client turns URL credentials into a `basic_auth`
  call on every request it builds, and headers append rather than replace, so
  each request went out with two `Authorization` headers: Basic first, then
  ours. The server read the first, found no bearer token, and answered 401;
  the client then blamed the one thing that was fine, "token rejected by
  server (401)". The credentials are stripped rather than rejected — an
  ssh-shaped address is a habit, not a mistake worth an error — and it happens
  at every door, so a URL already sitting in a config from before this gets
  cleaned on the way out too.
- **The two commands printed after you create a token now run.** `hoard config
  set server <url>` errors out — the key is `server.url` — and joining the two
  halves with `&&` is a parse error in Windows PowerShell, so the login half
  never ran either. Two lines, one command each, and the real key name.
  `hoard-admin token revoke` also says which prefix it wants now: the one in
  the `Prefix` column of `token list`, which is the start of the token's hash,
  not of the token itself, because the plaintext is never stored.

## [1.1.3] - 2026-08-16

### Added
- **Name your folders, not just number them.** A game with three tracked
  folders was a list of integers. Each one can carry a name next to its number
  now — "2 · Mods" — and the number keeps doing the pairing with the same folder
  on your other machines. Renaming and renumbering are separate on purpose, so
  naming a folder here can never repoint one over there. And every folder now
  restores like the first: backing one up and then refusing to put it back was
  half a backup, not a safety feature.
- **A game can have more than one folder now.** Factorio keeps saves in one
  folder and settings in another; a Paradox game splits saves and mods; an
  emulator separates memory cards from BIOS files. Hoard tracked one folder per
  game, so you had to choose — and pointing at the second one left the real save
  folder out of sight. Each game now holds a numbered list instead. Folder 1 is
  always the saved games: it's what a new machine restores on its own and what
  "this game is synced" means. From 2 up it's everything else, backed up just
  the same but never written over unless you press restore yourself, because one
  machine's config folder has no business landing on another's. The number is
  what pairs a folder with the same folder on your other computers, so you pick
  it once and both machines agree. Rows added before this keep their old labels
  and keep working.
- **Emulators are detected, per game.** An emulator has no store page, no
  install folder Hoard can look up and no catalogue entry, so its saves were
  yours to find by hand. There's now a curated list of the common emulators and
  where they save, including the copy you unzipped onto another drive that keeps
  its saves next to the executable. Where a console's save folder holds one
  subfolder per game, Hoard can split it and track the games separately instead
  of the whole tree — which also fixes the playtime: ten titles from one
  emulator share an executable, and starting it used to mark all ten as being
  played at once.
- **Copies you made on purpose have their own budget.** The cap on stored
  versions counted every version together, so a game that autosaves every minute
  filled it in a single session and pushed out the copy you took by hand before
  a boss fight. Manual copies — and the safety copy Hoard takes before a
  restore — now count against a separate cap that has no limit by default, so an
  autosave burst can only displace other autosaves.
- **Cover art for games that aren't on Steam.** Covers were looked up by Steam
  app id, which meant a tenth of the catalogue — Minecraft Java, every emulated
  title, anything from another launcher — had no cover and no way to be given
  one. Any game Hoard tracks can have one now, either from a small index we
  publish or one you pick yourself.
- **A word when your plan changes.** Paying for Pro and cancelling it both
  happen in the browser, and the app never acknowledged either. There's now a
  one-time thank-you after an upgrade, and after a cancellation a screen that
  says plainly what you keep — the devices you already paired stay paired — and
  what changes.
- **Legal notice, sub-processor list and a security policy.** Who runs the
  service, which providers touch your data and since when, and where to send a
  vulnerability report. The Terms and the Privacy Policy have been rewritten
  around what the service actually does, and both the app and the website now
  record which version of them you accepted.
- **Hoard updates itself now.** Until now an update was a button: the app
  checked GitHub, painted an amber badge, and waited. Anyone who didn't press
  it stayed on their version indefinitely — and because `hoard`, `hoardd` and
  the app are replaced together or not at all, "indefinitely" meant a bug fixed
  three releases ago was still live on machines that had been running for
  months. The sync service now owns the update, for the same reason it owns the
  sync engine: it's the only piece that's always there. It checks hourly,
  downloads and signature-verifies the new version in the background, and
  installs it when the machine is idle — no game running, no backup in flight.
  Most people will never see any of it; they'll just notice the version number
  changed.

  Where it can't be silent, it says so instead of pretending. Whether an update
  can install unattended isn't a preference — it's decided by how the app got
  onto the machine. An AppImage or a per-user Windows installer writes inside
  your home directory and nobody needs to be asked; a `.deb`, an `.rpm` or a
  `.dmg` needs a privilege prompt or a hand. Those get one native notification
  when the update is downloaded and ready, and install the moment you open Hoard
  and approve — the window is the only place where a permission dialog has
  somebody to ask.

  And there's a deadline. Two days after a release first appears, an update
  stops being optional: `hoard upgrade` and the app both push it through, and if
  it still needs approval the app asks for it on a screen you can't dismiss.
  Two things the deadline never overrides: a backup or restore in flight always
  finishes first, and nothing is installed behind a running game unless you ask
  for it yourself. `hoard` and `hoard sync` show what's happening — downloading,
  waiting for you to close the game, waiting for approval — instead of a badge
  that says "update available" about something already underway.
- **Hoard Screen now reports whether anyone actually uses it.** The overlay
  shipped with no way of telling a feature nobody wants from a feature nobody
  finds — the two need opposite fixes, and polishing the wrong one is the most
  expensive work there is. The desktop now times each overlay session (how long
  it was up, how much of that was spent in edit mode, how it ended) and records
  what gets built inside it: how many panels, and whether they're mirrored
  windows, crosshairs or scopes. It rides the existing opt-in telemetry channel
  and it is deliberately blind to content — no window titles, no application
  names, no captures, only the *kind* of panel and how many. A new Screen tab in
  the admin dashboard turns that into the one number worth having: of everyone
  who has had Pro, how many opened the overlay, and how many came back a second
  day.
- **Self-hosted backups only upload what changed.** Your server has always
  stored each file once and let versions share the bytes — but every backup still
  sent the whole folder and the server threw away the part it already had. A 3 GB
  save that changed 10 MB cost 3 GB of upload, every time. The client now tells
  the server what the version contains, the server answers which files it's
  missing, and only those travel. A second backup of the same game moves
  megabytes. It also stops a big save from arriving as one enormous request,
  which is what used to collide with `max_snapshot_size_mb` and with the body
  limit of any reverse proxy in front — nginx, a Synology's built-in one, a
  Cloudflare hostname. Nothing to configure: the server announces it and older
  clients keep working against the same server. (Hoard Cloud has worked this way
  since launch.)

- **Your own server now knows your machines.** The Eye panel used to show only
  the computer you were sitting at — the list of other devices was never wired
  up, on either deployment. Now it shows every machine on the account: which are
  on right now, what each is playing and for how long. Self-hosted included, and
  there it stays entirely between your machines and your server: the census
  lives in your own database and nothing about it is sent anywhere. Machines
  identify themselves by a stable fingerprint, so reinstalling doesn't duplicate
  them, and one that goes months without appearing is forgotten.

### Fixed
- **Windows: Hoard looked for your home directory in the wrong place.** If Git
  was installed, `HOME` was set by its shell to a path that only exists inside
  that shell, and Hoard preferred it over the account's real profile — so the
  folders it refuses to treat as a single save (your whole user folder,
  Documents, Saved Games) were being checked against a directory that isn't
  there. It asks Windows first now.
- **Hoard noticed your saves in two seconds and then sat on them.** A slider
  that stopped being shown in June kept setting the minimum wait between two
  uploads of the same save, at whatever value you had last left it — on one
  machine ten minutes, with nothing in the app able to show or change it. Worse,
  restores skipped that wait, so changes arriving from your other computer
  synced instantly while your own waited, which made the two look like unrelated
  problems. The wait is gone; the `data_saver` preset still paces a game you
  choose it for.
- **Updating on Windows could fail forever on the machine that needed it most.**
  The installer stopped the sync service to replace it, the app noticed the
  service was missing two seconds later and started the old copy again, and the
  installer then failed on a file back in use — then retried an hour later and
  lost the same race. Nothing launches the service while its binaries are being
  replaced now.
- **An upload could overwrite a newer version from another machine.** A computer
  that had never synced a save — or whose local state had been rebuilt — sent no
  starting point, and that was the one case the server let through without
  checking. The older folder became the current one. Nothing was lost from the
  history, but the save read as "it stopped syncing". That upload is now checked
  like every other.
- **A save renamed on one machine broke uploads from the other**, with a plain
  server error and no way to tell what was wrong. Saves are matched by identity
  first now, so a rename elsewhere, a reinstall or a rebuilt server no longer
  strands the copy you are uploading.
- **Settings files: one answer per game, not one per restore.** Whether a
  restore should write a game's `.ini` and `.cfg` files back is a question with
  no answer that's right twice — in one game the settings and the save live in
  the same file, in another they carry the resolution of the machine that
  uploaded them. The switch existed but only for one restore at a time, so a
  game that needs its settings written asked again every single time, and never
  got asked at all on automatic restores. You can now settle it for a game and
  Hoard remembers, automatic restores included.
- **The account-full warning stays on screen.** It was a row in the activity
  feed — a scrolling log you can hide — so the one fact that stops Hoard from
  backing anything up scrolled away, or never appeared if you'd closed the
  panel. It's now a card that stays for as long as the account is over its
  limit and clears itself when there's room.
- **A machine stuck in a loop no longer burns your bandwidth.** A client bug
  could have one machine download the same version over and over — one account
  pulled 10,6 GB of the same 2,83 MB save in a week — and nothing on the server
  side counted it. Stopping it meant noticing by hand and switching that save to
  backup-only, which hid the user's own cloud copy from their own machine. The
  server now recognises the repetition and asks the client to slow down, which
  every released version already knows how to obey.
- **Two games at once look like two games.** The Eye panel and `hoard devices`
  showed only the first game a machine was playing, and showed its slug rather
  than the name you gave it.
- **Save folders are no longer synced whole, junk and all.** A game's save
  folder rarely holds only saves: sitting next to your world files there are
  engine logs, crash telemetry, the analytics queue with the GUID that
  identifies *that* installation, shader information about *that* GPU, and
  settings files carrying *that* monitor's resolution. Hoard swept all of it
  into the snapshot and wrote all of it back on restore, which is how a save
  restored from one machine can crash the game on another. Now every file in
  the folder is sorted before it moves. Logs, crash dumps, temporary files, OS
  clutter and engine telemetry stay out of the backup entirely. Settings files
  are backed up as before — losing them is not an option — but a restore no
  longer writes them over the machine you're restoring onto unless you ask:
  there's a checkbox in the restore dialog, off by default, and `--allow-ini`
  on the CLI. Your save files themselves are unaffected either way. Two things
  fall out of it: a Unity game whose `Player.log` is rewritten at every launch
  used to cut a fresh cloud version on every single launch even when you hadn't
  played, and that stops; and the save catalog's own file patterns (`*.sav`,
  `*.plr` — 20,499 of them) are now read and used to protect anything the
  catalog says is real save data, so a game that genuinely saves into `.ini` or
  `.log` files is left alone.
- **Dropping from Pro to Free deleted your history without warning.** The
  grace window that was supposed to give you a month before a smaller plan takes
  effect never ran on the one downgrade that matters: the code worked out "how
  much room do you have today" using the plan you were moving *to*, so a Pro→Free
  drop looked like it changed nothing, the limit collapsed the same second, and
  the auto-purge started deleting old versions immediately. The window is now
  real — your old limit is frozen in place until the date, nothing is purged
  meanwhile, and the app counts down to it.
- **A full account failed one upload at a time, forever.** Hitting the storage
  limit surfaced as a raw server error per game (the JSON body, verbatim, in the
  activity panel) and every save kept retrying against a wall only you can move.
  It's now a state of its own: uploads park for an hour, the panel says what's
  happening in one line instead of once per game, and the row carries the button
  that opens "free up space" — which used to be buried in Account, three screens
  from wherever you were when it happened.
- **"Free up space" couldn't see space shared between two games.** When the same
  folder ends up tracked twice (it happens: the slug can change under you), both
  copies point at the same stored bytes, which belong exclusively to neither — so
  both reported "0 bytes to free" and archiving either one freed nothing. Those
  bytes are now counted and the pair is flagged as the duplicate it is. On the
  account that turned this up it was 1.25 GB: 60% of a Free plan, invisible.
- **"Free up space" picked your games for you.** It archived the heaviest ones
  until the numbers worked. Now it proposes that as a starting point and lets you
  tick what actually goes, with a live meter showing where your account lands —
  and it says so plainly when archiving everything still wouldn't be enough.

## [1.1.2] — 2026-08-07

### Added
- **Every version now tells you which machine it came from.** The history of a
  save listed a date and a size and left you to guess whether that snapshot was
  the desktop's or the laptop's — which is the one thing you actually want to
  know before restoring one. Each version now carries the name of the machine
  that made it, and the history shows it.
- **A heads-up display over the game.** Alt+H brings up a panel on top of
  whatever you are playing, in the shape of the Steam overlay, showing what the
  sync engine is doing right now: what it backed up, when, and whether anything
  is waiting. It reads the engine and nothing more — there is no button on it
  that can touch your saves — and Alt+H puts it away again.
- **The Hoard Screen scope can be bound to a mouse or keyboard button.** The
  magnifier used to live in the overlay's own controls; you can now put it on a
  button and choose how it behaves — press to toggle, hold while you aim, or
  show it for a fixed moment. Extra mouse buttons work as bindings too.
- **Scanning a folder you point at yourself.** Telling Hoard "the saves are in
  here" now means exactly that: it looks inside the folder you chose and offers
  what it finds, without applying the size and name rules it uses when guessing
  on its own — those rules exist for scanning your whole disk unattended, and
  they were throwing away folders you had explicitly pointed at. The three
  slightly different ways of adding a save by hand are now one dialog.
- **One install, whatever your machine is.** Hoard now installs and updates as
  a set of components rather than as "the app" or "the CLI": the installer works
  out which pieces your machine wants and puts them all in at the same version,
  in one pass. A NAS or a server stops at the engine and the terminal; a desktop
  or a Steam Deck gets the app as well. Upgrades move everything together, so
  the pieces can't drift apart, and the app now ships the terminal command with
  it instead of leaving it as a separate download.
- **Saves sync in game mode on SteamOS, Bazzite and CachyOS.** The sync engine
  is now installed in its own right instead of riding inside the app bundle, so
  it can start with your session on systems where the app has to be an AppImage
  — which is every immutable/atomic image, the Steam Deck included. Nothing to
  keep open and nothing to launch: install once from the desktop and game mode
  syncs on its own.

### Changed
- **A pass over the app's surfaces.** Behaviour on hover and focus, the
  contrast of the greys, the depth of panels and cards, and how versions are
  laid out in history all got a revision, with a control for how pronounced the
  relief is. Covers and the Library frames stayed as they were.

### Fixed
- **A save that the game rotated mid-upload could be stored corrupt.** Many
  games write a new save by renaming the old one out of the way, and if that
  happened between Hoard reading a file and finishing sending it, what reached
  the server was half of one file and half of another — a version that looked
  fine in the list and could not be restored. Hoard now checks what it actually
  sent, byte for byte, and aborts the whole snapshot if a file moved underneath
  it, so a bad version is never committed. The next backup picks up the new
  contents normally. **If you have used Hoard on a game that rotates saves,
  this is the fix to update for.**
- **"Hoard already tracks this folder" on a folder it did not track.** A save's
  identity was tied to a name derived from the game's title, and that name is
  not stable — the same game could be `vrising` on one machine and `v-rising`
  on another, or gain a year in the catalogue. Two different folders could
  collide on it and Hoard would refuse to add the second, with the only way out
  being to untrack and re-add. Identity is now the folder itself, which is what
  it always meant.
- **Restoring into an empty folder could loop.** If the folder a save lives in
  was empty — a fresh machine, a game reinstalled — the restore bypassed the
  check that decides whether there is anything to do, and a restore that wrote
  nothing still reported success, so it started again immediately. One account
  moved 10.6 GB this way. Both halves are fixed: the empty folder no longer
  skips the check, and a restore that writes nothing is a failure.
- **Hoard could be pointed at a folder no backup should ever cover.** Nothing
  stopped you from tracking a Wine prefix root, a `Documents`, or a home
  directory — a mistake that turns the next backup into an attempt to upload
  everything you own. Those roots are now refused, the Windows rules apply
  inside Proton prefixes as well as outside, and the check sits on the path the
  backup actually takes rather than only in the dialog.
- **Self-hosted: rebuilding your server left invisible duplicate rows.** A
  rebuilt server hands out new identifiers, and re-adding a save created a
  second row while the old one stayed behind — not shown anywhere, still
  holding a claim on the folder, and answering 404 for every sync. The stale
  rows are now dropped when the library is listed.
- **Self-hosted: an update could leave the server unable to find its own
  database.** The Docker stack shipped a `config.toml` in the repository, so a
  `git pull` overwrote yours — including `data_dir`, which is where your saves
  and your database are. A server that starts against an empty database where
  a populated one is expected now refuses to run and says so, and the config
  file is no longer versioned. Copy `deploy/config.toml.example` once, as the
  self-host guide says, and updates stop touching it.
- **404s from guessing what kind of server was on the other end.** When the
  check that asks a server what it is could not reach it, the client assumed
  self-hosted and spoke the wrong dialect to a Hoard Cloud server, which
  answered 404 to everything. An unreachable server and a self-hosted one are
  now two different answers, and the client waits for a real one.
- **Windows: a black console window at every sign-in.** The sync service was
  built as a console program, so Windows opened a terminal for it when the
  scheduled task started it with your session. It is a windowless program now.
- **Detection got a broad overhaul.** Eighteen changes to how Hoard works out
  where a game keeps its saves — following a game's launch command through
  wrappers to the process that actually runs, resolving base-folder references,
  handling saves that are a single loose file rather than a folder, and more.
  The bundled catalogue also went from 7.3 MB to 1.7 MB.
- **Server: a stuck compression job retried every five minutes, forever.** Six
  stored objects had been failing to compress since July with no terminal
  state, so the sweep picked them up again on every pass. Attempts are now
  counted and capped.
- **Server: rate-limit responses are readable from a browser again.** The
  limiter sat outside the layer that adds the cross-origin headers, so its 429
  never carried them and the web only ever saw "network error" — precisely when
  knowing the real status matters. The order is now the other way round, and
  the preflight no longer counts against your quota.
- **Diagnostic reports were never actually being sent.** Hoard has had a
  diagnostics channel since 1.0, on by default, and it has never delivered a
  single line: it looked for your session in the wrong place, so on a Hoard
  Cloud machine it found nothing and gave up, every time. It works now, and the
  reports carry what makes a bug findable — including where detection got a
  game's save folder wrong and how you fixed it, which until now only reached us
  when somebody wrote in on Discord. Two things changed alongside it: paths are
  stripped of your username before they leave your machine (`C:\Users\<user>\…`
  is what arrives), and the Settings toggle now says what is actually sent
  instead of promising "anonymous pings" that never leave out paths or game
  names. It is still one switch, still on by default, and turning it off still
  stops the stream within seconds.
- **Self-hosting on OneDrive, Mega, Google Drive or Dropbox actually works
  now.** The guide has pointed at `rclone serve s3` as the way to keep saves on
  a cloud drive you already pay for, without ever explaining how to set it up —
  and worse, going that route quietly stored every save wrong. The uploads were
  being framed in a way that AWS, R2 and MinIO unwrap and the rclone bridge does
  not, so what landed in your drive was not what was sent, and you'd only find
  out the day you needed a restore. The server now speaks the plainest version
  of the protocol, checks at startup that the storage it was given returns
  exactly the bytes it wrote (and refuses to start if not), and the self-host
  guide has a step-by-step section for each provider, including what the
  trade-offs are.
- **A backup to remote storage no longer holds up everyone else's.** While one
  save was uploading to an S3 bucket or a cloud drive, the rest of the server's
  writes queued behind it and started failing outright if it took more than a
  few seconds — which, on a consumer drive, it does. Uploads now happen outside
  the database lock.
- **Restoring from remote storage stopped needing a copy of the whole save on
  the server's disk.** A restore staged every file of the snapshot locally
  before sending any of it, so a 10 GB library needed 10 GB free on the server.
  It now streams a piece at a time (a few MB), and a download that gets cut
  short is reported as an error instead of quietly producing a short file.
- **The terminal install could not sync at all.** Since 1.1.0 `hoard` has been a
  thin client of the sync service, but the published tarball only ever contained
  `hoard` — never the `hoardd` engine it talks to. Installing from the terminal
  produced a command that could not start or reach a service, which is exactly
  what the headless install is for. The tarball now carries both halves, and CI
  refuses to publish one without the other.
- **Which engine ran no longer depends on who started it.** With the app and the
  terminal install both present, the running engine could be either copy
  depending on `PATH` order and which client woke it. The installed service is
  now the single authority on that, and clients follow it.
- **In-app updates on SteamOS, Bazzite and other atomic systems.** The updater
  offered an `.rpm` on any machine with `rpm` present, including images whose
  `/usr` is read-only — so the download succeeded and the install could not
  possibly apply. It now picks the format the machine can actually install, the
  same way the terminal installer does.

## [1.1.1] — 2026-08-02

### Added
- **A shareable card at the bottom of Hoard-Wrapped.** The recap now ends in a
  wide camera button that opens your card: photo, name, a random line that
  riffs on your most-played game (22 games, eight languages — play a Fallout
  and it says "war never changes"), your stats for the last week, month or
  year, and a row of cubes for that range (a week is seven big ones). Photo,
  name, line and range are editable and stay **on this device only** — nothing
  is uploaded or synced. A separate camera button takes the shot and drops the
  PNG in your gallery (`Pictures/Hoard/`), branded with hoard.services both on
  the image and in its PNG metadata.
- **Link a cloud save by picking the game, not the folder.** "Link to this
  machine" now lists the games detection already found here, best name match
  first, so a save synced from another device can be bound in one click.
  Games whose folder another save already tracks are left out, and the folder
  picker stays as the fallback for what detection genuinely missed.

### Fixed
- **Self-hosted sync was dead in 1.1.0 if you only ever signed in through the
  app.** Moving the engine into the background service also moved where it
  looks for your session: it read only `config.toml`, which just the CLI
  (`hoard login --token`) writes, while the app keeps its own. So the service
  started with no session, no save was ever backed up, and all the window could
  say was "the sync service is offline". The service now uses the app's session
  first and keeps `config.toml` as the headless fallback — nothing to redo, it
  picks up the session you already have on the next start.
- **"The sync service is offline" now says why, and offers the fix.** The
  reason existed inside the service and was dropped on the way to the window.
  It travels now: no session, a keyring that won't hand it over, an expired
  session — each with its own sentence, the raw error underneath for a bug
  report, and a "Sign in again" button on the cases that actually fixes.
- **The service takes ownership of the saved session.** When it starts from a
  session that was left in the file (a client that had no service to hand it
  to, or a keyring that was locked at the time), it now stores it in the
  keyring itself. On macOS that's what stops the password prompt on every
  engine start, since a keychain item only authorises the binary that created
  it.
- **The app re-hands its session to a service that has none.** If the service
  reports "no session" while the app has one, it hands it over instead of
  waiting out a backoff that can't fix anything on its own.
- **"Link to this machine" opened the file manager again.** The 1.0.4 UI
  rewrite dropped the wiring for the link dialog added in 1.0.3, so the button
  went straight to the OS folder picker — making you hand-find a save folder
  Hoard had already detected. The dialog is back.

## [1.1.0] — 2026-07-28

### Added
- **Hoard keeps syncing with the app closed.** The sync engine moved out of
  the window and into a local service (`hoardd`) that starts with your session
  and stays resident: the desktop app and the `hoard` CLI are now thin clients
  that talk to it over a local socket. Close the app mid-game and your saves
  still get backed up; open it again and it just attaches to the service
  that was already running. On Linux the service also sends the native
  notifications, so a finished backup tells you even with no window open
  (Windows and macOS still notify from the app).
- **Real game covers, in the shape covers are.** The panel now asks Steam for
  each game's vertical 2:3 art instead of the 460×215 store banner, so a card
  shows the actual cover instead of a center-cropped strip of one. Games with
  no vertical art keep their banner, letterboxed over a blurred blow-up of
  itself rather than cropped to a third of the image. You can frame the whole
  grid as 2:3 posters or as squares (toolbar, top right — the square is there
  for custom art that isn't a poster), and your own image still beats both:
  hover a cover and click the pencil in its corner.
- **Redesigned dashboard.** The list of rows is now a grid of cover cards, each
  one carrying what the row had no room for: last save, total size across
  versions, stored-version count, a per-game menu (rename, pause, history) and
  a status pill that always speaks for *this* device — the cloud's version
  rides in a separate chip over the cover. A summary bar at the bottom totals
  games, versions, size and last backup.
- **Sniper scope (magnifier) in Hoard Screen.** A lens — circle or square —
  that shows whatever is under it magnified (×1–×4), sniper-style. Drag and
  resize it anywhere; clicks pass through to the game, and a crosshair draws
  on top of it unmagnified. Windows-only capture for now; while a scope is
  active the overlay is excluded from recordings/OBS (it has to be, or the
  lens would magnify itself).
- **Layers panel in Hoard Screen.** An ordered list of everything on the
  overlay: click to select, arrows to decide what draws over what. New
  crosshairs start above everything; widgets always float over placed apps.
- **Crosshair widget in Hoard Screen.** The overlay grows its first
  non-capture widget: a procedural crosshair (cross, ×, dot or circle) with
  color, opacity, size, thickness, center gap, center dot and outline — all
  editable live from the Screen panel, per monitor or mirrored. It renders
  through the same compositing path on every OS, is always click-through,
  and stays pixel-crisp at any size.

### Changed
- **Restores skip what your disk already has.** Before downloading a version,
  the client indexes the live folder by content: any file whose contents
  already sit there is copied locally instead of fetched. Restoring a 400 MB
  Factorio save after a small change now moves single-digit megabytes over the
  network.

### Fixed
- **Dismissing a message from the bell now sticks.** Dismissing only removed
  it from that window: the next time the app checked in — a restart, or a
  minute later — the server sent it back and it reappeared, forever. The
  dismissal is now recorded on the server, so a message you close stays closed
  on every machine you sign in from and after a reinstall. (Operator
  broadcasts also reach the bell again at all, which they hadn't since 1.0.4.)
- **Updating on Windows no longer trips over the sync service.** With the
  service now outliving the window, the installer had to overwrite a file the
  daemon was holding open, and the update failed — leaving the app running
  without its service. The installer stops the service (and the overlay)
  before replacing anything, and the in-app updater downloads the installer
  that does so.
- **Saves no longer get tracked under an app's name.** A background app that
  happened to be busy while a save folder changed could be credited with it,
  so the panel grew entries called "ChatGPT", "opencode" or "Codex … Setup"
  pointing at another game's folder — and since each wrong name made a new
  entry, they piled up. AI/desktop apps, capture tools (OBS, Streamlabs) and
  file-sync clients (Dropbox, Nextcloud, Syncthing, …) are no longer taken for
  games, the same folder can't be tracked twice under different names, and
  entries already poisoned are dropped when a real game covers that folder.
- **The cloud panel no longer goes stale in silence.** A background task that
  died could leave the app showing versions that no longer matched the cloud,
  with nothing on screen saying so; the engine now watches the cloud itself,
  restarts the task that died, and says out loud when its view is stale.
- **A locked keyring can't freeze the app any more.** If the system keyring
  never answered (locked wallet, no unlock prompt), the engine hung and the
  service refused to stop. Keyring reads now give up after 5 seconds with a
  reason you can read.
- **Hoard Screen editor can no longer lose track of the overlay.** The editor
  now re-syncs with the overlay process every few seconds (and on open), so a
  panel that is really on screen — e.g. a TikTok capture while gaming — can
  always be moved or removed even if the app's own copy of the layout went
  stale (reload, missed event). The overlay also shuts itself down if the app
  dies instead of lingering as an unremovable ghost.

## [1.0.4] — 2026-07-18

### Added
- **Sort the panel.** Order the dashboard's games by last backup (new
  default) or by cloud size. Cloud saves now carry their real "last backup"
  time, so the recency sort works on Hoard Cloud too.
- **Cloud size at a glance.** Every game row in the panel shows the space it
  occupies in the cloud (and only in the cloud — local footprints live in
  the Library, clearly labelled as such).
- **Bulk-delete versions.** History grew a checkbox per version plus
  select-all: tick as many as you want and delete them in one confirmed go
  instead of one dialog per version.
- **Max versions per game.** A per-account cap on stored versions, set right
  in the panel (empty = unlimited, like before). The server enforces it after
  every backup and prunes immediately when you lower it — oldest versions go
  first; pinned versions and the newest one are never touched. If the new cap
  would delete anything, a confirmation dialog first tells you exactly how
  many versions are about to go (server-side dry-run, so the number is real).
  Works on Cloud and self-hosted (`hoard snapshots max-versions` in the CLI,
  same preview + `[y/N]` prompt, `--yes` to skip).

### Fixed
- **Leaner startup sync.** When several games need restoring at once (e.g.
  first launch of the day), the app now fetches the cloud save list once for
  the whole batch instead of once per game — faster startup and fewer
  requests.

### Changed
- **Faster cloud sync.** Backups now hash and upload several files at a time,
  and restores download several at a time, instead of strictly one by one.
  Saves made of many small files — the common case — sync noticeably faster
  in both directions.
- **Local vs. server sizes, labelled.** The Library's tracked-games header
  (local, this machine) and each card's size pill (server-side) now carry
  icons and tooltips saying which is which, so the two totals can no longer
  be confused.
- **Cloud poll cadence is now fixed (60 s).** The `/v1/cloud/sync` fallback
  poll is no longer a preference — Realtime push already delivers changes
  instantly, so a faster poll bought nothing and a hand-edited `prefs.json`
  could hammer the server. Existing prefs files keep loading; the old key is
  simply ignored.
- **Server: internal storage maintenance.** Background housekeeping of how
  the cloud tier stores snapshot data internally. No user-facing changes:
  quotas, sizes shown in the app and download behavior are identical.
- **Server: per-device rate limit on polling endpoints.** `/v1/cloud/sync`,
  `/v1/devices`, `/v1/notifications` and `/v1/presence/heartbeat` are now
  capped per (user, device, endpoint) — 10 requests/minute by default
  (`[server.rate_limit] poll_per_minute`, cloud mode). The official client
  polls each at most twice a minute, so only modified or misconfigured
  clients ever see the 429 (which carries `Retry-After`). The client now
  sends its device fingerprint on sync/notifications so the cap is truly
  per machine, and the devices-feed refresh floor went from 2 s to 10 s so
  many-device accounts stay well under the cap.

## [1.0.3] — 2026-07-15

Sync you can trust, and an app that feels alive. Three deep fixes end the
"reload Steam on both devices" dance and the download-timeout loop; on top of
that, see every machine on your account live, hear from the dev through an
in-app bell, and pick a theme.

### Added
- **The Eye: your devices, live.** (Cloud) A header panel listing every
  machine on the account — online dot, which games each one is running right
  now and for how long. Agents heartbeat every 30 s and beat instantly when a
  game starts or stops, so launching a game on the Deck shows on the desktop
  in a second or two; a crashed machine simply ages out of the window instead
  of staying green. Desktop and CLI daemon both report.
- **The bell: announcements from the dev.** (Cloud) Operator broadcasts land
  in seconds over Realtime push (cursor-based polling as fallback, so nothing
  is ever re-delivered), render a mini-markdown subset, can carry an action
  button and expire on their own. Only the operator can send one — rows are
  inserted via direct service-role SQL, there is no HTTP write path.
  Dismissals sync server-side: dismissed on one device, gone on all of them.
- **Themes.** Obsidian (the classic dark), Quartz (light) or Auto to follow
  the OS scheme, plus an accent-colour picker — all in Settings. A pure
  CSS-variable re-skin that persists locally.
- **Link a cloud save without hunting for the folder.** When a save lives in
  the cloud but isn't linked on this machine, the link dialog now leads with
  the folders detection already found here — one click and done. The folder
  picker stays as the fallback, and a never-scanned machine is offered the
  scan instead of a false "nothing found".
- **Rename works on Hoard Cloud saves.** The cloud grew the rename endpoint
  the self-hosted server already had; duplicate labels are rejected cleanly.
- **Wrapped: browse any year.** The playtime recap grew a year picker —
  every year with playtime, latest first.
- **Operator tools** in `tools/`: the broadcast sender
  (`send-notification.sh`) and a single-file metrics dashboard.

### Fixed
- **Saves from another device now arrive without reloading Steam.** On the
  Steam Deck, Proton often leaves zombie processes behind after a game
  closes, so the engine kept believing the game was still running and held
  the cross-device restore forever — the hold itself is deliberate (never
  swap saves under a live game), but it had no way out. Zombie processes no
  longer count as running, a held restore is delivered the moment the game
  actually stops, and while it waits the app says so ("update ready — waiting
  for the game to close") instead of staying silent. Failed backups also
  retry on a 10-minute backoff instead of wedging restores until the next
  file event.
- **A Cloud session can no longer die permanently.** Two internal refresh
  paths could race over the same refresh token, and losing that race revoked
  the whole token family — sync stopped for good until re-login plus a
  restart. Every refresh now goes through one serialized path that re-reads
  the token from disk and collapses bursts into a single request. If a
  session does expire, the daemon announces it once, re-checks quietly, and
  everything — refresher and realtime push — reconnects on its own after
  `hoard login`, no restart needed. Daemon boot also survives starting before
  the network is up instead of exiting.
- **Big saves no longer die with "operation timed out".** Snapshot transfers
  ran on an HTTP client whose 60-second total timeout covered the response
  body too, so any download longer than a minute (Paradox-sized saves) was
  killed mid-stream and retried in a loop — and slow uploads could hang the
  "Uploading…" pill the same way. Transfers now use dedicated streaming
  clients: no total cap, a stall detector on downloads, TCP keepalive on
  uploads.

## [1.0.2] — 2026-07-12

The open-source release. The whole app — including the Pro layer — now lives in
one AGPL repo, the CLI grows into a first-class frontend, and Hoard Wrapped is
free for everyone. Plus an official Docker image, packaging for more distros,
and a round of detection and reliability fixes.

### Added
- **The Pro layer is now open source, in this repo.** Hoard Screen (the in-game
  overlay) and Hoard Wrapped (the year-in-games recap) ship as regular AGPL
  crates. The paywall isn't the code — the Hoard Screen entitlement is signed
  server-side, so anyone can build it but only Cloud unlocks it. There's nothing
  to patch out locally.
- **Hoard Wrapped is free for everyone.** The playtime recap renders for Cloud
  and self-hosted alike, with no gate — a two-mode engine that generates the
  recap server-side on Cloud and locally when self-hosted.
- **The CLI is now a full frontend of the shared engine.** `hoard` and the
  desktop app run the exact same `hoard-agent` core, so every feature lands in
  both. New: an interactive `hoard login` flow that no longer needs a
  hand-pasted token.
- **Sign in the CLI by pairing a device.** Cloud login on a headless box can now
  be approved from an already-signed-in device instead of copying credentials
  around, with a `/link` page to complete the pairing.
- **More install options.** An official multi-arch Docker image on GHCR
  (`ghcr.io/rleeon/hoard`, amd64 + arm64) — `docker compose pull && docker
  compose up -d` to update instead of building on your box — plus `.rpm` and
  Snap packages for the desktop app.
- **Reclaim archived games from the app.** Games you archived to free quota now
  show up in Library and History with a **Reactivar** action, so bringing one
  back no longer means digging through the CLI.

### Fixed
- **AppImage on SteamOS / Bazzite and other newer distros.** The bundle no
  longer ships its own `libwayland-client`/`libEGL`/`libGL`/`libgbm` — those
  now resolve from the host, fixing the solid-white window and
  `could not create default EGL display: EGL_BAD_PARAMETER` that forced users
  to launch with `LD_PRELOAD`.
- **Sign-in did nothing under the AppImage.** Outward links (OAuth sign-in,
  upgrade/billing, terms) now open through a Rust `open_external` command that
  strips the AppImage-injected loader env, so the browser starts against the
  host's libraries instead of Hoard's bundled (mismatched) ones and actually
  appears.
- **Detection sweep.** Several fixes to game/save detection and the backup
  queue, so more games are found automatically and fewer get stuck.
- **No more phantom "game started" flaps.** A brief CPU dip on a correlation
  match is now debounced instead of flapping the running-game state.
- **One agent per machine.** A single-instance lock stops two daemons from
  rotating the same token and 401-ing each other's syncs.
- **Safer self-hosted upgrades.** `hoard-server upgrade` refuses to run inside a
  container and points you at rebuilding the image instead of swapping a binary
  that a `docker compose pull` will overwrite.

### Changed
- **Failed syncs are now visible.** Bandwidth-window rejections are recorded in
  `sync_log` alongside quota rejections, so the sync failure rate is no longer
  invisible.
- **Storage downgrade grace widened to 30 days** (was 14) — more room before a
  plan change trims your ceiling.
- **Community docs in the repo.** Added CONTRIBUTING, a self-hosting guide, a
  funding breakdown, and a GitHub Sponsor button.
- CI now runs only on version tags, pull requests, and manual dispatch —
  routine branch pushes (including docs-only edits) no longer spend Actions
  minutes. Validate locally with `cargo check` + `pnpm check` before pushing.

## [1.0.1] — 2026-07-09

The reliability release. A single-PC data-loss window in Global Sync is closed
for good, cloud limits get roomier across the board, and running out of quota
is no longer a dead end — you can now buy your way *down* by archiving the
whales instead of deleting anything.

### Added
- **Reclaim quota without deleting a single byte.** When your live saves push
  past the plan ceiling, a new dialog ranks your games by footprint and lets
  you archive the heaviest ones. Archiving frees the quota **instantly**
  (refcount drops, `/v1/me` reflects it on the next poll) while the cloud copy
  is frozen and stays downloadable for a 7-day grace window before a cron
  purges it. Your local save is never touched, and the whole thing is
  reversible the moment you upgrade — it's an escape hatch, not a guillotine.
- **Wrapped credits playtime for *any* Steam game you actually run** — even
  ones with no local save to capture and no catalog entry (online-only titles,
  private servers, War Selection, and friends). When the agent sees a process
  launch from its Steam install dir, it attributes the time. Nothing gets
  enrolled and the "Played, not backed up" list stays clean; Proton, runtimes
  and SteamVR are filtered out so they never book phantom hours.

### Changed
- **Cloud limits, meaningfully bigger.** Storage: Free **1 → 2 GB**, Pro
  **25 → 100 GB**. Per-save ceiling: Free **200 MB → 1 GB**, Pro **2 → 10 GB**.
  Rolling 15-minute bandwidth window: Free **→ 3 GB**, Pro **→ 15 GB** (kept
  above the max single-save size so a first upload can never wedge itself
  behind its own window). The Pro base tier no longer pins a per-user storage
  override, so raising the plan default now actually reaches existing
  subscribers on renewal instead of being shadowed by a stale `storage_gb`.
- **Account screen: dropped the redundant "Compare plans" button** and its
  modal — one fewer detour between you and the upgrade CTA.

### Fixed
- **Global Sync can no longer clobber an in-progress save (real data loss).**
  With Sync on, three independent code paths — the SSE/poller instant pull, the
  reconciliation sweep, and the pre-launch barrier — bypassed the live-session
  guards. On a *single* PC that meant an automatic pull could re-apply the last
  uploaded version on top of progress the autosave hadn't captured yet, and
  those intermediate saves were never versioned at all (reproducible loss with
  R.E.P.O.). Every automatic pull now waits for the game to close and the save
  to settle. The legitimate multi-device path is untouched: an idle machine
  still pulls the new version immediately, and genuine divergence is resolved by
  upload-conflict reconciliation rather than a silent overwrite.
- **In-progress work is versioned in seconds, not left in a queue.** When a
  pull is deferred for a live session and there are un-uploaded local changes,
  the agent now pushes them immediately — skipping the data-saving interval —
  instead of parking them in the backup queue. What you played exists as a cloud
  version within seconds even if it isn't the version you ultimately keep; if
  the cloud was ahead, upload-conflict reconciliation versions both sides.
- **"Export all data" can't hang forever anymore.** An export job that died
  mid-build (worker restart) left a phantom `running` row that blocked every
  subsequent attempt. A reaper now marks jobs stale after 1h so you can retry,
  and the button stays responsive even when the delivery email never lands.
- **The reclaim-storage dialog shows real game names** instead of a wall of
  "main", and a failed load surfaces a clear message with a retry button
  instead of a raw error string.
