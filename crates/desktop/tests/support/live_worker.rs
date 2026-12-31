// SPDX-License-Identifier: MPL-2.0
use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::wire::*;
use embedder_traits::{
    KeyboardEvent, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
};
use servo::{
    InputEvent, Key, KeyState, Modifiers, NamedKey, Servo, WebView, WheelDelta, WheelEvent,
    WheelMode,
};
use webrender_api::units::DevicePoint;
use winit::dpi::PhysicalSize;

fn dispatch(view: &WebView, request: Request) {
    let point = DevicePoint::new(request.x.into(), request.y.into()).into();
    match request.action {
        MOVE | CLICK => {
            view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
            if request.action == CLICK {
                for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
                    view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                        action,
                        MouseButton::Primary,
                        point,
                    )));
                }
            }
        }
        WHEEL_UP | WHEEL_DOWN => {
            let delta = WheelDelta {
                x: 0.,
                y: if request.action == WHEEL_UP {
                    76.
                } else {
                    -76.
                },
                z: 0.,
                mode: WheelMode::DeltaPixel,
            };
            view.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                delta,
                point,
                Modifiers::default(),
            )));
        }
        key => {
            let named = match key {
                UP => NamedKey::ArrowUp,
                DOWN => NamedKey::ArrowDown,
                TAB => NamedKey::Tab,
                ENTER => NamedKey::Enter,
                _ => return,
            };
            for state in [KeyState::Down, KeyState::Up] {
                view.notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(
                    state,
                    Key::Named(named),
                )));
            }
        }
    }
}

pub fn serve(servo: &Servo, view: &WebView, dirty: &Cell<bool>) -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut viewport = None;
    loop {
        let mut bytes = [0; 9];
        if input.read(&mut bytes[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut bytes[1..])?;
        let request = Request::decode(bytes)?;
        let size = PhysicalSize::new(u32::from(request.width), u32::from(request.height));
        if viewport != Some(size) {
            view.resize(size);
            viewport = Some(size);
            dirty.set(true);
        }
        dispatch(view, request);
        servo.spin_event_loop();
        if !dirty.replace(false) {
            output.write_all(b"I")?;
        } else {
            let result = Rc::new(RefCell::new(None));
            let target = result.clone();
            view.take_screenshot(None, move |frame| *target.borrow_mut() = Some(frame));
            let start = Instant::now();
            while result.borrow().is_none() {
                if start.elapsed() > Duration::from_secs(12) {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                view.paint();
                servo.spin_event_loop();
                std::thread::sleep(Duration::from_millis(2));
            }
            let image = result
                .take()
                .unwrap()
                .map_err(|_| io::Error::other("Viewport capture failed"))?;
            if image.dimensions() != (size.width, size.height) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            output.write_all(b"F")?;
            output.write_all(image.as_raw())?;
            // The screenshot itself emits a frame notification.
            dirty.set(false);
        }
        output.flush()?;
    }
}
