"""Backend of the Hoard Decky plugin.

Game Mode has no desktop notifications: gamescope does not show them, so a
backup that failed at 3 a.m. on a handheld simply never reaches anyone. This
backend talks to the user's `hoardd` over its local socket, the same way the
desktop app and `hoard sync run` do. hoardd decides every notification; in Game
Mode this plugin claims them and the frontend shows them as Steam toasts, and
outside it they stay on the system's own road, so nothing appears twice. The
switches live in hoardd too, and are the same ones the app and the CLI move. The
journal fills the Recent panel in the Quick Access Menu.

Protocol (hoard-core `ipc`): every frame is a big-endian u32 length plus JSON.
The client says `hello`, the daemon answers `welcome` with its journal cursor,
and a `subscribe` from that cursor streams every new event. Requests that are
not the subscription go over a short connection of their own.
"""

from __future__ import annotations

import asyncio
import glob
import json
import os
import pwd
import shutil
import struct
import subprocess
import time

import decky

PROTOCOL = 1
CLIENT = "hoard-decky 0.2.0"
RECENT = 30
RETRY_SECS = 5
STATUS_POLL_SECS = 10
MAX_FRAME = 8 * 1024 * 1024
CAP_NOTICES = "notices"
CAP_DETECTION = "detection"
SWITCHES = (
    "backup_success",
    "backup_problems",
    "restore_success",
    "restore_problems",
    "game_activity",
    "updates",
)

FLATPAK_ID = "services.hoard.saves"

# What sd_booted() looks at. On SteamOS/Bazzite, systemd is the init, so we
# start the user unit if it exists and otherwise launch hoardd directly (covers
# disabled autostart, Flatpak where XDG autostart never runs in Game Mode, and
# DroidDeck where systemd is not running at all).
SYSTEMD_BOOTED = "/run/systemd/system"
SYSTEMD_UNITS = ("hoard-sync.service", "hoardd.service")
SPAWN_EVERY_SECS = 60
DROIDDECK_FEX = "/usr/local/bin/droiddeck-fex"
ELF_MACHINES = {0x3E: "x86_64", 0xB7: "aarch64"}


class IpcError(RuntimeError):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def user_runtime_dir() -> str:
    user = getattr(decky, "DECKY_USER", None)
    if user:
        try:
            return f"/run/user/{pwd.getpwnam(user).pw_uid}"
        except KeyError:
            pass
    return f"/run/user/{os.getuid()}"


def socket_path() -> str:
    # On SteamOS Decky starts backends without the user's session environment,
    # so XDG_RUNTIME_DIR is not the first place to look: hoardd binds under
    # /run/user/<uid>/hoard. A Flatpak hoardd sees the same path from inside,
    # but on the host it lives in the app's private runtime dir. DroidDeck
    # (SteamOS inside an Android app) has no /run/user at all; its loader runs
    # inside the session, whose runtime dir is /run/droiddeck, and hoardd also
    # falls back to ~/.local/share/hoard/hoardd.sock when XDG_RUNTIME_DIR is unset.
    run = user_runtime_dir()
    candidates = [
        f"{run}/hoard/hoardd.sock",
        f"{run}/.flatpak/{FLATPAK_ID}/xdg-run/hoard/hoardd.sock",
    ]
    session = os.environ.get("XDG_RUNTIME_DIR")
    if session:
        candidates.append(f"{session}/hoard/hoardd.sock")
    candidates.append(os.path.join(decky_home(), ".local", "share", "hoard", "hoardd.sock"))
    return next((p for p in candidates if os.path.exists(p)), candidates[0])


def decky_home() -> str:
    return getattr(decky, "DECKY_USER_HOME", None) or os.path.expanduser("~")


def daemon_binary() -> str | None:
    """The hoardd to start when the service is down. Core installer path first,
    then the AppImage's staged stable copy, then PATH, then DroidDeck's
    unpacked AppImages (newest first)."""
    home = decky_home()
    candidates = [
        os.path.join(home, ".local", "bin", "hoardd"),
        os.path.join(home, ".local", "share", "hoard", "bin", "hoardd"),
    ]
    on_path = shutil.which("hoardd")
    if on_path:
        candidates.append(on_path)
    unpacked = []
    pattern = os.path.join(
        home, ".cache", "droiddeck", "appimages", "*", "app", "usr", "bin", "hoardd"
    )
    for path in glob.glob(pattern):
        try:
            unpacked.append((os.path.getmtime(path), path))
        except OSError:
            continue
    candidates += [path for _, path in sorted(unpacked, reverse=True)]
    return next((c for c in candidates if os.path.isfile(c) and os.access(c, os.X_OK)), None)


def flatpak_installed() -> bool:
    if not shutil.which("flatpak"):
        return False
    home = decky_home()
    return any(
        os.path.exists(p)
        for p in (
            os.path.join(home, ".local", "share", "flatpak", "app", FLATPAK_ID, "current"),
            os.path.join("/var/lib/flatpak/app", FLATPAK_ID, "current"),
        )
    )


