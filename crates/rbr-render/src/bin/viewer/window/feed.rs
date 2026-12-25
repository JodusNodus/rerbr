//! The live drive's input (`rbr_render::live::Sender`): a thread polls the devices at the bindings' input rate (1000
//! Hz by default), as NGP's input thread does (every 1.1 ms in RSF), and sends the input when it changes, and at least
//! every [`KEEPALIVE`], so the stepping process steps with the newest input whatever the frame rate. The poll is the
//! game's (`rbr_input::devices::Input`: the keyboard and the bound joysticks through `Tic`). The frame loop posts the
//! held keys and its controls ([`Feed::post`]): their flags go once, their gear and the shifter's choice stand, and the
//! thread puts the poll's axes, pedals, flags and gear actions over them. It reads back each action's device input
//! and the last polled controls ([`Feed::polled`]) for its presses and the H-shifter. With a soft lock
//! (`rbr_input::soft_lock`) the poll scales the steering axis and the thread tells the wheel how far past full lock it
//! is, at the poll's rate.

use crate::latency::Script;
use rbr_input::bindings::{Bindings, ACTIONS};
use rbr_input::controls::{Controls, GEAR_DOWN, GEAR_UP};
use rbr_input::devices::{keyboard_state, Input};
use rbr_input::ffb::Wheel;
use rbr_input::nav::Down;
use rbr_input::shifter::Takes;
use rbr_input::soft_lock::SoftLock;
use rbr_render::live::Sender;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// The longest time between two sends of the same input, and how often a lost device is looked for.
const KEEPALIVE: Duration = Duration::from_millis(50);
/// How often a bound joystick not connected at the open is looked for (plugged in during the drive).
const SEARCH: Duration = Duration::from_secs(1);

