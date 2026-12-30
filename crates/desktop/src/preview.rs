// SPDX-License-Identifier: MPL-2.0
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::frame::{Frame, HEIGHT, WIDTH};
use crate::live::{Live, Reply};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(live: bool, smoke: bool) -> Result<()> {
    // Validate static frames before opening the window. Live frames arrive asynchronously.
    let frame = if live {
        None
    } else {
        Some(Frame::read(std::io::stdin().lock())?)
    };
    let event_loop = EventLoop::<Reply>::with_user_event().build()?;
    let mut app = Preview {
        live: live.then(|| Live::new(event_loop.create_proxy())),
        first: None,
        frame,
        smoke,
        surface: None,
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.failure {
        return Err(error);
    }
    Ok(())
}

struct Preview {
    live: Option<Live>,
    first: Option<(usize, usize)>,
    frame: Option<Frame>,
    smoke: bool,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    failure: Option<Box<dyn Error>>,
}

impl Preview {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let attrs = Window::default_attributes()
            .with_title("Aether · Offline preview")
            .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64));
        let window = Rc::new(events.create_window(attrs)?);
        let context = Context::new(window.clone())?;
        self.surface = Some(Surface::new(&context, window.clone())?);
        window.request_redraw();
        Ok(())
    }

    fn draw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        let Some(frame) = &self.frame else {
            return Ok(());
        };
        let size = surface.window().inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        surface.resize(w, h)?;
        let mut buffer = surface.buffer_mut()?;
        frame.paint(&mut buffer, size.width as usize);
        buffer.present()?;
        if self.smoke && self.live.is_some() {
            if let Some(first) = self.first {
                if frame.dimensions() != first {
                    self.smoke = false;
                    eprintln!("AETHER_LIVE_PRESENTED");
                    events.exit();
                }
            } else {
                self.first = Some(frame.dimensions());
                let _ = surface
                    .window()
                    .request_inner_size(LogicalSize::new(640., 400.));
            }
        } else if self.smoke {
            // A platform can deliver another redraw before exit takes effect.
            self.smoke = false;
            println!("AETHER_PREVIEW_PRESENTED");
            events.exit();
        }
        Ok(())
    }
}

impl ApplicationHandler<Reply> for Preview {
    fn user_event(&mut self, events: &ActiveEventLoop, reply: Reply) {
        let Some(live) = &mut self.live else { return };
        live.received();
        match reply {
            Ok(Some(frame)) => {
                self.frame = Some(frame);
                if let Some(surface) = &self.surface {
                    surface.window().request_redraw();
                }
            }
            Ok(None) if self.frame.is_some() => {}
            _ => {
                self.failure = Some("Live worker failed or returned invalid pixels".into());
                events.exit();
            }
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let (Some(live), Some(surface)) = (&mut self.live, &self.surface)
            && let Err(error) = live.tick(surface.window(), events)
        {
            self.failure = Some(error.into());
            events.exit();
        }
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.surface.is_none()
            && let Err(error) = self.open(events)
        {
            self.failure = Some(error);
            events.exit();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.surface = None;
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let (Some(live), Some(surface)) = (&mut self.live, &self.surface) {
            live.input(surface.window(), &event);
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key
                    == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) =>
            {
                events.exit()
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.draw(events) {
                    self.failure = Some(error);
                    events.exit();
                }
            }
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false) => {
                if let Some(surface) = &self.surface {
                    surface.window().request_redraw();
                }
            }
            _ => {}
        }
    }
}
