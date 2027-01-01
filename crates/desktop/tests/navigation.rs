// SPDX-License-Identifier: MPL-2.0
//! Linux-only transport fixture. Never linked into the desktop or preview worker.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

#[path = "../src/offline.rs"]
mod offline;

use servo::{
    LoadStatus, Servo, ServoBuilder, SoftwareRenderingContext, WebResourceLoad, WebView,
    WebViewBuilder, WebViewDelegate,
};
use std::cell::Cell;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};
use url::Url;
use winit::dpi::PhysicalSize;

struct Fixture {
    http: Url,
    tls: Url,
    policy: Rc<offline::Offline>,
    denied: Cell<bool>,
    hops: Cell<u8>,
}

impl WebViewDelegate for Fixture {
    fn notify_page_title_changed(&self, view: WebView, title: Option<String>) {
        self.policy.notify_page_title_changed(view, title);
    }

    fn notify_load_status_changed(&self, view: WebView, status: LoadStatus) {
        self.policy.notify_load_status_changed(view, status);
    }

    fn request_permission(&self, view: WebView, request: servo::PermissionRequest) {
        self.policy.request_permission(view, request);
    }

    fn request_create_new(&self, view: WebView, request: servo::CreateNewWebViewRequest) {
        self.policy.request_create_new(view, request);
    }

    fn request_navigation(&self, view: WebView, request: servo::NavigationRequest) {
        self.policy.request_navigation(view, request);
    }

    fn load_web_resource(&self, view: WebView, load: WebResourceLoad) {
        let request = load.request();
        let url = request.url.as_url();
        // Servo 0.9 repeats the original URL on each redirect. Only the
        // disposable server's fixed two-hop chain may proceed in this test.
        // The shipping delegate rejects every redirect, including /blocked.
        let allowed = match url.path() {
            "/start"
                if request.is_redirect
                    && url == &self.http.join("start").unwrap()
                    && self.hops.get() < 2 =>
            {
                self.hops.set(self.hops.get() + 1);
                true
            }
            "/start" | "/blocked" | "/failure" => {
                !request.is_redirect && *url == self.http.join(url.path()).unwrap()
            }
            "/tls" => !request.is_redirect && url == &self.tls,
            _ => false,
        };
        if allowed && request.is_for_main_frame && request.method.as_str() == "GET" {
            return;
        }
        if url == &self.http.join("/blocked").unwrap() && request.is_redirect {
            self.denied.set(true);
        }
        self.policy.load_web_resource(view, load);
    }
}

fn wait(servo: &Servo, label: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "timeout: {label}"
        );
        servo.spin_event_loop();
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("Verified {label}");
}

#[test]
fn local_navigation() {
    let mut server = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/navigation_server.py"
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(server.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let mut ports = line.split_whitespace().map(|s| s.parse::<u16>().unwrap());
    let http = Url::parse(&format!("http://127.0.0.1:{}/", ports.next().unwrap())).unwrap();
    let tls = Url::parse(&format!("https://127.0.0.1:{}/tls", ports.next().unwrap())).unwrap();
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let profile = tempfile::tempdir().unwrap();
    let mut options = offline::options();
    options.config_dir = Some(profile.path().to_owned());
    assert!(options.temporary_storage && !options.ignore_certificate_errors);
    let prefs = servo::Preferences {
        dom_notification_enabled: true,
        ..Default::default()
    };
    let servo = ServoBuilder::default()
        .opts(options)
        .preferences(prefs)
        .build();
    let changes = Rc::new(Cell::new(0));
    let sink = changes.clone();
    let policy = Rc::new(offline::Offline::new(move |_| sink.set(sink.get() + 1)));
    servo.set_delegate(policy.clone());
    let fixture = Rc::new(Fixture {
        http: http.clone(),
        tls: tls.clone(),
        policy: policy.clone(),
        denied: Cell::new(false),
        hops: Cell::new(0),
    });
    let open = |url: Url| {
        let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(480, 320)).unwrap());
        WebViewBuilder::new(&servo, context)
            .url(url)
            .clipboard_delegate(policy.clone())
            .delegate(fixture.clone())
            .build()
    };
    let foreground = open(aether_core::start_page());
    policy.select(Some(foreground.id()));
    wait(&servo, "foreground ready", || {
        foreground.load_status() == LoadStatus::Complete
            && foreground.page_title().as_deref() == Some("Aether")
    });
    assert!(changes.get() > 0);
    changes.set(0);
    let page = open(http.join("start").unwrap());
    page.hide();
    page.set_focused(false);
    let finish = http.join("finish").unwrap();
    wait(&servo, "chain and final URL", || {
        page.load_status() == LoadStatus::Complete
            && page.page_title().as_deref() == Some("Local destination")
            && page.url().as_ref() == Some(&finish)
    });
    assert_eq!(fixture.hops.get(), 2);
    assert_eq!(
        changes.get(),
        0,
        "background redirect updated the active UI"
    );
    assert_eq!(foreground.page_title().as_deref(), Some("Aether"));
    assert_eq!(foreground.url(), Some(aether_core::start_page()));
    assert!(!foreground.can_go_back() && !foreground.can_go_forward());
    println!("Verified background redirect isolation");
    page.evaluate_javascript(
        r#"
        const child = document.createElement("iframe");
        document.body.append(child);
        const nested = child.contentWindow;
        nested.open("about:blank");
        nested.Notification.requestPermission().then(result => document.title = result);
    "#,
        |_| {},
    );
    wait(&servo, "nested popup rejected", || policy.popups.get() == 1);
    wait(&servo, "background permission denied", || {
        page.page_title().as_deref() == Some("denied")
    });
    assert_eq!(policy.permissions.get(), 1);
    assert_eq!(policy.notice(), None);
    assert_eq!(changes.get(), 0);
    policy.select(Some(page.id()));
    page.evaluate_javascript("window.open('about:blank');", |_| {});
    wait(&servo, "active pop-up notice", || {
        policy.notice() == Some(offline::Blocked::Popup)
    });
    assert!(changes.get() > 0);
    policy.select(Some(foreground.id()));
    assert_eq!(policy.notice(), None);
    let _blocked = open(http.join("blocked").unwrap());
    wait(&servo, "blocked redirect", || fixture.denied.get());
    let failed = open(http.join("failure").unwrap());
    wait(&servo, "network failure", || {
        failed.page_title().as_deref() == Some("Error loading page")
    });
    for attempt in ["invalid certificate", "same HTTPS retry"] {
        let error = open(tls.clone());
        wait(&servo, attempt, || {
            error.page_title().as_deref() == Some("Certificate error")
                && error.load_status() == LoadStatus::Complete
        });
        assert_eq!(error.url().as_ref(), Some(&tls));
        // Check the exception route with an empty body, never a certificate.
        policy.blocked.borrow_mut().clear();
        error.evaluate_javascript(
            "const probe = new XMLHttpRequest(); probe.open('POST','chrome:allowcert'); probe.send('');",
            |_| {},
        );
        wait(&servo, "certificate exception request intercepted", || {
            policy
                .blocked
                .borrow()
                .iter()
                .any(|scheme| scheme == "chrome")
        });
    }
    server.stdin.take().unwrap().write_all(b"verify\n").unwrap();
    assert!(server.wait().unwrap().success());
}