def find_systemd_unit() -> str | None:
    """Find an installed user unit for hoardd without querying systemctl when
    none is present (for example when autostart is turned off or on Flatpak)."""
    home = decky_home()
    dirs = (
        os.path.join(home, ".config", "systemd", "user"),
        "/etc/systemd/user",
        "/usr/lib/systemd/user",
    )
    for unit in SYSTEMD_UNITS:
        if any(os.path.isfile(os.path.join(d, unit)) for d in dirs):
            return unit
    return None


def daemon_argv(binary: str) -> list[str]:
    """DroidDeck runs an x86-64 AppImage on the phone through FEX, and the
    hoardd inside it needs the same."""
    try:
        with open(binary, "rb") as f:
            head = f.read(20)
    except OSError:
        return [binary]
    machine = (
        ELF_MACHINES.get(int.from_bytes(head[18:20], "little"))
        if head[:4] == b"\x7fELF"
        else None
    )
    if machine and machine != os.uname().machine and os.access(DROIDDECK_FEX, os.X_OK):
        return [DROIDDECK_FEX, "run", "--mode", "on", "--", binary]
    return [binary]


def host_env() -> dict:
    """The loader is a frozen Python that points LD_LIBRARY_PATH at its own
    libraries; hoardd and systemctl need the system's."""
    env = dict(os.environ)
    orig = env.pop("LD_LIBRARY_PATH_ORIG", None)
    if orig:
        env["LD_LIBRARY_PATH"] = orig
    else:
        env.pop("LD_LIBRARY_PATH", None)
    return env


def service_env() -> dict:
    """Environment for starting hoardd or calling systemctl --user. Decky often
    runs without the user's session env on SteamOS, so fill XDG_RUNTIME_DIR and
    the session bus when /run/user/<uid> exists (leaving DroidDeck's own
    XDG_RUNTIME_DIR untouched)."""
    env = host_env()
    env.setdefault("HOME", decky_home())
    run = user_runtime_dir()
    if os.path.isdir(run):
        env.setdefault("XDG_RUNTIME_DIR", run)
        bus = f"{run}/bus"
        if os.path.exists(bus):
            env.setdefault("DBUS_SESSION_BUS_ADDRESS", f"unix:path={bus}")
    return env


async def write_frame(writer: asyncio.StreamWriter, msg: dict) -> None:
    body = json.dumps(msg).encode()
    writer.write(struct.pack(">I", len(body)) + body)
    await writer.drain()


async def read_frame(reader: asyncio.StreamReader) -> dict:
    (size,) = struct.unpack(">I", await reader.readexactly(4))
    if size > MAX_FRAME:
        raise ValueError(f"frame of {size} bytes")
    return json.loads(await reader.readexactly(size))


async def handshake(reader, writer) -> dict:
    await write_frame(
        writer,
        {
            "frame": "hello",
            "protocol": PROTOCOL,
            "client": CLIENT,
            "caps": [CAP_NOTICES, CAP_DETECTION],
        },
    )
    frame = await read_frame(reader)
    if frame.get("frame") == "rejected":
        raise RuntimeError(
            f"hoardd {frame.get('daemon_version')} refused protocol {PROTOCOL}: {frame.get('reason')}"
        )
    if frame.get("frame") != "welcome":
        raise RuntimeError(f"unexpected first frame {frame.get('frame')!r}")
    return frame


async def request(op: dict, timeout: float = 15.0) -> dict:
    """One request over its own connection; returns the reply's payload. The
    whole exchange, handshake included, sits under `timeout`: a daemon that
    accepts and never answers must not leave a button spinning forever."""
    return await asyncio.wait_for(_request(op), timeout)


async def _request(op: dict) -> dict:
    reader, writer = await asyncio.open_unix_connection(socket_path())
    try:
        await handshake(reader, writer)
        await write_frame(writer, {"frame": "request", "id": 1, "request": op})
        while True:
            frame = await read_frame(reader)
            if frame.get("frame") == "reply" and frame.get("id") == 1:
                reply = frame["reply"]
                if reply.get("result") != "ok":
                    code = str(reply.get("error") or "internal")
                    detail = reply.get("message") or reply.get("reason") or reply.get("op") or code
                    raise IpcError(code, str(detail))
                return reply
    finally:
        writer.close()


def ok_reply(**fields) -> dict:
    return {"ok": True, **fields}


def err_reply(err: Exception) -> dict:
    if isinstance(err, IpcError):
        return {
            "ok": False,
            "code": err.code,
            "unsupported": err.code == "unsupported",
            "error": plain_error(str(err)),
        }
    if isinstance(err, (FileNotFoundError, ConnectionRefusedError)):
        return {
            "ok": False,
            "code": "unreachable",
            "unsupported": False,
            "error": "Hoard's sync service is not running",
        }
    return {
        "ok": False,
        "code": "internal",
        "unsupported": False,
        "error": plain_error(str(err)),
    }


