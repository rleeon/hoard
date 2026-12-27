//! Game controllers on Linux, read here and handed to the window as `gamepad`
//! events.
//!
//! The arrows drive the app (`ui/src/lib/actions/spatialNav.ts`), and Steam
//! turns the Deck's controls into those keys. A controller Steam is not
//! translating (one plugged into a PC) sends no keys at all, and Ubuntu's
//! WebKitGTK is built without the Gamepad API, so the page cannot read it
//! either. It is read here, straight from `/dev/input`, where the system already
//! lets the logged-in user read a controller (and only a controller: keyboards
//! are not theirs to read). WebView2 and macOS's engine have the Gamepad API,
//! and there the page reads the controller itself (`ui/src/lib/actions/gamepad.ts`).
//!
//! Only what navigating needs goes across: the d-pad and the left stick as four
//! directions, the four face buttons, the two bumpers, for the on-screen
//! keyboard the left stick's click and the menu button, and the right stick, up
//! and down, as `gamepad-scroll`.

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// How far the stick has to lean to count as a press, and how far back to
/// count as let go: apart, so a stick resting near the line does not chatter.
const STICK_ON: f32 = 0.6;
const STICK_OFF: f32 = 0.35;

const DIRECTIONS: [&str; 4] = ["up", "down", "left", "right"];
const BUTTONS: [&str; 8] = ["a", "b", "x", "y", "lb", "rb", "ls", "menu"];

#[derive(Clone, Serialize)]
struct PadEvent {
    /// `up`, `down`, `left`, `right`, `a` (bottom), `b` (right), `x` (left),
    /// `y` (top), `lb`, `rb`, `ls` (left stick's click), `menu`.
    button: &'static str,
    pressed: bool,
    /// Whose labels to show: `xbox`, `playstation`, `nintendo` or `steam`.
    family: &'static str,
    pad: usize,
}

#[derive(Clone, Serialize)]
struct ScrollEvent {
    /// How far the right stick leans, from -1 (up) to 1, and 0 at rest.
    lean: f32,
    family: &'static str,
}

pub fn spawn(app: AppHandle) {
    let started = std::thread::Builder::new()
        .name("gamepad".into())
        .spawn(move || watch(app));
    if let Err(e) = started {
        tracing::warn!(error = %e, "couldn't start the gamepad reader");
    }
}

/// Tells a node from another one that later takes its name, and from itself once
/// the system lets the user read it: both change the second number.
type Stamp = (u64, i64, i64);

