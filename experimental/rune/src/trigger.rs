//! Optional AltPane shortcuts. Win32 delivers low-level callbacks on the
//! installing thread, so keep that thread separate from Rune layout and I/O.

use crate::dialog;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Cycle { reverse: bool, alt: bool },
    Release,
    Jump(dialog::Target),
    Apps,
}

#[derive(Clone, Copy, Default)]
struct Options {
    alt: bool,
    win: bool,
    classic: bool,
    jump: bool,
    win_alone: bool,
}

#[derive(Clone, Copy, Default)]
struct Modifiers {
    ctrl: bool,
    alt: bool,
    win: bool,
    shift: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    Alt,
    Win,
}

#[derive(Clone, Copy, Default)]
struct Gesture {
    options: Options,
    held: Option<Held>,
    owns_tab: bool,
    owns_jump: bool,
    tap: Option<VIRTUAL_KEY>,
}

impl Gesture {
    // Retain only the side of a pending Win tap. Any intervening key
    // disqualifies it, even if that key is released before Win.
    fn win_tap(&mut self, vk: VIRTUAL_KEY, up: bool, read: impl FnOnce() -> Modifiers) -> bool {
        if !self.options.win_alone {
            return false;
        }
        if !matches!(vk, VK_LWIN | VK_RWIN) {
            self.tap = None;
        } else if up {
            return self.tap.take() == Some(vk);
        } else {
            let m = read();
            // GetAsyncKeyState still sees the state before this Win down. A
            // repeated Win down must not re-arm a cancelled combination.
            if !m.win {
                self.tap = (!m.ctrl && !m.alt && !m.shift).then_some(vk);
            } else if self.tap != Some(vk) {
                self.tap = None;
            }
        }
        false
    }

    // Only Alt or Win, optionally with Shift. Preserve Ctrl+Alt+Tab, AltGr,
    // Ctrl+Tab, and mixed Alt+Win gestures for Windows and other applications.
    fn tab(&mut self, m: Modifiers) -> Option<(Event, bool)> {
        let modifier = match (m.ctrl, m.alt, m.win) {
            (false, true, false) if self.options.alt => Held::Alt,
            (false, false, true) if self.options.win => Held::Win,
            _ => return None,
        };
        // Repeats cycle while the original modifier is held. Once released,
        // holding Tab through another modifier press cannot start a new chord.
        if self.owns_tab && self.held != Some(modifier) {
            return None;
        }
        self.owns_tab = true;
        let first = self.held.replace(modifier) != Some(modifier);
        Some((
            Event::Cycle {
                reverse: m.shift,
                alt: m.alt,
            },
            first,
        ))
    }

    fn release(&mut self, modifier: Held) -> Option<Event> {
        if self.held != Some(modifier) {
            return None;
        }
        self.held = None;
        // As in AltPane, Win+Tab is always sticky.
        (modifier == Held::Alt && self.options.classic).then_some(Event::Release)
    }

    fn jump<T>(&mut self, m: Modifiers, capture: impl FnOnce() -> Option<T>) -> Option<T> {
        if !self.options.jump || self.owns_jump || !m.ctrl || m.win || m.shift || m.alt {
            return None;
        }
        let target = capture()?;
        self.owns_jump = true;
        Some(target)
    }
}