def game_mode() -> bool:
    """Is Steam running inside gamescope? The test the desktop app makes on its
    own environment, on Steam's: this backend is started by Decky's service, long
    before any session, so its own says nothing, and it outlives the switch between
    Game Mode and Desktop Mode."""
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            with open(f"/proc/{pid}/comm") as f:
                if f.read().strip() != "steam":
                    continue
            with open(f"/proc/{pid}/environ", "rb") as f:
                env = f.read().split(b"\0")
        except OSError:
            continue
        for var in env:
            if var.startswith(b"GAMESCOPE_WAYLAND_DISPLAY="):
                return True
            if var.startswith(b"XDG_CURRENT_DESKTOP=") and b"gamescope" in var.lower():
                return True
    return False


def plain_error(error: str) -> str:
    """The engine's errors are written for logs. A toast gets the gist; the
    full text stays in hoardd's log."""
    e = (error or "").lower()
    if "error sending request" in e or "connection refused" in e or "dns error" in e:
        return "can't reach the server"
    if "timed out" in e or "timeout" in e:
        return "the server took too long to answer"
    if " 401" in e or "unauthorized" in e:
        return "signed out, open Hoard to sign in again"
    if "no space left" in e:
        return "the disk is full"
    if "permission denied" in e:
        return "a file could not be read (permission denied)"
    return error if len(error) <= 110 else error[:107] + "..."


def engine_problem(engine: dict) -> str:
    """Why the engine is down, in a line for the panel. The service answering
    says nothing about the engine: between boot and the first login a locked
    keyring keeps it down while the socket is up and well."""
    if engine.get("running"):
        return ""
    reason = engine.get("reason") or "unknown"
    if reason == "no_session":
        return "Signed out"
    if reason == "session_expired":
        return "Session expired, sign in again"
    if reason == "keyring_unreadable":
        if engine.get("keyring") in ("missing", "locked"):
            return "Waiting for the system keyring. If it stays like this, sign in again"
        return "The system keyring won't hand over the session, sign in again"
    if engine.get("last_error"):
        return plain_error(engine["last_error"])
    return "Starting"


def size(n: int) -> str:
    val = float(n)
    for unit in ("B", "KB", "MB", "GB"):
        if val < 1024 or unit == "GB":
            return f"{val:.0f} {unit}" if unit == "B" else f"{val:.1f} {unit}"
        val /= 1024
    return f"{val} B"


