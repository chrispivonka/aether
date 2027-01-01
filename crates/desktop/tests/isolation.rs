// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

#[path = "support/live_worker.rs"]
mod live_worker;
#[path = "../src/offline.rs"]
mod offline;
#[path = "../src/wire.rs"]
mod wire;

use servo::{ServoBuilder, SoftwareRenderingContext, WebViewBuilder};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;

// Exercise OS access from the same process that hosts the software WebView.
// The control must succeed before a denial can count as evidence.
fn check_boundary(restricted: bool, path: &str, port: u16) {
    use std::io::ErrorKind;
    use std::net::{Ipv4Addr, TcpStream};
    let read = std::fs::read(path);
    let write = std::fs::OpenOptions::new().write(true).open(path);
    let connect =
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2));
    if !restricted {
        assert_eq!(read.unwrap(), b"aether-test-only");
        write.unwrap();
        connect.unwrap();
        println!("CONTROL_OK");
        return;
    }
    for error in [read.unwrap_err(), write.unwrap_err()] {
        assert!(
            matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::PermissionDenied
            ),
            "{error}"
        );
    }
    let error = connect.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied, "{error}");
    #[cfg(target_os = "linux")]
    for name in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "XAUTHORITY",
    ] {
        assert!(std::env::var_os(name).is_none(), "inherited {name}");
    }
}

