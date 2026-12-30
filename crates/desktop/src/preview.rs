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

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(smoke: bool) -> Result<()> {
    // Reject bad input before opening a display or initializing any engine.
    let frame = Frame::read(std::io::stdin().lock())?;
    let mut app = Preview {
        frame,
        smoke,
        surface: None,
        failure: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.failure {
        return Err(error);
    }
    Ok(())
}

struct Preview {
    frame: Frame,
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
        let size = surface.window().inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        surface.resize(w, h)?;
        let mut buffer = surface.buffer_mut()?;
        self.frame.paint(&mut buffer, size.width as usize);
        buffer.present()?;
        if self.smoke {
            println!("AETHER_PREVIEW_PRESENTED");
            events.exit();
        }
        Ok(())
    }
}

impl ApplicationHandler for Preview {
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
        match event {
            WindowEvent::CloseRequested => events.exit(),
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
