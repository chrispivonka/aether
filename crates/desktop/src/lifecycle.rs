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
    Done,
}

impl AppState {
    pub fn presented(&mut self, event_loop: &ActiveEventLoop) {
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
                *probe = Probe::Done;
                event_loop.exit();
            }
            _ => {}
        }
    }

    pub fn check_transition(&mut self, event_loop: &ActiveEventLoop) {
        let Some(probe) = &mut self.probe else { return };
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