/// The input thread.
pub struct Feed {
    shared: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What the frame loop and the thread give each other.
#[derive(Default)]
struct State {
    sender: Option<Sender>,
    /// The frame's controls, and their flags not sent yet.
    base: Controls,
    flags: u32,
    /// The held keys as the keyboard's device state.
    keys: Option<Box<[u8; 256]>>,
    /// The gear actions the drive takes, and whether a menu is over it: the gear presses are the menu's then.
    takes: Takes,
    menu_open: bool,
    /// The last poll: each action's device input and the controls.
    pads: [f32; ACTIONS],
    polled: Controls,
    /// The menus' moves the wheel holds down, and whether there is a wheel for them.
    menu: Down,
    wheel_menu: bool,
    /// The devices that stopped answering, by name.
    lost: Vec<String>,
    /// Each send (when, the input's number, its steering), for `RBR_LATENCY`.
    sends: Option<Vec<(Instant, u32, f32)>>,
}

impl Feed {
    /// Starts the thread with the bindings, the scripted steering over the devices' (`RBR_LATENCY`), with
    /// `keep_sends` each send kept for [`Feed::take_sends`], and the soft lock on the steering, whose stop `wheel`
    /// pushes.
    pub fn start(
        bindings: Bindings,
        script: Option<Script>,
        keep_sends: bool,
        soft: Option<SoftLock>,
        wheel: Option<Arc<Wheel>>,
    ) -> Feed {
        let state = State { sends: keep_sends.then(Vec::new), keys: Some(Box::new([0; 256])), ..State::default() };
        let shared = Arc::new(Mutex::new(state));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop) = (Arc::clone(&shared), Arc::clone(&stop));
            thread::spawn(move || run(&shared, &stop, &bindings, script, soft, wheel.filter(|_| soft.is_some())))
        };
        Feed { shared, stop, thread: Some(thread) }
    }

    /// Sends to `sender` from now on (a live process started, or started over).
    pub fn attach(&self, sender: Sender) {
        self.shared.lock().unwrap().sender = Some(sender);
    }

    /// Whether a menu is over the drive: the devices' gear up and down are not sent then, which a paused live process
    /// would keep for when it goes on.
    pub fn set_menu_open(&self, open: bool) {
        self.shared.lock().unwrap().menu_open = open;
    }

    /// The frame's controls: their flags are sent once (and cleared here), the rest stand until the next post.
    pub fn post(&self, controls: &mut Controls, held: &HashSet<KeyCode>, takes: Takes) {
        let mut state = self.shared.lock().unwrap();
        state.flags |= std::mem::take(&mut controls.flags);
        (state.base, state.takes) = (*controls, takes);
        if let Some(keys) = state.keys.as_mut() {
            keyboard_state(held, keys);
        }
    }

    /// The last poll's device input per action (0..1) and its controls.
    pub fn polled(&self) -> ([f32; ACTIONS], Controls) {
        let state = self.shared.lock().unwrap();
        (state.pads, state.polled)
    }

    /// The menus' moves the wheel holds down as of the last poll ([`Input::menu`]).
    pub fn menu(&self) -> Down {
        self.shared.lock().unwrap().menu
    }

    /// Whether a wheel moves through the menus ([`Input::wheel_menu`]).
    pub fn wheel_menu(&self) -> bool {
        self.shared.lock().unwrap().wheel_menu
    }

    /// The bound devices that stopped answering and are not back yet, by name.
    pub fn lost(&self) -> Vec<String> {
        self.shared.lock().unwrap().lost.clone()
    }

    /// The sends since the last call.
    pub fn take_sends(&self) -> Vec<(Instant, u32, f32)> {
        self.shared.lock().unwrap().sends.as_mut().map(std::mem::take).unwrap_or_default()
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread: a poll every period, sent when it differs from the last send, has flags or the keepalive is due.
fn run(
    shared: &Mutex<State>,
    stop: &AtomicBool,
    bindings: &Bindings,
    script: Option<Script>,
    soft: Option<SoftLock>,
    wheel: Option<Arc<Wheel>>,
) {
    // Opened here: off Linux the devices' context stays on its thread.
    let mut input = Input::open(bindings, soft);
    input.names().iter().for_each(|n| eprintln!("viewer: controls from {n}"));
    input.missing.iter().for_each(|e| eprintln!("viewer: controls: {e}"));
    if input.steers_with_stick() {
        eprintln!("viewer: steering from a gamepad stick (the filter's stick cell)");
    }
    let period = Duration::from_secs(1) / bindings.input_rate.max(1);
    let (mut seq, mut last, mut sent, mut looked, mut searched) =
        (0, None, Instant::now(), Instant::now(), Instant::now());
    let (opened, mut reported) = (Instant::now(), false);
    let mut keys = [0u8; 256];
    let mut pads = [0.0; ACTIONS];
    while !stop.load(Ordering::Relaxed) {
        let start = Instant::now();
        let (sender, base, takes, menu_open) = {
            let mut state = shared.lock().unwrap();
            let flags = std::mem::take(&mut state.flags);
            keys.copy_from_slice(state.keys.as_deref().unwrap_or(&[0; 256]));
            (state.sender.clone(), Controls { flags, ..state.base }, state.takes, state.menu_open)
        };
        let mut controls = input.controls(&keys, base, &mut pads);
        if let Some(wheel) = &wheel {
            wheel.set_past_lock(input.past_lock);
        }
        takes.keep(&mut controls);
        if menu_open {
            controls.flags &= !(GEAR_UP | GEAR_DOWN);
        }
        let now = Instant::now();
        if let Some(script) = script {
            (controls.steering, controls.keys_steer) = (script.steer(now), false);
        }
        let quiet = Controls { flags: 0, ..controls };
        let mut send = None;
        if let Some(sender) = &sender {
            if controls.flags != 0 || last != Some(quiet) || now - sent >= KEEPALIVE {
                seq += 1;
                // A closed process sends nothing: the frame loop attaches the next.
                send = sender.input(seq, &controls).is_ok().then_some((now, seq, controls.steering));
                (last, sent) = (Some(quiet), now);
            }
        }
        {
            let mut state = shared.lock().unwrap();
            (state.pads, state.polled, state.lost) = (pads, controls, input.lost());
            (state.menu, state.wheel_menu) = (input.menu(&pads), input.wheel_menu());
            if let (Some(sends), Some(send)) = (state.sends.as_mut(), send) {
                sends.push(send);
            }
        }
        // Once, a second in: what the poll reads (at rest, before the driver touches anything).
        if !reported && now - opened >= Duration::from_secs(1) {
            reported = true;
            let [steering, throttle, brake, handbrake, clutch] =
                [controls.steering, controls.throttle, controls.brake, controls.handbrake, controls.clutch];
            eprintln!(
                "viewer: controls read: steering {steering} throttle {throttle} brake {brake} handbrake {handbrake} \
                 clutch {clutch}, gears bound {:#04x}; not answering: {:?}",
                controls.gears_bound,
                input.lost()
            );
        }
        if now - looked >= KEEPALIVE {
            input.reopen();
            looked = now;
        }
        if now - searched >= SEARCH {
            if input.find_missing(bindings) {
                input.names().iter().for_each(|n| eprintln!("viewer: controls from {n} (connected during the drive)"));
            }
            searched = now;
        }
        thread::sleep(period.saturating_sub(start.elapsed()));
    }
}