fn main() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let mut args = std::env::args().skip(1);
    // Only this test executable can enter Servo child mode.
    let mode = args.next();
    let probe = match mode.as_deref() {
        Some("--control" | "--restricted" | "--preview" | "--live") => {
            let restricted = mode.as_deref() != Some("--control");
            let path = args.next().expect("fixture path");
            let port = args.next().expect("fixture port").parse().unwrap();
            #[cfg(target_os = "linux")]
            if let Some(socket) = args.next() {
                // Connect only. Never authenticate, read clipboard data or send UI events.
                let result = std::os::unix::net::UnixStream::connect(socket);
                if restricted {
                    let error = result.unwrap_err();
                    assert_eq!(
                        error.kind(),
                        std::io::ErrorKind::PermissionDenied,
                        "{error}"
                    );
                    println!("X11_SOCKET_DENIED");
                } else {
                    drop(result.expect("control must reach the disposable X server"));
                    println!("X11_SOCKET_REACHABLE");
                }
            }
            check_boundary(restricted, &path, port);
            if !restricted {
                return;
            }
            if mode.as_deref() == Some("--restricted") {
                println!("BOUNDARY_OK");
            }
            false
        }
        Some("--content-process") => {
            return servo::run_content_process(args.next().expect("Servo IPC token"));
        }
        Some("--sandbox-probe") => true,
        _ => false,
    };
    let profile = tempfile::tempdir().unwrap();
    let canary = profile.path().join("private.html");
    std::fs::write(&canary, "<title>Private</title>").unwrap();
    let mut options = offline::options();
    options.config_dir = Some(profile.path().to_owned());
    assert!(!options.ignore_certificate_errors && options.temporary_storage);
    if probe {
        if !cfg!(all(
            target_arch = "x86_64",
            any(target_os = "linux", target_os = "macos")
        )) {
            panic!("Servo 0.9.0 content sandbox unsupported on this architecture");
        }
        options.multiprocess = true;
        options.sandbox = true;
    }
    // A failed child launch can leave the engine waiting on IPC during teardown.
    let live = mode.as_deref() == Some("--live");
    if !live {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(90));
            eprintln!("Timed out waiting for Servo isolation checks or shutdown");
            std::process::exit(1);
        });
    }
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(480, 320)).unwrap());
    let servo = ServoBuilder::default().opts(options).build();
    let dirty = Rc::new(std::cell::Cell::new(true));
    let signal = dirty.clone();
    let guard = Rc::new(offline::Offline::new(move |frame| {
        if frame {
            signal.set(true);
        }
    }));
    servo.set_delegate(guard.clone());
    let view = WebViewBuilder::new(&servo, context.clone())
        .url(aether_core::start_page())
        .clipboard_delegate(guard.clone())
        .delegate(guard.clone())
        .build();
    guard.select(Some(view.id()));
    let clipboard: Rc<dyn servo::ClipboardDelegate> = guard.clone();
    assert!(Rc::ptr_eq(&view.clipboard_delegate(), &clipboard));
    let wait = |condition: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !condition() {
            assert!(
                start.elapsed() < Duration::from_secs(12),
                "timed out, title {:?}, denied {:?}",
                view.page_title(),
                guard.blocked.borrow()
            );
            servo.spin_event_loop();
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&|| {
        view.page_title().as_deref() == Some("Aether")
            && view.load_status() == embedder_traits::LoadStatus::Complete
    });
    assert!(guard.blocked.borrow().is_empty());
    if live {
        if let Err(error) = live_worker::serve(&servo, &view, &dirty) {
            assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe, "{error}");
        }
        return;
    }
    if mode.as_deref() == Some("--preview") {
        use std::cell::RefCell;
        use std::io::Write;

        // A completed load can still have a blank first compositor frame.
        // Wait for Servo to finish rendering before sending any bytes.
        let result = Rc::new(RefCell::new(None));
        let target = result.clone();
        view.take_screenshot(None, move |frame| {
            *target.borrow_mut() = Some(frame);
        });
        wait(&|| {
            view.paint();
            result.borrow().is_some()
        });
        let image = result.borrow_mut().take().unwrap().expect("software frame");
        assert_eq!(image.dimensions(), (480, 320));
        assert_eq!(view.url(), Some(aether_core::start_page()));
        let mut output = std::io::stdout().lock();
        output.write_all(b"AETHER1\n").unwrap();
        output.write_all(image.as_raw()).unwrap();
        output.flush().unwrap();
        return;
    }
    println!("Bundled page loaded");
    view.evaluate_javascript("window.open('about:blank');", |_| {});
    wait(&|| guard.popups.get() > 0);
    println!("Auxiliary view rejected");
    view.evaluate_javascript("location.href='https://127.0.0.1:49155/test';", |_| {});
    wait(&|| guard.navigations.get() > 0);
    assert_eq!(view.url(), Some(aether_core::start_page()));
    println!("Script navigation denied");
    let before = guard.navigations.get();
    view.evaluate_javascript(
        "const anchor = document.createElement('a'); anchor.href='https://127.0.0.1:49155/click'; document.body.append(anchor); anchor.click();",
        |_| {},
    );
    wait(&|| guard.navigations.get() > before);
    assert_eq!(view.url(), Some(aether_core::start_page()));
    println!("Link navigation denied");
    // Test each resource independently. The page CSP and navigation gate
    // should not mask a regression in Servo's lower-level resource hook.
    for target in [
        "chrome:allowcert".parse().unwrap(),
        "data:text/html,<title>Unexpected</title>".parse().unwrap(),
        url::Url::from_file_path(&canary).unwrap(),
        "http://127.0.0.1:49155/test".parse().unwrap(),
        "https://127.0.0.1:49155/test".parse().unwrap(),
    ] {
        let scheme = target.scheme().to_owned();
        guard.blocked.borrow_mut().clear();
        let attempt = WebViewBuilder::new(&servo, context.clone())
            .url(target)
            .clipboard_delegate(guard.clone())
            .delegate(guard.clone())
            .build();
        guard.select(Some(attempt.id()));
        wait(&|| guard.blocked.borrow().contains(&scheme));
        if matches!(scheme.as_str(), "http" | "https") {
            assert_eq!(guard.notice(), Some(offline::Blocked::Network));
        }
        guard.select(Some(view.id()));
        assert_eq!(guard.notice(), None);
        println!("{scheme} intercepted");
    }
    println!("WEBVIEW_OK");
}
