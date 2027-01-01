/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// Adapted from Servo v0.9.0, components/servo/examples/winit_minimal.rs.
#![forbid(unsafe_code)]

mod address;
mod frame;
mod input;
mod lifecycle;
mod live;
mod offline;
mod preview;
#[cfg(target_os = "linux")]
mod private;
mod profile;
mod tabs;
mod wire;

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;

use embedder_traits::LoadStatus;
use euclid::Scale;
use servo::{RenderingContext, Servo, ServoBuilder, WebViewBuilder, WindowRenderingContext};
use tracing::warn;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::EventLoop;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let private_requested = args
        .iter()
        .any(|arg| arg.as_encoded_bytes().starts_with(b"--private"));
    #[cfg(target_os = "linux")]
    let _private_lock = if private_requested {
        let lifecycle = args.len() == 2 && args[1] == "--lifecycle-test";
        if args.len() != 1 && !lifecycle {
            return Err("Use --private alone, without profile or preview options".into());
        }
        if args[0] == "--private" {
            return Ok(private::launch(lifecycle)?);
        }
        if args[0] != "--private-window" {
            return Err("Invalid private window options".into());
        }
        Some(private::join()?)
    } else {
        None
    };
    #[cfg(not(target_os = "linux"))]
    if private_requested {
        return Err("Private windows require verified temporary storage on Linux".into());
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--classify-address")) {
        return Ok(address::run()?);
    }
    let live = std::env::args_os().any(|arg| arg == "--live-frame");
    if live || std::env::args_os().any(|arg| arg == "--offline-frame") {
        return preview::run(live, std::env::args_os().any(|arg| arg == "--smoke-test"));
    }
    let profile::Startup::Run(profile) = profile::startup()? else {
        return Ok(());
    };
    let mut options = offline::options();
    if let Some(profile) = &profile {
        profile.configure(&mut options, None)?;
    }
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| "TLS provider already initialized")?;

    let event_loop = EventLoop::with_user_event().build().map_err(|e| {
        format!("Cannot open the desktop event loop. Check the display session: {e}")
    })?;
    let mut app = App::new(&event_loop, options);
    event_loop.run_app(&mut app)?;
    app.close();
    if let App::Failed(reason) = app {
        return Err(reason.into());
    }
    Ok(())
}

struct AppState {
    // Drop the view and rendering context before the native window.
    tabs: tabs::Tabs,
    keys: winit::keyboard::ModifiersState,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    display: Rc<Display>,
    delegate: std::rc::Weak<offline::Offline>,
    input: input::Input,
    private: bool,
    smoke: bool,
    probe: Option<lifecycle::Probe>,
    drawable: bool,
}

// The delegate never owns a WebView, so it cannot keep a closed tab alive.
struct Display {
    window: Window,
    frame_ready: Cell<bool>,
}

enum App {
    Initial(Waker, Box<servo::Opts>),
    Running(Box<AppState>),
    Closed,
    Failed(String),
}

impl App {
    // No more callbacks may paint or spin Servo once the last view closes.
    fn close(&mut self) {
        if !matches!(self, Self::Running(_)) {
            return;
        }
        if let Self::Running(state) = std::mem::replace(self, Self::Closed)
            && let Some(probe) = &state.probe
        {
            if !matches!(probe, lifecycle::Probe::Done) {
                *self = Self::Failed("Window closed before lifecycle verification finished".into());
                return;
            }
            let delegate = state.delegate.clone();
            let display = Rc::downgrade(&state.display);
            drop(state);
            if delegate.upgrade().is_some() || display.upgrade().is_some() {
                *self = Self::Failed("Desktop delegate or display survived teardown".into());
                return;
            }
            println!("AETHER_LIFECYCLE_OK");
        }
    }

    fn new(event_loop: &EventLoop<WakerEvent>, options: servo::Opts) -> Self {
        Self::Initial(Waker::new(event_loop), Box::new(options))
    }
}

