// SPDX-License-Identifier: MPL-2.0
//! Native input for the ordinary WebView only. Nothing here crosses the worker pipe.
use servo::{
    Code, CompositionEvent, CompositionState, ImeEvent, InputEvent, Key, KeyState, KeyboardEvent,
    Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent, MouseLeftViewportEvent,
    MouseMoveEvent, NamedKey, WebView, WheelDelta, WheelEvent, WheelMode,
};
use webrender_api::units::DevicePoint;
use winit::event::{ElementState, Ime, MouseButton as Button, MouseScrollDelta, WindowEvent};
use winit::keyboard::{
    Key as NativeKey, KeyLocation, ModifiersState, NamedKey as NativeNamed, PhysicalKey,
};

#[derive(Default)]
pub struct Input {
    pointer: Option<DevicePoint>,
    held: Vec<MouseButton>,
    modifiers: Modifiers,
    composing: bool,
}

fn modifiers(keys: ModifiersState) -> Modifiers {
    let mut flags = Modifiers::empty();
    flags.set(Modifiers::SHIFT, keys.shift_key());
    flags.set(Modifiers::CONTROL, keys.control_key());
    flags.set(Modifiers::ALT, keys.alt_key());
    flags.set(Modifiers::META, keys.super_key());
    flags
}

fn key(key: NativeKey) -> Key {
    match key {
        NativeKey::Character(text) => Key::Character(text.to_string()),
        NativeKey::Named(NativeNamed::Space) => Key::Character(" ".into()),
        NativeKey::Named(NativeNamed::Super) => Key::Named(NamedKey::Meta),
        NativeKey::Named(named) => Key::Named(
            format!("{named:?}")
                .parse()
                .unwrap_or(NamedKey::Unidentified),
        ),
        NativeKey::Dead(_) => Key::Named(NamedKey::Dead),
        NativeKey::Unidentified(_) => Key::Named(NamedKey::Unidentified),
    }
}

fn wheel(delta: MouseScrollDelta, scale: f64) -> Option<WheelDelta> {
    // Servo 0.9 scrolls in device pixels. Convert lines once, keeping the
    // demo's 76 logical pixels per line. PixelDelta is already physical.
    let (x, y) = match delta {
        MouseScrollDelta::LineDelta(x, y) => {
            (f64::from(x) * 76.0 * scale, f64::from(y) * 76.0 * scale)
        }
        MouseScrollDelta::PixelDelta(p) => (p.x, p.y),
    };
    (x.is_finite() && y.is_finite()).then_some(WheelDelta {
        x,
        y,
        z: 0.,
        mode: WheelMode::DeltaPixel,
    })
}

impl Input {
    fn keyboard(
        &self,
        physical_key: PhysicalKey,
        logical_key: NativeKey,
        location: KeyLocation,
        state: ElementState,
        repeat: bool,
    ) -> InputEvent {
        let code = match physical_key {
            PhysicalKey::Code(code) => format!("{code:?}").parse().unwrap_or(Code::Unidentified),
            _ => Code::Unidentified,
        };
        let location = match location {
            KeyLocation::Standard => Location::Standard,
            KeyLocation::Left => Location::Left,
            KeyLocation::Right => Location::Right,
            KeyLocation::Numpad => Location::Numpad,
        };
        let state = match state {
            ElementState::Pressed => KeyState::Down,
            ElementState::Released => KeyState::Up,
        };
        InputEvent::Keyboard(KeyboardEvent::new_without_event(
            state,
            key(logical_key),
            code,
            location,
            self.modifiers,
            repeat,
            self.composing,
        ))
    }

    fn ime(&mut self, event: Ime, mut send: impl FnMut(InputEvent)) {
        let composition =
            |state, data| InputEvent::Ime(ImeEvent::Composition(CompositionEvent { state, data }));
        match event {
            Ime::Enabled => {}
            Ime::Preedit(text, _) if !text.is_empty() => {
                if !self.composing {
                    send(composition(CompositionState::Start, String::new()));
                    self.composing = true;
                }
                send(composition(CompositionState::Update, text));
            }
            Ime::Commit(text) if !self.composing => send(InputEvent::Ime(ImeEvent::Commit(text))),
            Ime::Commit(_) | Ime::Preedit(_, _) | Ime::Disabled if self.composing => {
                // Winit clears preedit immediately before a commit. Servo
                // replaces selected preedit on Update and deselects on End.
                let text = if let Ime::Commit(text) = event {
                    text
                } else {
                    String::new()
                };
                send(composition(CompositionState::Update, text.clone()));
                send(composition(CompositionState::End, text));
                self.composing = false;
            }
            _ => {}
        }
    }

