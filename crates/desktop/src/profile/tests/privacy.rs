// SPDX-License-Identifier: MPL-2.0
//! Synthetic HTTPS responses only. Never delegate a request to the network.
use super::*;
use crate::offline;
use embedder_traits::WebResourceResponse;
use servo::{
    ServoBuilder, SoftwareRenderingContext, WebResourceLoad, WebView, WebViewBuilder,
    WebViewDelegate,
};
use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;

const A: &str = "https://alpha.test";
const B: &str = "https://beta.test";
const THIRD: &str = "https://tracker.test";

struct Fixture {
    top: url::Url,
    profile: Profile,
    requests: Cell<usize>,
    blocked: Cell<bool>,
}

impl WebViewDelegate for Fixture {
    fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
        let request = load.request();
        let url = request.url.as_url().clone();
        let get = request.method.as_str() == "GET" && !request.is_redirect;
        let mut response = WebResourceResponse::new(url.clone());
        response
            .headers
            .insert("content-type", "text/html".parse().unwrap());
        let mut stream = load.intercept(response);
        if get && url == self.top {
            stream.send_body_data(b"<!doctype html><title>ready</title><body>".to_vec());
        } else if get && url == self.top.join("/favicon.ico").unwrap() {
            stream.cancel();
            return;
        } else if get && url.as_str() == "https://tracker.test/embed" {
            self.requests.set(self.requests.get() + 1);
            if !self
                .profile
                .embed_allowed(&self.top.origin().ascii_serialization(), THIRD)
                .unwrap()
            {
                self.blocked.set(true);
                stream.cancel();
                return;
            }
            stream.send_body_data(
                br#"<!doctype html><script>
                const read = () => document.cookie + "|" + localStorage.getItem("id");
                const before = read();
                document.cookie = "id=seen; Max-Age=3600; Secure; SameSite=None";
                localStorage.setItem("id","seen");
                parent.postMessage(before + ">" + read(), "*");
            </script>"#
                    .to_vec(),
            );
        } else {
            stream.cancel();
            panic!("unexpected fixture request");
        }
        stream.finish();
    }
}

#[test]
#[ignore = "launched in a fresh engine for each site and policy"]
fn frame() {
    let top = env::var("AETHER_FIXTURE_SITE").unwrap();
    assert!(matches!(top.as_str(), A | B));
    let base = env::var_os("AETHER_FIXTURE_DIR").unwrap();
    let profile = Profile::open(Path::new(&base), "policy").unwrap();
    let mut options = offline::options();
    // Negative control: pin both sites to the same test-only configuration.
    let partition = if env::var_os("AETHER_SHARED_CONTROL").is_some() {
        A
    } else {
        &top
    };
    profile.configure(&mut options, Some(partition)).unwrap();
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let servo = ServoBuilder::default().opts(options).build();
    let guard = Rc::new(offline::Offline::new(|_| {}));
    servo.set_delegate(guard.clone());
    let fixture = Rc::new(Fixture {
        top: url::Url::parse(&top).unwrap(),
        profile,
        requests: Cell::new(0),
        blocked: Cell::new(false),
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(480, 320)).unwrap());
    let view = WebViewBuilder::new(&servo, context)
        .url(fixture.top.clone())
        .delegate(fixture.clone())
        .build();
    let wait = |ready: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "title {:?}, requests {}, denied {}, unowned {:?}",
                view.page_title(),
                fixture.requests.get(),
                fixture.blocked.get(),
                guard.blocked.borrow()
            );
            servo.spin_event_loop();
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&|| {
        view.page_title().as_deref() == Some("ready")
            && view.load_status() == servo::LoadStatus::Complete
    });
    assert_eq!(fixture.requests.get(), 0);
    view.evaluate_javascript(
        r#"
        window.onmessage = e => { if(e.origin === 'https://tracker.test') document.title=e.data; };
        const frame=document.createElement('iframe');
        frame.src='https://tracker.test/embed';
        document.body.append(frame);
    "#,
        |_| {},
    );
    let expected = env::var("AETHER_FIXTURE_RESULT").unwrap();
    wait(&|| fixture.blocked.get() || view.page_title().as_deref() != Some("ready"));
    assert_eq!(fixture.requests.get(), 1);
    assert_eq!(fixture.blocked.get(), expected == "blocked");
    if !fixture.blocked.get() {
        assert_eq!(view.page_title().unwrap(), expected);
    }
    assert!(guard.blocked.borrow().is_empty());
    fs::write(Path::new(&base).join("checked"), b"ok").unwrap();
}

#[test]
fn two_sites() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("Aether");
    let check = |top: &str, expected: &str, shared: bool| {
        let mut child = Command::new(env::current_exe().unwrap());
        child.env_remove("AETHER_SHARED_CONTROL");
        if shared {
            child.env("AETHER_SHARED_CONTROL", "1");
        }
        assert!(
            child
                .args([
                    "--ignored",
                    "--exact",
                    "profile::tests::privacy::frame",
                    "--nocapture"
                ])
                .env("AETHER_FIXTURE_SITE", top)
                .env("AETHER_FIXTURE_RESULT", expected)
                .env("AETHER_FIXTURE_DIR", &base)
                .status()
                .unwrap()
                .success()
        );
        fs::remove_file(base.join("checked")).unwrap();
    };
    let run = |top: &str, expected: &str| check(top, expected, false);
    let set = |top: &str, enable| {
        Profile::open(&base, "policy")
            .unwrap()
            .set_embed(top, THIRD, enable)
            .unwrap()
    };
    run(A, "blocked");
    set(A, true);
    run(A, "|null>id=seen|seen");
    run(B, "blocked");
    set(B, true);
    check(B, "id=seen|seen>id=seen|seen", true);
    run(B, "|null>id=seen|seen");
    run(A, "id=seen|seen>id=seen|seen");
    set(A, false);
    run(A, "blocked");
    run(B, "id=seen|seen>id=seen|seen");
}