class Plugin:
    def __init__(self):
        self.connected = False
        self.error = ""
        self.running = False
        self.problem = ""
        self.engine_reason = "unknown"
        self.is_cloud = False
        self.daemon_version = ""
        self.server = ""
        self.watched = 0
        self.names: dict[str, str] = {}
        self.slugs: dict[str, str] = {}
        self.slots: list[dict] = []
        self.recent: list[dict] = []
        self.unnamed: set[str] = set()
        self.epoch = ""
        self.switches: dict | None = None
        self.scan_note: dict | None = None
        self.can_notice = False
        self.claiming = False
        self.writer: asyncio.StreamWriter | None = None
        self._write_lock: asyncio.Lock | None = None
        # Set by a goodbye: somebody stopped the service on purpose, and starting
        # it again from here would undo that. Cleared by the next handshake.
        self.stopped = False
        self.child: subprocess.Popen | None = None
        self.next_spawn = 0.0
        self.no_binary_said = False

    # ---- naming

    def name_of(self, ev: dict) -> str:
        # `label` is the save slot name inside a game ("main" unless the user
        # renamed it), so the game comes first and the label only when it says
        # something.
        sid = ev.get("save_id", "")
        game = self.names.get(sid) or self.slugs.get(sid) or ev.get("game_slug") or "a save"
        if game == game.lower() and " " not in game:
            game = game.replace("-", " ").title()
        label = ev.get("label") or ""
        return f"{game} ({label})" if label and label != "main" and label not in game else game

    def describe(self, ev: dict) -> tuple[str, str, str] | None:
        kind = ev.get("type")
        name = self.name_of(ev)
        if kind == "backup_started":
            return None
        if kind == "backup_success":
            if ev.get("already_landed"):
                return ("info", "Already up to date", name)
            return ("ok", "Save backed up", name)
        if kind == "backup_failed":
            retry = " Hoard will retry." if ev.get("will_retry") else ""
            return ("error", "Backup failed", f"{name}: {plain_error(ev.get('error', ''))}.{retry}")
        if kind == "backup_throttled":
            return ("warn", "Backup delayed", f"{name}, retrying in {ev.get('retry_after_secs')} s")
        if kind == "backup_too_large":
            body = f"{name} is {size(ev.get('actual_bytes', 0))}, the limit is {size(ev.get('limit_bytes', 0))}"
            return ("error", "Save too large", body)
        if kind == "backup_quota_full":
            return ("error", "Storage full", f"{name} was not uploaded")
        if kind == "backup_trimmed":
            return ("warn", "Partial backup", f"{name}: {ev.get('omitted_files')} files left out")
        if kind == "backup_files_unreadable":
            return ("warn", "Some files could not be read", f"{name}: {ev.get('count')} files")
        if kind == "backup_needs_attention":
            return ("error", "Backup needs attention", f"{name}: {plain_error(ev.get('error', ''))}")
        if kind == "backup_attention_cleared":
            return ("ok", "Backup back to normal", name)
        if kind == "backup_skipped_empty":
            if ev.get("likely_wrong_path"):
                return ("warn", "Nothing to back up", f"{name}: the save folder may be the wrong one")
            return ("info", "Nothing to back up", name)
        if kind == "save_auto_restored":
            return ("ok", "Save restored", name)
        if kind in ("save_auto_restore_failed", "save_auto_restore_stuck"):
            return ("error", "Restore failed", f"{name}: {plain_error(ev.get('error', ''))}")
        if kind == "save_auto_restore_recovered":
            return ("ok", "Restore back to normal", name)
        if kind == "restore_deferred":
            return ("info", "Restore waiting", f"{name}: {ev.get('reason')}")
        if kind == "save_conflicts_backed_up":
            return ("warn", "Conflicting files kept aside", f"{name}: {ev.get('count')} files")
        if kind == "game_started":
            return ("info", "Game detected", name)
        if kind == "game_stopped":
            return ("info", "Game closed", name)
        if kind == "heavy_process_detected":
            if not (self.switches or {}).get("game_activity"):
                return None
            return ("info", "Possible new game spotted", ev.get("name", ""))
        if kind == "backup_scheduled":
            return None
        return ("info", kind or "event", name)

    # ---- event stream

    async def emit_state(self):
        await decky.emit("hoard_state", await self.get_state())

    async def handle(self, entry: dict):
        ev = entry.get("event") or {}
        sid = ev.get("save_id")
        if sid and ev.get("game_slug"):
            self.slugs[sid] = ev["game_slug"]
        if sid and sid not in self.names and sid not in self.unnamed:
            try:
                await self.refresh_status()
            except Exception as e:
                decky.logger.warning(f"status: {e}")
            if sid not in self.names:
                self.unnamed.add(sid)
        described = self.describe(ev)
        if described is None:
            return
        level, title, body = described
        key = f"{self.epoch}:{entry.get('seq')}"
        if any(r["key"] == key for r in self.recent):
            return
        item = {
            "key": key,
            "at": entry.get("at"),
            "level": level,
            "title": title,
            "body": body,
        }
        self.recent.insert(0, item)
        del self.recent[RECENT:]
        decky.logger.info(f"event {ev.get('type')}: {title} / {body}")
        await decky.emit("hoard_event", item)

    async def refresh_status(self):
        reply = await request({"op": "status"})
        engine = reply.get("engine") or {}
        self.daemon_version = reply.get("daemon_version", "")
        self.running = bool(engine.get("running"))
        self.engine_reason = engine.get("reason") or "unknown"
        self.is_cloud = bool(engine.get("is_cloud"))
        self.problem = engine_problem(engine)
        self.server = engine.get("server") or ""
        self.watched = engine.get("watched", 0)
        self.slots = [
            {
                "save_id": s.get("save_id"),
                "name": s.get("display_name") or s.get("save_id"),
                "path": s.get("path", ""),
                "running": bool(s.get("process_running")),
                "armed": bool(s.get("watcher_armed")),
            }
            for s in reply.get("slots") or []
        ]
        for s in reply.get("slots") or []:
            if s.get("display_name"):
                self.names[s["save_id"]] = s["display_name"]

    async def refresh_switches(self):
        if not self.can_notice:
            self.switches = None
            return
        reply = await request({"op": "notification_switches"})
        self.switches = {name: bool(reply.get(name)) for name in SWITCHES}

    async def send_frame(self, writer: asyncio.StreamWriter, frame: dict):
        if self._write_lock is None:
            self._write_lock = asyncio.Lock()
        async with self._write_lock:
            await write_frame(writer, frame)

    def reap_child(self):
        if self.child is not None and self.child.poll() is not None:
            self.child = None

    async def sync_claim(self, force: bool = False):
        """Tell hoardd whether notices have to come here. Only in Game Mode:
        anywhere else the system shows them, and claiming would hide them."""
        wanted = self.can_notice and game_mode()
        writer = self.writer
        if writer is None or (wanted == self.claiming and not force):
            return
        await self.send_frame(
            writer,
            {
                "frame": "request",
                "id": 3,
                "request": {"op": "claim_notices", "active": wanted},
            },
        )
        self.claiming = wanted
        decky.logger.info(f"notices {'claimed' if wanted else 'released'}")

    async def follow(self):
        epoch, cursor = None, None
        while True:
            try:
                reader, writer = await asyncio.open_unix_connection(socket_path())
                try:
                    welcome = await handshake(reader, writer)
                    self.stopped = False
                    self.can_notice = CAP_NOTICES in (welcome.get("caps") or [])
                    fresh = welcome.get("epoch") != epoch
                    since = max(0, welcome.get("cursor", 0) - RECENT) if fresh else cursor
                    epoch = welcome.get("epoch")
                    self.epoch = epoch or ""
                    await write_frame(
                        writer,
                        {
                            "frame": "request",
                            "id": 1,
                            "request": {"op": "subscribe", "since": since},
                        },
                    )
                    self.connected, self.error = True, ""
                    self.writer = writer
                    await self.sync_claim(force=True)
                    try:
                        await self.refresh_status()
                        await self.refresh_switches()
                    except Exception as e:
                        decky.logger.warning(f"status: {e}")
                    await self.emit_state()
                    while True:
                        frame = await read_frame(reader)
                        kind = frame.get("frame")
                        if kind == "event":
                            cursor = frame.get("seq", cursor)
                            await self.handle(frame)
                        elif kind == "reply" and frame.get("reply", {}).get("payload") == "backlog":
                            reply = frame["reply"]
                            for entry in reply.get("entries") or []:
                                await self.handle(entry)
                            cursor = reply.get("cursor", cursor)
                        elif kind == "notice":
                            await decky.emit(
                                "hoard_notice",
                                {
                                    "title": frame.get("title"),
                                    "body": frame.get("body"),
                                    "level": frame.get("level"),
                                },
                            )
                        elif kind == "notification_switches":
                            self.switches = {name: bool(frame.get(name)) for name in SWITCHES}
                            await self.emit_state()
                        elif kind == "scan":
                            note = {k: v for k, v in frame.items() if k != "frame"}
                            self.scan_note = note
                            await decky.emit("hoard_scan", note)
                        elif kind == "resync":
                            decky.logger.warning(
                                f"hoardd: {frame.get('dropped')} events behind, re-reading the journal"
                            )
                            await self.send_frame(
                                writer,
                                {
                                    "frame": "request",
                                    "id": 2,
                                    "request": {"op": "subscribe", "since": cursor},
                                },
                            )
                        elif kind == "goodbye":
                            self.stopped = True
                            raise ConnectionError(frame.get("reason") or "goodbye")
                finally:
                    self.writer, self.claiming = None, False
                    writer.close()
                    self.reap_child()
            except asyncio.CancelledError:
                raise
            except Exception as e:
                self.reap_child()
                absent = isinstance(e, (FileNotFoundError, ConnectionRefusedError))
                if absent:
                    await self.ensure_service()
                message = "Hoard's sync service is not running" if absent else str(e)
                if self.connected or self.error != message:
                    decky.logger.warning(f"hoardd: {message}")
                    self.connected, self.error = False, message
                    await self.emit_state()
            await asyncio.sleep(RETRY_SECS)

    async def ensure_service(self, force: bool = False) -> str:
        """Start hoardd when it is down, unless it left with an explicit goodbye
        (until the user presses Start). Tries the user systemd unit first so
        systemd owns the process when autostart is set up, then a native binary
        or AppImage copy, then Flatpak (whose XDG autostart never runs in Game
        Mode)."""
        if not force and (self.stopped or time.monotonic() < self.next_spawn):
            return ""
        self.next_spawn = time.monotonic() + SPAWN_EVERY_SECS
        env = service_env()
        if os.path.isdir(SYSTEMD_BOOTED) and shutil.which("systemctl"):
            unit = find_systemd_unit()
            if unit:
                action = "restart" if force else "start"
                try:
                    proc = await asyncio.create_subprocess_exec(
                        "systemctl",
                        "--user",
                        action,
                        unit,
                        stdout=asyncio.subprocess.PIPE,
                        stderr=asyncio.subprocess.PIPE,
                        env=env,
                    )
                    try:
                        _, stderr = await asyncio.wait_for(proc.communicate(), timeout=15.0)
                    except asyncio.TimeoutError:
                        proc.kill()
                        await proc.wait()
                        raise
                    if proc.returncode == 0:
                        decky.logger.info(f"hoardd: {action}ed via systemd ({unit})")
                        return ""
                    msg = stderr.decode(errors="replace").strip()
                    decky.logger.warning(f"systemctl {action} {unit} failed: {msg}")
                except Exception as e:
                    decky.logger.warning(f"systemctl {action} {unit} error: {e}")
        return self.spawn_direct(force=force, env=env)

    def spawn_direct(self, force: bool = False, env: dict | None = None) -> str:
        self.reap_child()
        if self.child is not None:
            return ""
        binary = daemon_binary()
        if binary is not None:
            argv = daemon_argv(binary)
            cwd = os.path.dirname(binary)
        elif flatpak_installed():
            argv = ["flatpak", "run", "--command=hoardd", FLATPAK_ID]
            cwd = decky_home()
        else:
            if not self.no_binary_said:
                decky.logger.warning(
                    "hoardd: not running and not found, open Hoard once in Desktop Mode"
                )
                self.no_binary_said = True
            return "hoardd was not found; open Hoard once in Desktop Mode"
        try:
            self.child = subprocess.Popen(
                argv,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
                env=env or service_env(),
                cwd=cwd,
            )
            decky.logger.info(f"hoardd: started {' '.join(argv)}")
            return ""
        except OSError as e:
            decky.logger.warning(f"hoardd: could not start {argv[0]}: {e}")
            return f"could not start hoardd: {e}"

    async def poll_status(self):
        while True:
            await asyncio.sleep(STATUS_POLL_SECS)
            if not self.connected:
                continue
            try:
                await self.sync_claim()
            except Exception as e:
                decky.logger.warning(f"claim: {e}")
            before = (
                self.watched,
                self.server,
                self.slots,
                self.running,
                self.problem,
                self.engine_reason,
                self.is_cloud,
            )
            try:
                await self.refresh_status()
            except Exception as e:
                decky.logger.warning(f"status: {e}")
                continue
            after = (
                self.watched,
                self.server,
                self.slots,
                self.running,
                self.problem,
                self.engine_reason,
                self.is_cloud,
            )
            if after != before:
                await self.emit_state()

    # ---- callables: status and service

    async def get_state(self) -> dict:
        return {
            "connected": self.connected,
            "error": self.error,
            "running": self.running,
            "problem": self.problem,
            "engine_reason": self.engine_reason,
            "is_cloud": self.is_cloud,
            "daemon_version": self.daemon_version,
            "server": self.server,
            "watched": self.watched,
            "slots": self.slots,
            "recent": self.recent,
            "switches": self.switches,
            "scan": self.scan_note,
        }

    async def refresh(self) -> dict:
        if self.connected:
            try:
                await self.refresh_status()
            except Exception as e:
                decky.logger.warning(f"status: {e}")
        return await self.get_state()

    async def sync_now(self) -> str:
        # Prefer BackupAll so hoardd skips paused saves and issues one summary
        # notice; fall back to one BackupNow per watched slot on older daemons.
        try:
            try:
                reply = await request({"op": "backup_all"})
                saves = reply.get("saves") or []
                if not saves:
                    return "no saves are being watched yet"
                failed = [s for s in saves if s.get("error")]
                if failed and len(failed) == len(saves):
                    return plain_error(str(failed[0].get("error")))
                return ""
            except IpcError as e:
                if e.code != "unsupported":
                    raise
            await self.refresh_status()
            if not self.slots:
                return "no saves are being watched yet"
            for slot in self.slots:
                await request({"op": "backup_now", "save_id": slot["save_id"]})
            return ""
        except Exception as e:
            return plain_error(str(e))

    async def backup_save(self, save_id: str) -> dict:
        try:
            await request({"op": "backup_now", "save_id": save_id})
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def list_library(self) -> dict:
        try:
            reply = await request({"op": "list_library"}, timeout=20.0)
            return ok_reply(
                saves=reply.get("saves") or [],
                findings=reply.get("findings") or [],
                server_ok=bool(reply.get("server_ok")),
            )
        except Exception as e:
            return err_reply(e)

    async def set_save_paused(self, save_id: str, paused: bool) -> dict:
        try:
            await request({"op": "set_save_paused", "save_id": save_id, "paused": bool(paused)})
            await self.refresh_status()
            await self.emit_state()
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def set_save_backup_on_close(self, save_id: str, mode: str) -> dict:
        on_close = True if mode == "closing" else False if mode == "saving" else None
        try:
            await request(
                {
                    "op": "set_save_backup_on_close",
                    "save_id": save_id,
                    "on_close": on_close,
                }
            )
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def set_save_local_path(self, save_id: str, path: str) -> dict:
        try:
            await request({"op": "set_save_local_path", "save_id": save_id, "path": path})
            await self.refresh_status()
            await self.emit_state()
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def untrack_save(self, save_id: str) -> dict:
        try:
            await request({"op": "untrack_save", "save_id": save_id})
            await self.refresh_status()
            await self.emit_state()
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def list_snapshots(self, save_id: str, include_deleted: bool = False) -> dict:
        try:
            reply = await request(
                {
                    "op": "list_snapshots",
                    "save_id": save_id,
                    "include_deleted": bool(include_deleted),
                },
                timeout=20.0,
            )
            return ok_reply(snapshots=reply.get("snapshots") or [])
        except Exception as e:
            return err_reply(e)

    async def restore_save(
        self, save_id: str, version_num: int | None = None, backup_first: bool = True
    ) -> dict:
        try:
            op: dict = {
                "op": "restore_version",
                "save_id": save_id,
                "backup_first": bool(backup_first),
            }
            if version_num is not None:
                op["version_num"] = int(version_num)
            # hoardd alone may wait ten minutes for an upload of this save to end.
            reply = await request(op, timeout=1800.0)
            return ok_reply(
                version_num=reply.get("version_num"),
                files_extracted=reply.get("files_extracted", 0),
                bytes_extracted=reply.get("bytes_extracted", 0),
                safety_version=reply.get("safety_version"),
            )
        except Exception as e:
            return err_reply(e)

    async def restart_engine(self) -> dict:
        try:
            await request({"op": "restart_engine"})
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def start_service_now(self) -> dict:
        """Start hoardd (or restart the engine if already up). Works across
        systemd units, direct binaries, AppImage copies, Flatpak and DroidDeck."""
        if self.connected:
            return await self.restart_engine()
        self.stopped = False
        err = await self.ensure_service(force=True)
        if err:
            return {"ok": False, "code": "start_failed", "unsupported": False, "error": err}
        return ok_reply()

    async def set_switch(self, name: str, enabled: bool) -> str:
        try:
            await request(
                {
                    "op": "set_notification_switch",
                    "switch": name,
                    "enabled": bool(enabled),
                }
            )
            return ""
        except Exception as e:
            return plain_error(str(e))

    async def get_sync_prefs(self) -> dict:
        try:
            reply = await request({"op": "get_sync_prefs"})
            return ok_reply(
                prefs={
                    "mode": reply.get("mode", "backup_only"),
                    "automatic_mode": bool(reply.get("automatic_mode")),
                    "backup_on_close": bool(reply.get("backup_on_close")),
                    "backup_wait_secs": int(reply.get("backup_wait_secs", 5)),
                    "conflict_retention_days": int(reply.get("conflict_retention_days", 14)),
                }
            )
        except Exception as e:
            return err_reply(e)

    async def set_sync_pref(self, field: str, value) -> dict:
        change: dict = {"field": field}
        if field == "mode":
            change["mode"] = str(value)
        elif field in ("automatic_mode", "backup_on_close"):
            change["enabled"] = bool(value)
        elif field == "backup_wait":
            change["secs"] = int(value)
        elif field == "conflict_retention":
            change["days"] = int(value)
        else:
            return {"ok": False, "code": "invalid", "unsupported": False, "error": f"unknown setting {field}"}
        try:
            reply = await request({"op": "set_sync_pref", "change": change})
            return ok_reply(
                prefs={
                    "mode": reply.get("mode", "backup_only"),
                    "automatic_mode": bool(reply.get("automatic_mode")),
                    "backup_on_close": bool(reply.get("backup_on_close")),
                    "backup_wait_secs": int(reply.get("backup_wait_secs", 5)),
                    "conflict_retention_days": int(reply.get("conflict_retention_days", 14)),
                }
            )
        except Exception as e:
            return err_reply(e)

    # ---- callables: detection, catalog, updates, session

    async def scan_games(self, deep: bool = False) -> dict:
        try:
            reply = await request({"op": "scan", "deep": bool(deep)}, timeout=300.0)
            return ok_reply(report=reply.get("report"))
        except Exception as e:
            return err_reply(e)

    async def cached_detection(self) -> dict:
        try:
            reply = await request({"op": "cached_detection"})
            return ok_reply(report=reply.get("report"))
        except Exception as e:
            return err_reply(e)

    async def track_detected(
        self,
        game_slug: str,
        local_path: str,
        display_name: str | None = None,
        steam_app_id: int | None = None,
    ) -> dict:
        try:
            op: dict = {
                "op": "track_detected",
                "game_slug": game_slug,
                "local_path": local_path,
            }
            if display_name:
                op["display_name"] = display_name
            if steam_app_id is not None:
                op["steam_app_id"] = int(steam_app_id)
            reply = await request(op, timeout=20.0)
            await self.refresh_status()
            await self.emit_state()
            return ok_reply(save=reply.get("save"))
        except Exception as e:
            return err_reply(e)

    async def adopt_save(
        self, save_id: str, game_slug: str, label: str, local_path: str
    ) -> dict:
        try:
            reply = await request(
                {
                    "op": "adopt_save",
                    "save_id": save_id,
                    "game_slug": game_slug,
                    "label": label,
                    "local_path": local_path,
                },
                timeout=20.0,
            )
            await self.refresh_status()
            await self.emit_state()
            return ok_reply(save=reply.get("save"))
        except Exception as e:
            return err_reply(e)

    async def list_ignored(self) -> dict:
        try:
            reply = await request({"op": "list_ignored"})
            return ok_reply(games=reply.get("games") or [])
        except Exception as e:
            return err_reply(e)

    async def set_ignored(self, slug: str, ignored: bool) -> dict:
        try:
            await request({"op": "set_ignored", "slug": slug, "ignored": bool(ignored)})
            await self.refresh_status()
            await self.emit_state()
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    async def get_catalog_status(self) -> dict:
        try:
            reply = await request({"op": "catalog_status"})
            return ok_reply(catalog=reply)
        except Exception as e:
            return err_reply(e)

    async def refresh_catalog(self) -> dict:
        try:
            reply = await request({"op": "catalog_refresh"}, timeout=120.0)
            return ok_reply(catalog=reply)
        except Exception as e:
            return err_reply(e)

    async def get_update_status(self) -> dict:
        try:
            reply = await request({"op": "update_status"})
            return ok_reply(update=reply)
        except Exception as e:
            return err_reply(e)

    async def apply_update(self, version: str | None = None) -> dict:
        try:
            op: dict = {"op": "apply_update"}
            if version:
                op["version"] = version
            reply = await request(op)
            return ok_reply(update=reply)
        except Exception as e:
            return err_reply(e)

    async def snooze_update(self, hours: int = 24) -> dict:
        try:
            reply = await request({"op": "snooze_update", "hours": int(hours)})
            return ok_reply(update=reply)
        except Exception as e:
            return err_reply(e)

    async def sign_out(self) -> dict:
        try:
            # Clear both session types cleanly, matching the desktop app.
            errors = []
            for op_name in ("forget_session", "forget_server_session"):
                try:
                    await request({"op": op_name})
                except IpcError as e:
                    if e.code not in ("cloud_session_expired", "no_server_session"):
                        errors.append(str(e))
            if errors:
                return {
                    "ok": False,
                    "code": "internal",
                    "unsupported": False,
                    "error": plain_error(errors[0]),
                }
            await self.refresh_status()
            await self.emit_state()
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    # ---- callables: account, pairing, devices, space, caps

    async def get_account_summary(self) -> dict:
        try:
            reply = await request({"op": "account_summary"})
            return ok_reply(summary=reply.get("summary"))
        except Exception as e:
            return err_reply(e)

    async def device_login_start(self) -> dict:
        try:
            reply = await request({"op": "device_login_start"}, timeout=20.0)
            return ok_reply(
                device_code=reply.get("device_code"),
                user_code=reply.get("user_code"),
                verification_uri=reply.get("verification_uri"),
                verification_uri_complete=reply.get("verification_uri_complete"),
                interval_secs=int(reply.get("interval_secs", 3)),
                expires_in_secs=int(reply.get("expires_in_secs", 600)),
            )
        except Exception as e:
            return err_reply(e)

    async def device_login_poll(self, device_code: str) -> dict:
        try:
            reply = await request(
                {"op": "device_login_poll", "device_code": device_code}, timeout=20.0
            )
            status = reply.get("status", "pending")
            if status == "approved":
                await asyncio.sleep(0.5)
                try:
                    await self.refresh_status()
                    await self.emit_state()
                except Exception:
                    pass
            return ok_reply(status=status)
        except Exception as e:
            return err_reply(e)

    async def list_devices(self) -> dict:
        try:
            reply = await request({"op": "list_devices"})
            return ok_reply(devices=reply.get("devices") or [])
        except Exception as e:
            return err_reply(e)

    async def get_local_space(self) -> dict:
        try:
            reply = await request({"op": "local_space"})
            return ok_reply(report=reply.get("report"))
        except Exception as e:
            return err_reply(e)

    async def clear_conflicts(self, save_id: str | None = None) -> dict:
        try:
            op: dict = {"op": "clear_conflicts"}
            if save_id:
                op["save_id"] = save_id
            reply = await request(op, timeout=60.0)
            return ok_reply(freed_bytes=int(reply.get("freed_bytes", 0)))
        except Exception as e:
            return err_reply(e)

    async def get_version_caps(self) -> dict:
        try:
            reply = await request({"op": "get_version_caps"})
            return ok_reply(
                auto_max=reply.get("auto_max"),
                manual_max=reply.get("manual_max"),
            )
        except Exception as e:
            return err_reply(e)

    async def preview_max_versions(self, max_versions: int, manual: bool = False) -> dict:
        try:
            reply = await request(
                {
                    "op": "set_max_versions",
                    "max_versions": int(max_versions),
                    "manual": bool(manual),
                    "dry_run": True,
                }
            )
            return ok_reply(would_delete=int(reply["would_delete"]))
        except Exception as e:
            return err_reply(e)

    async def set_max_versions(
        self, max_versions: int | None, manual: bool = False
    ) -> dict:
        try:
            op: dict = {
                "op": "set_max_versions",
                "manual": bool(manual),
                "dry_run": False,
            }
            if max_versions is not None:
                op["max_versions"] = int(max_versions)
            await request(op, timeout=30.0)
            return ok_reply()
        except Exception as e:
            return err_reply(e)

    # ---- lifecycle

    async def _main(self):
        loop = asyncio.get_event_loop()
        self.task = loop.create_task(self.follow())
        self.poller = loop.create_task(self.poll_status())
        decky.logger.info(f"following {socket_path()}")

    async def _unload(self):
        if self.writer is not None:
            try:
                self.writer.close()
            except Exception:
                pass
        tasks = []
        for name in ("task", "poller"):
            task = getattr(self, name, None)
            if task:
                task.cancel()
                tasks.append(task)
        if tasks:
            try:
                await asyncio.wait_for(
                    asyncio.gather(*tasks, return_exceptions=True), timeout=2.0
                )
            except Exception:
                pass