thread_local! {
    static GESTURE: Cell<Gesture> = Cell::default();
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn modifiers() -> Modifiers {
    Modifiers {
        alt: down(VK_MENU),
        ctrl: down(VK_CONTROL),
        win: down(VK_LWIN) || down(VK_RWIN),
        shift: down(VK_SHIFT),
    }
}

// A swallowed Tab must not look like a Win tap (Start) or Alt tap (menu).
// Use the same unassigned key as WPF. For opt-in lone Win taps only, put
// the corresponding key-up after the marker in one ordered input batch.
fn mark_chord(release_win: Option<VIRTUAL_KEY>) -> bool {
    let key = |vk, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let batch = [
        key(0xE8, 0),
        key(0xE8, KEYEVENTF_KEYUP),
        key(
            release_win.unwrap_or_default(),
            KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
        ),
    ];
    let count = if release_win.is_some() { 3 } else { 2 };
    let size = size_of::<INPUT>() as i32;
    let sent = unsafe { SendInput(count, batch.as_ptr(), size) };
    if sent == 1 {
        // Only the marker down got through. Best-effort cleanup of that key.
        unsafe { SendInput(1, &batch[1], size) };
    }
    sent == count
}

const WAKE: u32 = WM_APP + 1;
const CHANGE: u32 = WM_APP + 2;

fn post(id: u32, message: u32) -> bool {
    unsafe { PostThreadMessageW(id, message, 0, 0) != 0 }
}

// Apply a key-down only if the UI can be notified and Windows accepted any
// required marker. The first key-down and its matching up have the same owner.
fn commit(
    state: Gesture,
    swallow: bool,
    event: Option<Event>,
    prepare: impl FnOnce() -> bool,
) -> bool {
    if let Some(event) = event {
        if !prepare() {
            return match event {
                Event::Cycle { .. } => GESTURE.get().owns_tab, // already captured repeat
                Event::Jump(_) => false,
                Event::Release | Event::Apps => {
                    // Never retain a released modifier or suppress its physical
                    // up if the synthetic replacement did not succeed.
                    GESTURE.set(state);
                    false
                }
            };
        }
        EVENTS.with_borrow_mut(|q| q.push_back(event));
    }
    GESTURE.set(state);
    swallow
}

fn handle(vk: VIRTUAL_KEY, up: bool) -> bool {
    let mut state = GESTURE.get();
    let apps = state.win_tap(vk, up, modifiers);
    if state.options.win_alone {
        // SendInput can re-enter the hook. Consume any pending tap first.
        GESTURE.set(state);
    }
    let mut mark = false;
    let (swallow, event) = match (vk, up) {
        (VK_LWIN | VK_RWIN, true) if apps => {
            let _ = state.release(Held::Win);
            (true, Some(Event::Apps))
        }
        (VK_TAB, true) => (std::mem::take(&mut state.owns_tab), None),
        (VK_TAB, false) if state.options.alt || state.options.win => {
            // The async state is still the previous state in a low-level hook.
            // A down already delivered to Windows must keep its repeats and up.
            if !state.owns_tab && down(VK_TAB) {
                return false;
            }
            let event = state.tab(modifiers()).map(|(event, first)| {
                mark = first;
                event
            });
            (state.owns_tab, event)
        }
        (VK_G, true) => (std::mem::take(&mut state.owns_jump), None),
        (VK_G, false) if state.options.jump && (state.owns_jump || down(VK_CONTROL)) => {
            if !state.owns_jump && down(VK_G) {
                return false;
            }
            // capture checks only foreground identity and native control classes.
            // Path discovery and navigation happen outside the hook.
            let event = state.jump(modifiers(), dialog::capture).map(Event::Jump);
            (state.owns_jump, event)
        }
        (VK_MENU | VK_LMENU | VK_RMENU, true) => {
            let other = if vk == VK_LMENU { VK_RMENU } else { VK_LMENU };
            if vk != VK_MENU && down(other) {
                return false;
            }
            (false, state.release(Held::Alt))
        }
        (VK_LWIN | VK_RWIN, true) => {
            if down(if vk == VK_LWIN { VK_RWIN } else { VK_LWIN }) {
                return false;
            }
            (false, state.release(Held::Win))
        }
        _ => return false,
    };
    commit(state, swallow, event, || {
        // This thread drains WAKE after returning from the hook. A failed
        // SendInput leaves just a harmless wake-up, never a phantom UI event.
        post(unsafe { GetCurrentThreadId() }, WAKE)
            && (!(apps || mark) || mark_chord(apps.then_some(vk)))
    })
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lp != 0 {
        // SAFETY: HC_ACTION supplies KBDLLHOOKSTRUCT for the callback duration.
        let key = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        if handle(key.vkCode as VIRTUAL_KEY, key.flags & LLKHF_UP != 0) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

type Status = Result<(), &'static str>;
struct Installed(HHOOK);

impl Installed {
    fn configure(&mut self, options: Options) -> Status {
        if options.alt || options.win || options.jump || options.win_alone {
            if self.0.is_null() {
                self.0 = unsafe {
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0)
                };
                if self.0.is_null() {
                    return Err("无法接管快捷键");
                }
            }
        } else if !self.0.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
            self.0 = null_mut();
        }
        // Old events cannot commit a selection after a pause or mode change.
        GESTURE.set(Gesture {
            options,
            ..Default::default()
        });
        EVENTS.with_borrow_mut(VecDeque::clear);
        Ok(())
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
        }
    }
}

