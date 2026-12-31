// SPDX-License-Identifier: MPL-2.0
use crate::frame::Frame;
use crate::wire::*;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::Window;

pub type Reply = io::Result<Option<Frame>>;
type Packet = [u8; 9];

// Exactly one transaction can be outstanding. Slow or stalled workers never
// block window close, redraw or focus handling on the main thread.
pub struct Live {
    tx: SyncSender<Packet>,
    pending: Option<Instant>,
    next: Instant,
    size: (u16, u16),
    cursor: Option<(u16, u16)>,
    keys: ModifiersState,
    focused: bool,
    queue: VecDeque<(u8, u16, u16)>,
}

fn exchange(packet: Packet) -> Reply {
    let r = Request::decode(packet)?;
    let mut output = io::stdout().lock();
    output.write_all(&packet)?;
    output.flush()?;
    drop(output);
    Frame::reply(&mut io::stdin().lock(), r.width, r.height)
}

impl Live {
    pub fn new(proxy: EventLoopProxy<Reply>) -> Self {
        let (tx, rx) = sync_channel(1);
        std::thread::spawn(move || {
            while let Ok(packet) = rx.recv() {
                let reply = exchange(packet);
                let failed = reply.is_err();
                if proxy.send_event(reply).is_err() || failed {
                    break;
                }
            }
        });
        Self {
            tx,
            pending: None,
            next: Instant::now(),
            size: (0, 0),
            cursor: None,
            keys: ModifiersState::empty(),
            focused: false,
            queue: VecDeque::new(),
        }
    }

    pub fn received(&mut self) {
        self.pending = None;
        self.next = Instant::now() + Duration::from_millis(32);
    }

    pub fn tick(&mut self, window: &Window, events: &ActiveEventLoop) -> io::Result<()> {
        let now = Instant::now();
        if let Some(deadline) = self.pending {
            if now >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            events.set_control_flow(ControlFlow::WaitUntil(deadline));
            return Ok(());
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            events.set_control_flow(ControlFlow::Wait);
            return Ok(());
        }
        let scale = window
            .scale_factor()
            .max(size.width as f64 / MAX_WIDTH as f64)
            .max(size.height as f64 / MAX_HEIGHT as f64);
        let w = (size.width as f64 / scale).round().max(1.) as u16;
        let h = (size.height as f64 / scale).round().max(1.) as u16;
        if self.size != (w, h) {
            self.size = (w, h);
            self.cursor = None;
            self.queue.clear();
        } else if self.queue.is_empty() && now < self.next {
            events.set_control_flow(ControlFlow::WaitUntil(self.next));
            return Ok(());
        }
        let (op, x, y) = self.queue.pop_front().unwrap_or((POLL, 0, 0));
        let mut packet = [0; 9];
        packet[0] = op;
        for (slot, value) in packet[1..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip([w, h, x, y])
        {
            slot.copy_from_slice(&value.to_be_bytes());
        }
        self.tx
            .try_send(packet)
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        let deadline = now + Duration::from_secs(25);
        self.pending = Some(deadline);
        events.set_control_flow(ControlFlow::WaitUntil(deadline));
        Ok(())
    }

    pub fn input(&mut self, window: &Window, event: &WindowEvent) {
        let action = match event {
            WindowEvent::Focused(active) => {
                self.focused = *active;
                self.keys = ModifiersState::empty();
                self.cursor = None;
                self.queue.clear();
                return;
            }
            WindowEvent::ModifiersChanged(m) => {
                self.keys = m.state();
                if !self.keys.is_empty() {
                    self.cursor = None;
                    self.queue.clear();
                }
                return;
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                return;
            }
            _ if !self.focused || !self.keys.is_empty() => return,
            WindowEvent::CursorMoved { position, .. } => {
                let s = window.inner_size();
                if !(0.0..s.width as f64).contains(&position.x)
                    || !(0.0..s.height as f64).contains(&position.y)
                    || self.size.0 == 0
                {
                    self.cursor = None;
                    return;
                }
                self.cursor = Some((
                    (position.x * self.size.0 as f64 / s.width as f64) as u16,
                    (position.y * self.size.1 as f64 / s.height as f64) as u16,
                ));
                MOVE
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => CLICK,
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                if dy > 0. {
                    WHEEL_UP
                } else if dy < 0. {
                    WHEEL_DOWN
                } else {
                    return;
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => match event.logical_key {
                Key::Named(NamedKey::ArrowUp) => UP,
                Key::Named(NamedKey::ArrowDown) => DOWN,
                Key::Named(NamedKey::Tab) => TAB,
                Key::Named(NamedKey::Enter) => ENTER,
                _ => return,
            },
            _ => return,
        };
        let (x, y) = if action <= WHEEL_DOWN {
            let Some(p) = self.cursor else { return };
            p
        } else {
            (0, 0)
        };
        if action == MOVE && self.queue.back().is_some_and(|p| p.0 == MOVE) {
            self.queue.pop_back();
        }
        if self.queue.len() < 16 {
            self.queue.push_back((action, x, y));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::wire::*;

    #[test]
    fn only_defined_actions_and_in_bounds_coordinates() {
        for action in 0..=u8::MAX {
            let mut command = [action, 0, 64, 0, 32, 0, 0, 0, 0];
            assert_eq!(Request::decode(command).is_ok(), action <= ENTER);
            command[6] = 63;
            command[8] = 31;
            assert_eq!(
                Request::decode(command).is_ok(),
                (MOVE..=WHEEL_DOWN).contains(&action)
            );
            command[6] = 64;
            assert!(Request::decode(command).is_err());
        }
    }

    #[test]
    fn rejects_large_or_empty_viewports() {
        for (w, h) in [(0, 1), (1, 0), (MAX_WIDTH + 1, 1), (1, MAX_HEIGHT + 1)] {
            let [a, b] = w.to_be_bytes();
            let [c, d] = h.to_be_bytes();
            assert!(Request::decode([POLL, a, b, c, d, 0, 0, 0, 0]).is_err());
        }
    }
}