impl AppState {
    fn open(
        event_loop: &winit::event_loop::ActiveEventLoop,
        waker: Waker,
        options: servo::Opts,
    ) -> Result<Self, String> {
        let private = std::env::args_os()
            .nth(1)
            .is_some_and(|a| a == "--private-window");
        let initial_title = if private {
            "Private · Aether"
        } else {
            "Aether"
        };
        let window = event_loop
            .create_window(Window::default_attributes().with_title(initial_title))
            .map_err(|e| format!("Could not create a native window: {e}"))?;
        let size = window.inner_size();
        let drawable = size.width > 0 && size.height > 0;
        let initial = winit::dpi::PhysicalSize::new(size.width.max(1), size.height.max(1));
        let rendering_context = Rc::new(
            WindowRenderingContext::new(
                event_loop
                    .display_handle()
                    .map_err(|e| format!("Display unavailable: {e}"))?,
                window
                    .window_handle()
                    .map_err(|e| format!("Window unavailable: {e}"))?,
                initial,
            )
            .map_err(|e| {
                format!("Check desktop graphics drivers. Renderer startup failed: {e:?}")
            })?,
        );
        rendering_context
            .make_current()
            .map_err(|e| format!("Cannot activate graphics context: {e:?}"))?;
        let servo = ServoBuilder::default()
            .opts(options)
            .event_loop_waker(Box::new(waker))
            .build();
        servo.setup_logging();
        let display = Rc::new(Display {
            window,
            frame_ready: Cell::new(false),
        });
        let target = Rc::downgrade(&display);
        let mut policy = offline::Offline::new(move |frame| {
            let Some(target) = target.upgrade() else {
                return;
            };
            if frame {
                target.frame_ready.set(true);
            }
            target.window.request_redraw();
        });
        let ime_target = Rc::downgrade(&display);
        policy.ime = Some(Box::new(move |enabled| {
            if let Some(target) = ime_target.upgrade() {
                target.window.set_ime_allowed(enabled);
            }
        }));
        let policy = Rc::new(policy);
        let delegate = Rc::downgrade(&policy);
        servo.set_delegate(policy.clone());
        let view = WebViewBuilder::new(&servo, rendering_context.clone())
            .url(aether_core::start_page())
            .hidpi_scale_factor(Scale::new(display.window.scale_factor() as f32))
            .clipboard_delegate(policy.clone())
            .delegate(policy.clone())
            .build();
        policy.select(Some(view.id()));
        view.set_focused(display.window.has_focus());
        Ok(Self {
            input: input::Input::default(),
            tabs: tabs::Tabs::new(view),
            keys: Default::default(),
            servo,
            rendering_context,
            display,
            drawable,
            delegate,
            probe: std::env::args_os()
                .any(|arg| arg == "--lifecycle-test")
                .then(lifecycle::Probe::default),
            private,
            smoke: std::env::args_os().any(|arg| arg == "--smoke-test"),
        })
    }

    fn change_scale(&mut self, scale: f64) {
        self.tabs
            .active()
            .set_hidpi_scale_factor(Scale::new(scale as f32));
        self.resize(self.display.window.inner_size());
    }

    fn resize(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        self.drawable = size.width > 0 && size.height > 0;
        if self.drawable {
            self.tabs.active().resize(size);
            self.display.window.request_redraw();
        }
    }
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        match self {
            Self::Initial(waker, options) => {
                *self = match AppState::open(
                    event_loop,
                    waker.clone(),
                    std::mem::take(options.as_mut()),
                ) {
                    Ok(state) => Self::Running(Box::new(state)),
                    Err(reason) => {
                        event_loop.exit();
                        Self::Failed(reason)
                    }
                };
            }
            Self::Running(state) => state.resize(state.display.window.inner_size()),
            Self::Failed(_) | Self::Closed => event_loop.exit(),
        }
    }

    fn exiting(&mut self, _: &winit::event_loop::ActiveEventLoop) {
        self.close();
    }

    fn user_event(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop, _event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
        }
    }

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Self::Running(state) = self {
            state.check_transition(event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Self::Running(state) = self else { return };
        state.servo.spin_event_loop();
        match &event {
            WindowEvent::ModifiersChanged(keys) => state.keys = keys.state(),
            WindowEvent::Focused(false) => state.keys = Default::default(),
            WindowEvent::KeyboardInput {
                event: key,
                is_synthetic: false,
                ..
            } if let Some(action) = tabs::shortcut(state.keys, &key.logical_key) => {
                if key.state.is_pressed() && !key.repeat && !state.tab_action(action) {
                    event_loop.exit();
                }
                return;
            }
            _ => {}
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested if state.drawable => {
                state.update_title();
                let view = state.tabs.active();
                view.paint();
                state.rendering_context.present();
                if (state.smoke || state.probe.is_some())
                    && state.display.frame_ready.get()
                    && view.load_status() == LoadStatus::Complete
                    && view.page_title().as_deref() == Some("Aether")
                {
                    if state.probe.is_some() {
                        state.presented(event_loop);
                    } else {
                        println!("AETHER_FRAME_OK");
                        event_loop.exit();
                    }
                }
            }
            WindowEvent::Resized(size) => state.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                state.change_scale(scale_factor);
            }
            WindowEvent::Occluded(false) => state.resize(state.display.window.inner_size()),
            event => state.input.handle(state.tabs.active(), event),
        }
    }
}

#[derive(Clone)]
struct Waker(winit::event_loop::EventLoopProxy<WakerEvent>);
#[derive(Debug)]
struct WakerEvent;

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
    }
}

impl embedder_traits::EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn embedder_traits::EventLoopWaker> {
        Box::new(Self(self.0.clone()))
    }

    fn wake(&self) {
        if let Err(error) = self.0.send_event(WakerEvent) {
            warn!(?error, "Failed to wake event loop");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::App;

    #[test]
    fn closing_without_views_is_idempotent_and_preserves_errors() {
        let mut closed = App::Closed;
        closed.close();
        assert!(matches!(closed, App::Closed));
        let mut failed = App::Failed("startup".into());
        failed.close();
        assert!(matches!(failed, App::Failed(reason) if reason == "startup"));
    }
}
