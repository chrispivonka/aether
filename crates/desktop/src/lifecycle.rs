// SPDX-License-Identifier: MPL-2.0
//! Opt-in checks for the ordinary bundled page. No timers during normal browsing.
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

use super::AppState;

#[derive(Debug, Default)]
pub enum Probe {
    #[default]
    Initial,
    Resizing(PhysicalSize<u32>),
    WaitingForChange,
    Restoring,
    Repaint,
    Idle(Instant, Option<u64>),
    Done,
}

// winit 0.30.13 returns an empty title on X11. Read this window's
// UTF-8 title directly from the test display after tab transitions.
#[cfg(target_os = "linux")]
fn verify_private_title(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    let id = match window.window_handle().unwrap().as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).unwrap(),
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        RawWindowHandle::Wayland(_) => {
            assert!(window.title().starts_with("Private · "));
            return;
        }
        _ => panic!("Unexpected Linux display backend"),
    };
    let (connection, _) = x11rb::connect(None).unwrap();
    let atom = connection
        .intern_atom(false, b"_NET_WM_NAME")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let property = connection
        .get_property(false, id, atom, AtomEnum::ANY, 0, 256)
        .unwrap()
        .reply()
        .unwrap();
    assert!(property.value.starts_with("Private · ".as_bytes()));
}

impl AppState {
    // Feed synthetic geometry through the same handlers as OS events. Do this
    // before requesting a real resize, so completion still requires a new frame.
    fn check_geometry(&mut self) {
        use crate::tabs::Action;
        let first = self.tabs.active().id();
        for _ in 0..3 {
            assert!(self.tab_action(Action::Create));
            assert_ne!(first, self.tabs.active().id());
            assert!(self.tab_action(Action::Previous));
            assert_eq!(first, self.tabs.active().id());
            assert!(self.tab_action(Action::Next));
            assert!(self.tab_action(Action::Close));
            assert_eq!(first, self.tabs.active().id());
        }
        assert!(!self.tab_action(Action::Close));
        #[cfg(target_os = "linux")]
        if self.private {
            verify_private_title(&self.display.window);
            println!("Private window title verified");
        }
        println!("Tab churn and final close verified");
        let original = self.tabs.active().size();
        for empty in [PhysicalSize::new(0, 480), PhysicalSize::new(640, 0)] {
            self.resize(empty);
            assert!(!self.drawable);
            assert_eq!(self.tabs.active().size(), original);
        }
        let scale = self.display.window.scale_factor();
        let alternate = if scale < 1.5 { 1.5 } else { 1.0 };
        self.change_scale(alternate);
        assert_eq!(
            self.tabs.active().hidpi_scale_factor().get(),
            alternate as f32
        );
        self.change_scale(scale);
        assert_eq!(self.tabs.active().hidpi_scale_factor().get(), scale as f32);
        assert!(self.drawable);
        println!("Synthetic zero-size and scale round trip passed");
    }

    pub fn presented(&mut self, event_loop: &ActiveEventLoop) {
        if matches!(self.probe, Some(Probe::Initial)) {
            self.check_geometry();
        }
        let Some(probe) = &mut self.probe else { return };
        let window = &self.display.window;
        let size = window.inner_size();
        match *probe {
            Probe::Initial => {
                let target = if size.width == 640 {
                    PhysicalSize::new(720, 450)
                } else {
                    PhysicalSize::new(640, 400)
                };
                println!(
                    "Initial {size:?}, scale {}, requesting {target:?}",
                    window.scale_factor()
                );
                *probe = Probe::Resizing(target);
                self.display.frame_ready.set(false);
                if let Some(actual) = window.request_inner_size(target) {
                    self.resize(actual);
                }
            }
            Probe::Resizing(target) if size == target => {
                println!("Resized {size:?}, scale {}", window.scale_factor());
                if cfg!(target_os = "macos") {
                    *probe = Probe::WaitingForChange;
                    window.set_minimized(true);
                } else if cfg!(windows) {
                    *probe = Probe::WaitingForChange;
                    window.set_maximized(true);
                } else {
                    *probe = Probe::Repaint;
                    window.request_redraw();
                }
            }
            Probe::Repaint => {
                println!("Repainted {size:?}, scale {}", window.scale_factor());
                let start = Instant::now();
                *probe = Probe::Idle(start, cpu_ticks());
                event_loop.set_control_flow(ControlFlow::WaitUntil(start + SAMPLE));
            }
            _ => {}
        }
    }

    pub fn check_transition(&mut self, event_loop: &ActiveEventLoop) {
        let Some(probe) = &mut self.probe else { return };
        if let Probe::Idle(start, ticks) = *probe {
            let elapsed = start.elapsed();
            if elapsed >= SAMPLE {
                if let (Some(before), Some(after)) = (ticks, cpu_ticks()) {
                    println!(
                        "Idle CPU ticks {} in {} ms",
                        after.saturating_sub(before),
                        elapsed.as_millis()
                    );
                }
                *probe = Probe::Done;
                event_loop.exit();
            }
            return;
        }
        let window = &self.display.window;
        if !matches!(probe, Probe::WaitingForChange | Probe::Restoring) {
            return;
        }
        let changed = if cfg!(windows) {
            Some(window.is_maximized())
        } else {
            window.is_minimized()
        };
        match *probe {
            Probe::WaitingForChange if changed == Some(true) => {
                *probe = Probe::Restoring;
                if cfg!(windows) {
                    println!("Observed maximized window");
                    window.set_maximized(false);
                } else {
                    println!("Observed minimized window");
                    window.set_minimized(false);
                }
            }
            Probe::Restoring if changed == Some(false) => {
                println!("Observed restored window");
                *probe = Probe::Repaint;
                event_loop.set_control_flow(ControlFlow::Wait);
                self.resize(window.inner_size());
                return;
            }
            _ => {}
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(50),
        ));
    }
}

const SAMPLE: Duration = Duration::from_secs(2);

// Linux process totals include Servo threads. Fields 14 and 15 follow the
// parenthesized command name, which may itself contain spaces or parentheses.
fn cpu_ticks() -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    parse_ticks(&stat)
}

fn parse_ticks(stat: &str) -> Option<u64> {
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    let user = fields.nth(11)?.parse::<u64>().ok()?;
    user.checked_add(fields.next()?.parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::parse_ticks;

    #[test]
    fn process_ticks_exclude_child_processes() {
        assert_eq!(
            parse_ticks("1 (a ) b) S 4 5 6 7 8 9 10 11 12 13 14 15 16 17"),
            Some(29)
        );
        assert_eq!(parse_ticks("1 (truncated) S"), None);
    }
}
