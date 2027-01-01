// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn lock_version_and_scope() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("Aether");
    let open = |name| Profile::open(&base, name);
    for name in ["", "../a", "A", "a/b", "."] {
        assert!(open(name).is_err());
    }
    let profile = open("one").unwrap();
    assert!(open("one").is_err());
    assert!(open("two").is_ok());
    for target in [
        "",
        "../",
        "file:///tmp",
        "https://example.org/path",
        "https://user@example.org",
    ] {
        assert!(profile.clear(target).is_err());
    }
    drop(profile);
    let version = base.join("profile-one/version");
    for value in ["corrupt", "2"] {
        fs::write(&version, value).unwrap();
        assert!(open("one").is_err());
        assert_eq!(fs::read_to_string(&version).unwrap(), value);
    }
    fs::remove_file(version).unwrap();
    assert!(open("one").is_err());
}

#[cfg(target_os = "linux")]
mod restart {
    use super::*;
    use crate::offline;
    use embedder_traits::WebResourceResponse;
    use servo::{
        ServoBuilder, SoftwareRenderingContext, WebResourceLoad, WebView, WebViewBuilder,
        WebViewDelegate,
    };
    use std::process::Command;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    const FIRST: &str = "https://example.test";
    const SECOND: &str = "https://example.test:8443";

    struct Fixture(url::Url);
    impl WebViewDelegate for Fixture {
        fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
            let url = load.request().url.as_url().clone();
            let mut response = load.intercept(WebResourceResponse::new(url.clone()));
            if url == self.0 {
                response.send_body_data(b"<!doctype html><title>ready</title>".to_vec());
                response.finish();
            } else {
                response.cancel();
            }
        }
    }

    #[test]
    #[ignore = "invoked in fresh processes by profiles_survive_restart_and_clear"]
    fn records() {
        let base = env::var_os("AETHER_TEST_ROOT").unwrap();
        let origin = env::var("AETHER_TEST_ORIGIN").unwrap();
        let profile =
            Profile::open(Path::new(&base), &env::var("AETHER_TEST_NAME").unwrap()).unwrap();
        let mut options = offline::options();
        profile.configure(&mut options, Some(&origin)).unwrap();
        rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .unwrap();
        let servo = ServoBuilder::default().opts(options).build();
        servo.set_delegate(Rc::new(offline::Offline::new(|_| {})));
        let context = Rc::new(
            SoftwareRenderingContext::new(winit::dpi::PhysicalSize::new(480, 320)).unwrap(),
        );
        let url = url::Url::parse(&origin).unwrap();
        let view = WebViewBuilder::new(&servo, context)
            .url(url.clone())
            .delegate(Rc::new(Fixture(url)))
            .build();
        let wait = |expected: &str| {
            let start = Instant::now();
            while view.page_title().as_deref() != Some(expected) {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "wanted {expected}, got {:?}",
                    view.page_title()
                );
                servo.spin_event_loop();
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait("ready");
        let check = "document.title = document.cookie + '|' + localStorage.getItem('id')";
        view.evaluate_javascript(check, |_| {});
        wait(&env::var("AETHER_TEST_BEFORE").unwrap());
        if let Ok(value) = env::var("AETHER_TEST_SET") {
            assert!(matches!(value.as_str(), "a" | "b" | "c"));
            view.evaluate_javascript(format!("document.cookie='id={value}; Max-Age=3600; Path=/'; localStorage.setItem('id','{value}'); {check}"), |_| {});
            wait(&format!("id={value}|{value}"));
        }
        fs::write(Path::new(&base).join("checked"), b"ok").unwrap();
    }

    #[test]
    fn profiles_survive_restart_and_clear() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("Aether");
        let run = |name: &str, origin: &str, before: &str, write: Option<&str>| {
            let mut child = Command::new(env::current_exe().unwrap());
            child
                .args([
                    "--ignored",
                    "--exact",
                    "profile::tests::restart::records",
                    "--nocapture",
                ])
                .env("AETHER_TEST_ROOT", &base)
                .env("AETHER_TEST_NAME", name)
                .env("AETHER_TEST_ORIGIN", origin)
                .env("AETHER_TEST_BEFORE", before)
                .env_remove("AETHER_TEST_SET");
            if let Some(value) = write {
                child.env("AETHER_TEST_SET", value);
            }
            assert!(
                child.status().unwrap().success(),
                "{name} {origin} {before}"
            );
            fs::remove_file(base.join("checked")).expect("child did not check records");
        };
        run("one", FIRST, "|null", Some("a"));
        run("two", FIRST, "|null", Some("b"));
        run("one", SECOND, "|null", Some("c"));
        run("one", FIRST, "id=a|a", None);
        Profile::open(&base, "one").unwrap().clear(FIRST).unwrap();
        run("one", FIRST, "|null", None);
        run("one", SECOND, "id=c|c", None);
        Profile::open(&base, "one").unwrap().clear("all").unwrap();
        run("one", SECOND, "|null", None);
        run("two", FIRST, "id=b|b", None);
    }
}