/// Looks for new controllers every two seconds, so one plugged in later is
/// picked up, and gives each its own reader. A node is opened once, not on every
/// look: that wakes the device up.
fn watch(app: AppHandle) {
    let seen: Arc<Mutex<HashMap<PathBuf, Stamp>>> = Arc::default();
    let next_pad = AtomicUsize::new(0);
    loop {
        if let Ok(dir) = std::fs::read_dir("/dev/input") {
            for entry in dir.flatten() {
                let path = entry.path();
                let is_event = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("event"));
                let (true, Ok(node)) = (is_event, entry.metadata()) else {
                    continue;
                };
                let stamp = (node.ino(), node.ctime(), node.ctime_nsec());
                let before = seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(path.clone(), stamp);
                if before == Some(stamp) {
                    continue;
                }
                // Most nodes are not ours to open (keyboards, the mouse): that
                // failure is the normal case, not an error.
                let Ok(device) = Device::open(&path) else {
                    continue;
                };
                if !is_controller(&device) {
                    continue;
                }
                tracing::info!(name = device.name().unwrap_or("?"), "controller found");
                let pad = next_pad.fetch_add(1, Ordering::Relaxed);
                let (app, seen) = (app.clone(), seen.clone());
                let _ = std::thread::Builder::new()
                    .name("gamepad-read".into())
                    .spawn(move || {
                        read(&app, device, pad);
                        // Looked at again if it is still there: it may only have
                        // failed. Not if the name is another controller's by now.
                        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
                        if seen.get(&path) == Some(&stamp) {
                            seen.remove(&path);
                        }
                    });
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// A controller has the face buttons: the bottom one is what a gamepad
/// announces itself by (`BTN_GAMEPAD` is the same code).
fn is_controller(device: &Device) -> bool {
    device
        .supported_keys()
        .is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH))
}

/// Reads one controller until it is unplugged.
fn read(app: &AppHandle, mut device: Device, pad: usize) {
    let family = family(device.input_id().vendor());
    let mut range_x = (-32768, 32767);
    let mut range_y = (-32768, 32767);
    let mut scroll = None;
    if let Ok(axes) = device.get_absinfo() {
        for (axis, info) in axes {
            if axis == AbsoluteAxisCode::ABS_X {
                range_x = (info.minimum(), info.maximum());
            } else if axis == AbsoluteAxisCode::ABS_Y {
                range_y = (info.minimum(), info.maximum());
            } else if axis == AbsoluteAxisCode::ABS_RY {
                scroll = Scroll::new(info.value(), (info.minimum(), info.maximum()));
            }
        }
    }
    let mut dirs = Directions::default();
    // When this window was last found not to be in front.
    let mut left: Option<Instant> = None;
    let send = |button: &'static str, pressed: bool| {
        // A press only while the window is in front: the same controller is
        // playing a game the rest of the time. Releases always, so a held
        // direction never keeps repeating.
        if pressed && !focused(app) {
            return;
        }
        let _ = app.emit_to(
            "main",
            "gamepad",
            PadEvent {
                button,
                pressed,
                family,
                pad,
            },
        );
    };
    loop {
        let Ok(events) = device.fetch_events() else {
            tracing::info!("controller gone");
            // Unplugged, or out of battery, with something held: the page
            // would have kept repeating it with nothing left to let go.
            for button in DIRECTIONS.into_iter().chain(BUTTONS) {
                send(button, false);
            }
            let _ = app.emit_to("main", "gamepad-scroll", ScrollEvent { lean: 0.0, family });
            return;
        };
        for ev in events {
            match ev.destructure() {
                // 2 is the kernel's own autorepeat: the page repeats by itself.
                EventSummary::Key(_, _, 2) => {}
                EventSummary::Key(_, code, value) => {
                    if let Some(i) = dpad_index(code) {
                        dirs.set(DPAD, i, value != 0, &send);
                    } else if let Some(name) = button_name(code, family) {
                        send(name, value != 0);
                    }
                }
                EventSummary::AbsoluteAxis(_, code, value) => match code {
                    AbsoluteAxisCode::ABS_HAT0Y => {
                        dirs.set(HAT, 0, value < 0, &send);
                        dirs.set(HAT, 1, value > 0, &send);
                    }
                    AbsoluteAxisCode::ABS_HAT0X => {
                        dirs.set(HAT, 2, value < 0, &send);
                        dirs.set(HAT, 3, value > 0, &send);
                    }
                    AbsoluteAxisCode::ABS_X => {
                        dirs.stick(2, normalize(value, range_x), &send);
                    }
                    // Y grows downwards.
                    AbsoluteAxisCode::ABS_Y => {
                        dirs.stick(0, normalize(value, range_y), &send);
                    }
                    AbsoluteAxisCode::ABS_RY => {
                        let lean = scroll.as_mut().and_then(|s| s.moved(value));
                        if let Some(lean) = lean {
                            // Asked once a second at most while another window
                            // is in front: a game moves this stick all the time.
                            let away = left.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
                            if lean != 0.0 && (away || !focused(app)) {
                                if !away {
                                    left = Some(Instant::now());
                                }
                                continue;
                            }
                            let _ =
                                app.emit_to("main", "gamepad-scroll", ScrollEvent { lean, family });
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

/// What holds each direction down: a controller can draw its d-pad as buttons
/// or as a hat, and the stick leans too. A direction is pressed while any of
/// them holds it, so moving between them never sends it twice.
const DPAD: u8 = 1;
const HAT: u8 = 2;
const STICK: u8 = 4;

#[derive(Default)]
struct Directions([u8; 4]);

impl Directions {
    fn set(&mut self, source: u8, i: usize, on: bool, send: &impl Fn(&'static str, bool)) {
        let before = self.0[i] != 0;
        if on {
            self.0[i] |= source;
        } else {
            self.0[i] &= !source;
        }
        let after = self.0[i] != 0;
        if before != after {
            send(DIRECTIONS[i], after);
        }
    }

    /// `first` is the negative end of the axis (up, or left), `first + 1` the
    /// positive one; `v` runs from -1 to 1.
    fn stick(&mut self, first: usize, v: f32, send: &impl Fn(&'static str, bool)) {
        for (i, lean) in [(first, -v), (first + 1, v)] {
            let held = self.0[i] & STICK != 0;
            let on = if held {
                lean > STICK_OFF
            } else {
                lean > STICK_ON
            };
            if on != held {
                self.set(STICK, i, on, send);
            }
        }
    }
}

/// The right stick in tenths, told only when that changes.
struct Scroll {
    range: (i32, i32),
    tenths: i32,
}

impl Scroll {
    /// None when the axis starts at one of its ends: on a controller the kernel
    /// has no driver for, that code can be a trigger, and at rest it would
    /// scroll for ever.
    fn new(value: i32, range: (i32, i32)) -> Option<Self> {
        (normalize(value, range).abs() < 0.5).then_some(Self { range, tenths: 0 })
    }

    fn moved(&mut self, value: i32) -> Option<f32> {
        let tenths = (normalize(value, self.range) * 10.0).round() as i32;
        let tenths = if tenths.abs() < 3 { 0 } else { tenths };
        if tenths == self.tenths {
            return None;
        }
        self.tenths = tenths;
        Some(tenths as f32 / 10.0)
    }
}

fn normalize(value: i32, (min, max): (i32, i32)) -> f32 {
    if max <= min {
        return 0.0;
    }
    (2.0 * (value - min) as f32 / (max - min) as f32) - 1.0
}

fn dpad_index(code: KeyCode) -> Option<usize> {
    Some(match code {
        KeyCode::BTN_DPAD_UP => 0,
        KeyCode::BTN_DPAD_DOWN => 1,
        KeyCode::BTN_DPAD_LEFT => 2,
        KeyCode::BTN_DPAD_RIGHT => 3,
        _ => return None,
    })
}

fn button_name(code: KeyCode, family: &str) -> Option<&'static str> {
    // The kernel's names for the other two go by position on Sony's and
    // Nintendo's controllers, and by the letter printed on it on the rest: there
    // `BTN_X` is the left one and has the code of "north".
    let by_position = matches!(family, "playstation" | "nintendo");
    Some(match code {
        // By position, not by what is printed on it: bottom goes in, right goes
        // back, on every brand (Nintendo prints B and A there).
        KeyCode::BTN_SOUTH => "a",
        KeyCode::BTN_EAST => "b",
        KeyCode::BTN_WEST if by_position => "x",
        KeyCode::BTN_NORTH if by_position => "y",
        KeyCode::BTN_NORTH => "x",
        KeyCode::BTN_WEST => "y",
        KeyCode::BTN_THUMBL => "ls",
        KeyCode::BTN_START => "menu",
        KeyCode::BTN_TL => "lb",
        KeyCode::BTN_TR => "rb",
        _ => return None,
    })
}

fn family(vendor: u16) -> &'static str {
    match vendor {
        0x054c => "playstation",
        0x057e => "nintendo",
        0x28de => "steam",
        _ => "xbox",
    }
}

fn focused(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_direction_held_by_two_sources_is_sent_once() {
        let log = RefCell::new(Vec::new());
        let send = |b, p| log.borrow_mut().push((b, p));
        let mut d = Directions::default();
        d.set(HAT, 0, true, &send);
        d.stick(0, -0.9, &send);
        d.set(HAT, 0, false, &send);
        d.stick(0, 0.0, &send);
        assert_eq!(*log.borrow(), vec![("up", true), ("up", false)]);
    }

    #[test]
    fn the_stick_lets_go_only_well_short_of_where_it_pressed() {
        let log = RefCell::new(Vec::new());
        let send = |b, p| log.borrow_mut().push((b, p));
        let mut d = Directions::default();
        d.stick(2, 0.5, &send);
        assert!(log.borrow().is_empty());
        d.stick(2, 0.7, &send);
        d.stick(2, 0.45, &send);
        assert_eq!(*log.borrow(), vec![("right", true)]);
        d.stick(2, 0.2, &send);
        assert_eq!(*log.borrow(), vec![("right", true), ("right", false)]);
    }

    #[test]
    fn the_left_and_top_buttons_are_the_same_place_on_every_brand() {
        for family in ["playstation", "nintendo"] {
            assert_eq!(button_name(KeyCode::BTN_WEST, family), Some("x"));
            assert_eq!(button_name(KeyCode::BTN_NORTH, family), Some("y"));
        }
        // `xpad` and `hid-steam` report X as 0x133 and Y as 0x134.
        for family in ["xbox", "steam"] {
            assert_eq!(button_name(KeyCode::new(0x133), family), Some("x"));
            assert_eq!(button_name(KeyCode::new(0x134), family), Some("y"));
        }
    }

    #[test]
    fn every_button_sent_is_let_go_when_the_controller_goes() {
        for code in 0x130..0x140 {
            if let Some(name) = button_name(KeyCode::new(code), "xbox") {
                assert!(BUTTONS.contains(&name), "{name}");
            }
        }
    }

    #[test]
    fn the_right_stick_is_told_in_steps_and_back_at_rest() {
        let mut s = Scroll::new(128, (0, 255)).expect("a stick rests in the middle");
        assert_eq!(s.moved(140), None);
        assert_eq!(s.moved(255), Some(1.0));
        assert_eq!(s.moved(254), None);
        assert_eq!(s.moved(0), Some(-1.0));
        assert_eq!(s.moved(131), Some(0.0));
    }

    #[test]
    fn a_trigger_with_the_sticks_code_is_left_alone() {
        assert!(Scroll::new(0, (0, 255)).is_none());
    }

    #[test]
    fn normalize_spans_minus_one_to_one() {
        assert_eq!(normalize(0, (0, 255)), -1.0);
        assert_eq!(normalize(255, (0, 255)), 1.0);
        assert!(normalize(128, (0, 255)).abs() < 0.01);
    }
}