    fn leave(&mut self, view: &WebView) {
        if self.pointer.take().is_some() {
            // Cancel outside the viewport so a focus loss cannot click the last target.
            let point = DevicePoint::new(-1., -1.);
            for button in self.held.drain(..) {
                view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    MouseButtonAction::Up,
                    button,
                    point.into(),
                )));
            }
            view.notify_input_event(InputEvent::MouseLeftViewport(MouseLeftViewportEvent {
                focus_moving_to_another_iframe: false,
            }));
        }
    }

    pub fn handle(&mut self, view: &WebView, event: WindowEvent) {
        let send = |input| {
            view.notify_input_event(input);
        };
        match event {
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.leave(view);
                    self.modifiers = Modifiers::empty();
                    self.ime(Ime::Disabled, send);
                }
                view.set_focused(focused);
            }
            WindowEvent::ModifiersChanged(keys) => self.modifiers = modifiers(keys.state()),
            WindowEvent::CursorMoved { position, .. } => {
                // Winit physical coordinates match Servo device coordinates,
                // even on Retina. Servo applies its own device-to-page scale.
                let point = DevicePoint::new(position.x as f32, position.y as f32);
                if !point.x.is_finite() || !point.y.is_finite() {
                    return;
                }
                self.pointer = Some(point);
                send(InputEvent::MouseMove(MouseMoveEvent::new(point.into())));
            }
            WindowEvent::CursorLeft { .. } => self.leave(view),
            WindowEvent::MouseInput { button, state, .. } => {
                let Some(point) = self.pointer else { return };
                let button = match button {
                    Button::Left => MouseButton::Primary,
                    Button::Middle => MouseButton::Auxiliary,
                    Button::Right => MouseButton::Secondary,
                    Button::Back => MouseButton::Back,
                    Button::Forward => MouseButton::Forward,
                    Button::Other(n) => MouseButton::Other(n),
                };
                let action = if state.is_pressed() {
                    if self.held.contains(&button) {
                        return;
                    }
                    self.held.push(button);
                    MouseButtonAction::Down
                } else {
                    let Some(index) = self.held.iter().position(|held| *held == button) else {
                        return;
                    };
                    self.held.swap_remove(index);
                    MouseButtonAction::Up
                };
                send(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    button,
                    point.into(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(point) = self.pointer else { return };
                if let Some(delta) = wheel(delta, view.hidpi_scale_factor().get().into()) {
                    send(InputEvent::Wheel(WheelEvent::new(
                        delta,
                        point.into(),
                        self.modifiers,
                    )));
                }
            }
            WindowEvent::Ime(event) if view.focused() => self.ime(event, send),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if view.focused() => {
                send(self.keyboard(
                    event.physical_key,
                    event.logical_key,
                    event.location,
                    event.state,
                    event.repeat,
                ));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline;
    use servo::{ServoBuilder, SoftwareRenderingContext, WebViewBuilder};
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::{DeviceId, TouchPhase};

    #[test]
    fn line_units_follow_scale_and_trackpad_pixels_do_not() {
        let lines = wheel(MouseScrollDelta::LineDelta(0.5, -1.), 1.5).unwrap();
        assert_eq!(
            (lines.x, lines.y, lines.mode),
            (57., -114., WheelMode::DeltaPixel)
        );
        let pixels = wheel(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(0., -2.25)),
            2.,
        )
        .unwrap();
        let shifted = WheelEvent::new(
            pixels,
            DevicePoint::new(10., 20.).into(),
            modifiers(ModifiersState::SHIFT),
        );
        assert_eq!((shifted.delta.x, shifted.delta.y), (-2.25, 0.));
        assert!(wheel(MouseScrollDelta::LineDelta(f32::NAN, 0.), 1.).is_none());
        assert_eq!(
            key(NativeKey::Named(NativeNamed::Space)),
            Key::Character(" ".into())
        );
        assert_eq!(
            key(NativeKey::Named(NativeNamed::ArrowLeft)),
            Key::Named(NamedKey::ArrowLeft)
        );
    }

    #[test]
    fn edit_and_scroll_a_local_form() {
        rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .unwrap();
        let profile = tempfile::tempdir().unwrap();
        let mut options = offline::options();
        options.config_dir = Some(profile.path().to_owned());
        let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(480, 320)).unwrap());
        let servo = ServoBuilder::default().opts(options).build();
        let policy = Rc::new(offline::Offline::new(|_| {}));
        servo.set_delegate(policy.clone());
        let view = WebViewBuilder::new(&servo, context)
            .url(aether_core::start_page())
            .clipboard_delegate(policy.clone())
            .delegate(policy)
            .build();
        let wait = |title: &str| {
            let start = Instant::now();
            while view.page_title().as_deref() != Some(title)
                || view.load_status() != servo::LoadStatus::Complete
            {
                assert!(
                    start.elapsed() < Duration::from_secs(12),
                    "waiting for {title}, got {:?}",
                    view.page_title()
                );
                servo.spin_event_loop();
                view.paint();
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait("Aether");
        view.evaluate_javascript(
            r#"
            document.body.style.cssText = 'display:block;height:2400px';
            const field = document.createElement('input');
            document.body.replaceChildren(field);
            field.value='abc';
            field.focus();
            field.setSelectionRange(1,1);
            field.onkeyup=e=>{
                if(e.key==='ArrowRight' && e.shiftKey && field.selectionStart===1 &&
                   field.selectionEnd===2)document.title='selected';
            };
            window.addEventListener('click',e=>{
                if(e.button===0 && e.clientX===150 && e.clientY===120)document.title='clicked';
            });
            field.oninput=()=>{document.title=field.value};
            let seen=false;
            function check(){if(seen && scrollY>0)document.title='scrolled'}
            window.addEventListener('wheel',e=>{
                seen=e.clientX===150 && e.clientY===120 && e.deltaY===76 && e.deltaMode===0;
                check();
            });
            window.addEventListener('scroll',check);
            document.title='ready';
        "#,
            |_| {},
        );
        wait("ready");
        let mut input = Input::default();
        input.handle(
            &view,
            WindowEvent::ModifiersChanged(ModifiersState::SHIFT.into()),
        );
        for state in [ElementState::Pressed, ElementState::Released] {
            view.notify_input_event(input.keyboard(
                PhysicalKey::Code(winit::keyboard::KeyCode::ArrowRight),
                NativeKey::Named(NativeNamed::ArrowRight),
                KeyLocation::Standard,
                state,
                false,
            ));
        }
        wait("selected");
        input.handle(
            &view,
            WindowEvent::ModifiersChanged(ModifiersState::empty().into()),
        );
        for event in [
            Ime::Enabled,
            Ime::Preedit("に".into(), Some((3, 3))),
            Ime::Preedit(String::new(), None),
            Ime::Commit("日本".into()),
        ] {
            input.handle(&view, WindowEvent::Ime(event));
        }
        wait("a日本c");
        let device_id = DeviceId::dummy();
        input.handle(
            &view,
            WindowEvent::CursorMoved {
                device_id,
                position: PhysicalPosition::new(150., 120.),
            },
        );
        for state in [ElementState::Pressed, ElementState::Released] {
            input.handle(
                &view,
                WindowEvent::MouseInput {
                    device_id,
                    button: Button::Left,
                    state,
                },
            );
        }
        wait("clicked");
        input.handle(
            &view,
            WindowEvent::MouseWheel {
                device_id,
                delta: MouseScrollDelta::LineDelta(0., -1.),
                phase: TouchPhase::Moved,
            },
        );
        wait("scrolled");
        input.handle(&view, WindowEvent::Focused(false));
        assert!(!view.focused() && input.pointer.is_none() && !input.composing);
    }
}
