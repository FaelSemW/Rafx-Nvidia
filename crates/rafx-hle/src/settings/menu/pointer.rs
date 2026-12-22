//! Client-normalized Win32 mouse pointer queue & polling for F10 interactive controls.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use crate::modules::gameinput::mnk;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pointer {
    pub at: [f32; 2],
    pub moved: bool,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub wheel: i32,
}

#[derive(Default)]
pub(super) struct Input {
    edges: VecDeque<Pointer>,
    next: Pointer,
    wait_up: bool,
    position_message: bool,
    button_message: bool,
    last_message: Option<u32>,
    sampled_release: Option<u32>,
    wheel_rest: i32,
}

impl Input {
    fn opened(at: [f32; 2], down: bool) -> Self {
        Self {
            next: Pointer { at, ..Pointer::default() },
            wait_up: down,
            ..Self::default()
        }
    }

    fn message(&mut self, message: u32, at: [f32; 2], time: u32) {
        if message == wm::WM_MOUSEMOVE {
            self.position_message = true;
        } else {
            self.button_message = true;
        }
        self.last_message = Some(time);
        if self.wait_up {
            self.next.at = at.map(|v| v.clamp(0.0, 1.0));
            if message == wm::WM_LBUTTONUP {
                self.wait_up = false;
            }
            return;
        }
        if matches!(message, wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK)
            && self
                .sampled_release
                .is_some_and(|released| time.wrapping_sub(released) <= 2_000)
        {
            self.sampled_release = None;
            return;
        }
        self.event(message, at);
    }

    #[allow(dead_code)]
    pub(super) fn sample(&mut self, at: Option<[f32; 2]>, down: bool) -> Pointer {
        self.sample_at(at, down, 0)
    }

    fn sample_over(&mut self, at: Option<[f32; 2]>, down: bool, over: bool) -> Pointer {
        // SAFETY: plain Win32 tick counter.
        let now = unsafe { wm::GetMessageTime() as u32 };
        let at = if over { at } else { None };
        self.sample_at(at, down, now)
    }

    fn sample_at(&mut self, at: Option<[f32; 2]>, down: bool, now: u32) -> Pointer {
        if let Some(p) = self.edges.pop_front() {
            return p;
        }
        if self.wait_up {
            if !down {
                self.wait_up = false;
            }
            return self.drain();
        }
        if !self.position_message
            && let Some(pos) = at
        {
            let clamped = pos.map(|v| v.clamp(0.0, 1.0));
            if clamped != self.next.at {
                self.next.at = clamped;
                self.next.moved = true;
            }
        }
        if !self.button_message {
            if down && !self.next.down && at.is_some() {
                self.next.pressed = true;
                self.next.down = true;
            } else if !down && self.next.down {
                self.next.released = true;
                self.next.down = false;
                self.sampled_release = Some(now);
            }
        }
        self.position_message = false;
        self.button_message = false;
        self.take()
    }

    fn drain(&mut self) -> Pointer {
        let p = self.next;
        self.next = Pointer {
            at: p.at,
            down: p.down,
            ..Pointer::default()
        };
        p
    }

    fn take(&mut self) -> Pointer {
        self.edges.pop_front().unwrap_or_else(|| self.drain())
    }

    fn cancel(&mut self) {
        let released = self.next.down || self.next.released || !self.edges.is_empty();
        self.edges.clear();
        self.wait_up = true;
        self.sampled_release = None;
        self.position_message = false;
        self.button_message = false;
        self.wheel_rest = 0;
        self.next = Pointer {
            at: self.next.at,
            released,
            ..Pointer::default()
        };
    }

    fn queue(&mut self) {
        let edge = self.drain();
        self.edges.push_back(edge);
    }

    fn scroll(&mut self, delta: i16) {
        if self.next.pressed || self.next.released {
            self.queue();
        }
        self.wheel_rest -= i32::from(delta);
        self.next.wheel += self.wheel_rest / 120;
        self.wheel_rest %= 120;
    }

    fn event(&mut self, message: u32, at: [f32; 2]) {
        let at = at.map(|v| v.clamp(0.0, 1.0));
        let press = matches!(message, wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK);
        let moved = at != self.next.at;
        if (moved && (self.next.pressed || self.next.released))
            || (press && (self.next.released || self.next.wheel != 0))
        {
            self.queue();
        }
        self.next.at = at;
        self.next.moved |= moved;
        if press && !self.next.down {
            self.next.pressed = true;
            self.next.down = true;
        } else if message == wm::WM_LBUTTONUP && self.next.down {
            self.next.released = true;
            self.next.down = false;
        }
    }
}

fn input() -> MutexGuard<'static, Option<Input>> {
    static INPUT: Mutex<Option<Input>> = Mutex::new(None);
    INPUT.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn foreground() -> Option<HWND> {
    let mut pid = 0;
    // SAFETY: plain queries with stack PID.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        (!hwnd.is_null() && wm::GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid == std::process::id())
            .then_some(hwnd)
    }
}

fn normalize(point: POINT, rect: RECT) -> [f32; 2] {
    [
        point.x as f32 / rect.right.max(1) as f32,
        point.y as f32 / rect.bottom.max(1) as f32,
    ]
}

fn client(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: plain Win32 GetClientRect.
    (unsafe { wm::GetClientRect(hwnd, &mut rect) } != 0 && rect.right > 0 && rect.bottom > 0).then_some(rect)
}

fn cursor(hwnd: HWND) -> Option<([f32; 2], bool)> {
    let mut screen = POINT::default();
    let rect = client(hwnd)?;
    // SAFETY: plain Win32 cursor & child-window queries.
    unsafe {
        if wm::GetCursorPos(&mut screen) == 0 {
            return None;
        }
        let hit = wm::WindowFromPoint(screen);
        let over = !hit.is_null() && (hit == hwnd || wm::IsChild(hwnd, hit) != 0);
        let mut local = screen;
        (ScreenToClient(hwnd, &mut local) != 0).then(|| (normalize(local, rect), over))
    }
}

pub(crate) fn cancel() {
    if let Some(state) = input().as_mut() {
        state.cancel();
    }
}

pub(crate) fn window_message(hwnd: HWND, message: u32, wparam: usize, lparam: isize) {
    if foreground() != Some(hwnd) {
        return;
    }
    if message == wm::WM_MOUSEWHEEL {
        if let Some(state) = input().as_mut() {
            state.scroll((wparam >> 16) as i16);
        }
    } else if let Some(rect) = client(hwnd)
        && let Some(state) = input().as_mut()
    {
        let point = POINT {
            x: lparam as i16 as i32,
            y: (lparam >> 16) as i16 as i32,
        };
        // SAFETY: executing inside WndProc for current message.
        state.message(message, normalize(point, rect), unsafe { wm::GetMessageTime() as u32 });
    }
}

pub(super) fn take() -> Option<Pointer> {
    let Some(hwnd) = foreground() else {
        cancel();
        return None;
    };
    let mut guard = input();
    let state = guard.as_mut()?;
    let (at, over) = match cursor(hwnd) {
        Some((at, over)) => (Some(at), over),
        None => (None, false),
    };
    Some(state.sample_over(at, mnk::os_button_down(1), over))
}

pub(crate) fn set_open(open: bool) {
    let state = open.then(|| {
        let at = foreground()
            .and_then(cursor)
            .map(|(at, _)| at)
            .unwrap_or_default()
            .map(|v| v.clamp(0.0, 1.0));
        Input::opened(at, mnk::os_button_down(1))
    });
    *input() = state;
}
