// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

#[path = "../src/offline.rs"]
mod offline;

use servo::{ServoBuilder, SoftwareRenderingContext, WebViewBuilder};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;

fn main() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let mut args = std::env::args().skip(1);
    // Only this test executable can enter Servo child mode.
    let probe = match args.next().as_deref() {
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
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(90));
        eprintln!("Timed out waiting for Servo isolation checks or shutdown");
        std::process::exit(1);
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(480, 320)).unwrap());
    let servo = ServoBuilder::default().opts(options).build();
    let guard = Rc::new(offline::Offline::new(|_| {}));
    servo.set_delegate(guard.clone());
    let view = WebViewBuilder::new(&servo, context.clone())
        .url(aether_core::start_page())
        .delegate(guard.clone())
        .build();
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
    println!("Bundled page loaded");
    view.evaluate_javascript("window.open('about:blank');", |_| {});
    wait(&|| guard.popups.get() > 0);
    println!("Auxiliary view rejected");
    view.evaluate_javascript("location.href='https://127.0.0.1:49155/test';", |_| {});
    wait(&|| guard.navigations.get() > 0);
    assert_eq!(view.url(), Some(aether_core::start_page()));
    println!("Script navigation denied");
    // Test each resource independently. The page CSP and navigation gate
    // should not mask a regression in Servo's lower-level resource hook.
    for target in [
        "data:text/html,<title>Unexpected</title>".parse().unwrap(),
        url::Url::from_file_path(&canary).unwrap(),
        "http://127.0.0.1:49155/test".parse().unwrap(),
        "https://127.0.0.1:49155/test".parse().unwrap(),
    ] {
        let scheme = target.scheme().to_owned();
        guard.blocked.borrow_mut().clear();
        let _attempt = WebViewBuilder::new(&servo, context.clone())
            .url(target)
            .delegate(guard.clone())
            .build();
        wait(&|| guard.blocked.borrow().contains(&scheme));
        println!("{scheme} intercepted");
    }
}