pub struct Trigger {
    tid: u32,
    settings: Sender<(Options, Sender<Status>)>,
}

const UNAVAILABLE: &str = "快捷键线程不可用";

impl Trigger {
    /// The callback should only queue work on the UI thread.
    pub fn new(f: impl Fn(Event) + Send + 'static) -> Result<Self, &'static str> {
        let (settings, changes) = mpsc::channel::<(Options, Sender<Status>)>();
        let (ready, started) = mpsc::channel();
        thread::Builder::new()
            .name("shortcuts".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // Create the thread message queue before publishing its ID.
                unsafe {
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                }
                if ready.send(unsafe { GetCurrentThreadId() }).is_err() {
                    return;
                }
                let mut installed = Installed(null_mut());
                while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
                    match msg.message {
                        CHANGE => {
                            while let Ok((options, reply)) = changes.try_recv() {
                                if reply.send(installed.configure(options)).is_err() {
                                    // Caller timed out. Do not leave an unrequested override.
                                    let _ = installed.configure(Options::default());
                                }
                            }
                        }
                        WAKE => {
                            if let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
                                f(event);
                            }
                        }
                        _ => {}
                    }
                }
            })
            .map_err(|_| UNAVAILABLE)?;
        let tid = started.recv().map_err(|_| UNAVAILABLE)?;
        Ok(Self { tid, settings })
    }

    pub fn configure(
        &self,
        alt: bool,
        win: bool,
        classic: bool,
        jump: bool,
        win_alone: bool,
    ) -> Status {
        let (reply, status) = mpsc::channel();
        self.settings
            .send((
                Options {
                    alt,
                    win,
                    classic,
                    jump,
                    win_alone,
                },
                reply,
            ))
            .map_err(|_| UNAVAILABLE)?;
        if !post(self.tid, CHANGE) {
            return Err(UNAVAILABLE);
        }
        status
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| UNAVAILABLE)?
    }
}

