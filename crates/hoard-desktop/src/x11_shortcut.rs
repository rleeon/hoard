//! The global shortcut on Linux, waiting for the X server to say it was pressed.
//!
//! The plugin the other systems use asks the server every 50 ms whether anything
//! came, from the moment the app starts and with or without a shortcut set, which
//! was most of what an idle window did. Here nothing runs until the key is down.

use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{anyhow, Context, Result};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use x11rb::connection::Connection;
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, KeyButMask, Keycode, ModMask, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// Num Lock and Caps Lock count as modifiers for a grab, so the shortcut is taken
/// with each combination of them.
fn with_locks(mods: ModMask) -> [ModMask; 4] {
    [
        mods,
        mods | ModMask::M2,
        mods | ModMask::LOCK,
        mods | ModMask::M2 | ModMask::LOCK,
    ]
}

#[derive(Clone, Copy, PartialEq)]
struct Grab {
    keycode: Keycode,
    mods: ModMask,
}

struct Listener {
    conn: Arc<RustConnection>,
    root: Window,
    grab: Arc<Mutex<Option<Grab>>>,
}

static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

/// Makes `accel` the shortcut and lets go of the one before; `None` leaves none.
pub fn bind(accel: Option<&str>, on_press: impl Fn() + Send + 'static) -> Result<()> {
    let mut slot = LISTENER.lock().unwrap_or_else(PoisonError::into_inner);
    // A listener whose server went away took its connection with it.
    if slot
        .as_ref()
        .is_some_and(|l| Arc::strong_count(&l.conn) == 1)
    {
        *slot = None;
    }
    if let Some(listener) = slot.as_ref() {
        listener.release();
    }
    let Some(accel) = accel else {
        return Ok(());
    };
    if slot.is_none() {
        *slot = Some(Listener::start(on_press)?);
    }
    slot.as_ref().expect("started above").take(accel)
}

impl Listener {
    fn start(on_press: impl Fn() + Send + 'static) -> Result<Self> {
        let (conn, screen) = x11rb::connect(None).context("no X server")?;
        // A key held down then repeats as presses alone, without a release between
        // them, which is how a repeat is told from a second press.
        conn.xkb_use_extension(1, 0)?.reply()?;
        conn.xkb_per_client_flags(
            xkb::ID::USE_CORE_KBD.into(),
            xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT,
            xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT,
            Default::default(),
            Default::default(),
            Default::default(),
        )?
        .reply()?;
        let listener = Self {
            root: conn.setup().roots[screen].root,
            conn: Arc::new(conn),
            grab: Arc::default(),
        };
        let (conn, grab) = (listener.conn.clone(), listener.grab.clone());
        std::thread::Builder::new()
            .name("shortcut".into())
            .spawn(move || {
                let e = wait(&conn, &grab, on_press);
                tracing::warn!(error = %e, "lost the X server; the shortcut is off");
            })?;
        Ok(listener)
    }

    fn take(&self, accel: &str) -> Result<()> {
        let wanted: Shortcut = accel.parse()?;
        let grab = Grab {
            keycode: self.keycode(keysym(wanted.key).context("a key it cannot use")?)?,
            mods: mod_mask(wanted.mods),
        };
        for mods in with_locks(grab.mods) {
            let asked = self.conn.grab_key(
                false,
                self.root,
                mods,
                grab.keycode,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )?;
            if let Err(e) = asked.check() {
                self.let_go(grab);
                return Err(e).context("another application has it");
            }
        }
        *self.grab.lock().unwrap_or_else(PoisonError::into_inner) = Some(grab);
        Ok(())
    }

    fn release(&self) {
        let grab = self
            .grab
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(grab) = grab {
            self.let_go(grab);
        }
    }

    fn let_go(&self, grab: Grab) {
        for mods in with_locks(grab.mods) {
            if let Ok(asked) = self.conn.ungrab_key(grab.keycode, self.root, mods) {
                asked.ignore_error();
            }
        }
        let _ = self.conn.flush();
    }

    /// Where the layout in use has that key.
    fn keycode(&self, keysym: u32) -> Result<Keycode> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self
            .conn
            .get_keyboard_mapping(first, last - first + 1)?
            .reply()?;
        map.keysyms
            .chunks(usize::from(map.keysyms_per_keycode).max(1))
            .position(|syms| syms.contains(&keysym))
            .map(|i| first + i as u8)
            .ok_or_else(|| anyhow!("the keyboard has no such key"))
    }
}

/// Returns only when the connection breaks.
fn wait(
    conn: &RustConnection,
    grab: &Mutex<Option<Grab>>,
    on_press: impl Fn(),
) -> x11rb::errors::ConnectionError {
    // The locks stay out of the comparison.
    let compared = KeyButMask::CONTROL | KeyButMask::SHIFT | KeyButMask::MOD1 | KeyButMask::MOD4;
    let mut held = false;
    loop {
        match conn.wait_for_event() {
            Ok(Event::KeyPress(key)) => {
                let pressed = Grab {
                    keycode: key.detail,
                    mods: ModMask::from((key.state & compared).bits()),
                };
                let ours = *grab.lock().unwrap_or_else(PoisonError::into_inner) == Some(pressed);
                if ours && !std::mem::replace(&mut held, true) {
                    on_press();
                }
            }
            Ok(Event::KeyRelease(_)) => held = false,
            Ok(_) => {}
            Err(e) => return e,
        }
    }
}

fn mod_mask(mods: Modifiers) -> ModMask {
    [
        (Modifiers::SHIFT, ModMask::SHIFT),
        (Modifiers::CONTROL, ModMask::CONTROL),
        (Modifiers::ALT, ModMask::M1),
        (Modifiers::SUPER, ModMask::M4),
        (Modifiers::META, ModMask::M4),
    ]
    .into_iter()
    .filter(|(wanted, _)| mods.contains(*wanted))
    .fold(ModMask::default(), |all, (_, mask)| all | mask)
}

/// The keys Settings lets one pick: a letter, a digit, F1 to F24 or the space bar.
/// The X symbol of a letter or a digit is its ASCII code.
fn keysym(key: Code) -> Option<u32> {
    const F1: u32 = 0xffbe;
    let name = key.to_string();
    if key == Code::Space {
        return Some(u32::from(b' '));
    }
    if let Some(printed) = name
        .strip_prefix("Key")
        .or_else(|| name.strip_prefix("Digit"))
    {
        return printed.bytes().next().map(u32::from);
    }
    let n: u32 = name.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&n).then(|| F1 + n - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_settings_offers_has_a_key_and_a_mask() {
        for (accel, sym, mask) in [
            ("Alt+H", 0x48, ModMask::M1),
            ("Ctrl+Shift+7", 0x37, ModMask::CONTROL | ModMask::SHIFT),
            ("Super+F24", 0xffd5, ModMask::M4),
            ("Ctrl+Space", 0x20, ModMask::CONTROL),
        ] {
            let s: Shortcut = accel.parse().unwrap();
            assert_eq!(
                (keysym(s.key), mod_mask(s.mods)),
                (Some(sym), mask),
                "{accel}"
            );
        }
        assert_eq!(keysym(Code::Escape), None);
    }
}