impl Drop for Trigger {
    fn drop(&mut self) {
        post(self.tid, WM_QUIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gesture() -> Gesture {
        Gesture {
            options: Options {
                alt: true,
                win: true,
                classic: true,
                jump: true,
                win_alone: true,
            },
            ..Default::default()
        }
    }

    #[test]
    fn classic_commits_once_on_alt_release_even_on_reverse_cycle() {
        let mut g = gesture();
        let mut m = Modifiers {
            alt: true,
            ..Default::default()
        };
        assert!(matches!(
            g.tab(m),
            Some((
                Event::Cycle {
                    reverse: false,
                    alt: true
                },
                true
            ))
        ));
        m.shift = true;
        assert!(matches!(
            g.tab(m),
            Some((
                Event::Cycle {
                    reverse: true,
                    alt: true
                },
                false
            ))
        ));
        assert!(g.release(Held::Win).is_none());
        assert!(matches!(g.release(Held::Alt), Some(Event::Release)));
        assert!(g.release(Held::Alt).is_none());
    }

    #[test]
    fn denied_marker_passes_the_physical_key_without_queuing_a_switch() {
        let mut g = gesture();
        GESTURE.set(g);
        let alt = Modifiers {
            alt: true,
            ..Default::default()
        };
        let (cycle, _) = g.tab(alt).unwrap();
        assert!(!commit(g, true, Some(cycle), || false));
        assert!(!GESTURE.get().owns_tab);
        assert!(GESTURE.get().held.is_none());

        g = GESTURE.get();
        g.win_tap(VK_RWIN, false, Modifiers::default);
        GESTURE.set(g);
        assert!(g.win_tap(VK_RWIN, true, || panic!()));
        assert!(!commit(g, true, Some(Event::Apps), || false));
        assert!(GESTURE.get().tap.is_none());
        assert!(EVENTS.with_borrow(VecDeque::is_empty));
    }

    #[test]
    fn missed_wake_does_not_leak_repeats_or_rearm_a_released_modifier() {
        let mut g = gesture();
        let alt = Modifiers {
            alt: true,
            ..Default::default()
        };
        let (cycle, _) = g.tab(alt).unwrap();
        GESTURE.set(g);
        assert!(commit(g, true, Some(cycle), || false));
        let release = g.release(Held::Alt);
        assert!(!commit(g, false, release, || false));
        assert!(GESTURE.get().held.is_none());
        assert!(g.tab(alt).is_none());
        assert!(g.owns_tab);
        assert!(EVENTS.with_borrow(VecDeque::is_empty));
    }

    #[test]
    fn win_is_always_sticky_and_modifiers_do_not_leak_between_sessions() {
        let mut g = gesture();
        let win = Modifiers {
            win: true,
            shift: true,
            ..Default::default()
        };
        assert!(matches!(
            g.tab(win),
            Some((
                Event::Cycle {
                    reverse: true,
                    alt: false
                },
                true
            ))
        ));
        assert!(g.release(Held::Win).is_none());
        g.owns_tab = false;
        g.options.classic = false;
        assert!(
            g.tab(Modifiers {
                alt: true,
                ..Default::default()
            })
            .is_some()
        );
        assert!(g.release(Held::Alt).is_none());
    }

    #[test]
    fn leave_other_chords_and_disabled_overrides_alone() {
        for mask in 0..16 {
            let m = Modifiers {
                alt: mask & 1 != 0,
                win: mask & 2 != 0,
                ctrl: mask & 4 != 0,
                shift: mask & 8 != 0,
            };
            assert_eq!(gesture().tab(m).is_some(), matches!(mask, 1 | 2 | 9 | 10));
            assert!(Gesture::default().tab(m).is_none());
        }
    }

    #[test]
    fn lone_win_is_opt_in_and_does_not_steal_other_combinations() {
        let mut off = Gesture::default();
        assert!(!off.win_tap(VK_LWIN, false, || panic!()));
        assert!(!off.win_tap(VK_LWIN, true, || panic!()));
        let mut g = gesture();
        for win in [VK_LWIN, VK_RWIN] {
            assert!(!g.win_tap(win, false, Modifiers::default));
            assert!(g.win_tap(win, true, || panic!()));
            assert!(!g.win_tap(win, true, || panic!()));
            for other in [VK_E, VK_R, VK_D, VK_SHIFT, VK_TAB] {
                g.win_tap(win, false, Modifiers::default);
                assert!(!g.win_tap(other, false, || panic!()));
                g.win_tap(win, false, || Modifiers {
                    win: true,
                    ..Default::default()
                });
                assert!(!g.win_tap(win, true, || panic!()));
            }
            g.win_tap(win, false, || Modifiers {
                ctrl: true,
                ..Default::default()
            });
            assert!(!g.win_tap(win, true, || panic!()));
        }
    }

    #[test]
    fn ctrl_g_requires_exact_modifiers_and_a_confirmed_dialog() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let mut g = gesture();
        assert!(
            g.jump::<()>(
                Modifiers {
                    shift: true,
                    ..ctrl
                },
                || panic!()
            )
            .is_none()
        );
        assert!(
            g.jump::<()>(Modifiers { alt: true, ..ctrl }, || panic!())
                .is_none()
        );
        assert!(
            g.jump::<()>(Modifiers { win: true, ..ctrl }, || panic!())
                .is_none()
        );
        assert!(g.jump(ctrl, || None::<()>).is_none());
        assert!(!g.owns_jump);
        assert_eq!(g.jump(ctrl, || Some(42)), Some(42));
        assert!(g.owns_jump);
        assert!(g.jump::<()>(ctrl, || panic!()).is_none());
    }
}
