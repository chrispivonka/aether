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
    use crate::{offline, private};
    use embedder_traits::WebResourceResponse;
    use servo::{
        ServoBuilder, SoftwareRenderingContext, WebResourceLoad, WebView, WebViewBuilder,
        WebViewDelegate,
    };
    use std::process::{Command, Stdio};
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
        let name = env::var("AETHER_TEST_NAME").unwrap();
        let mut options = offline::options();
        let (_profile, _lock) = if name == "private" {
            assert!(options.temporary_storage && options.config_dir.is_none());
            (None, Some(private::join_in(Path::new(&base)).unwrap()))
        } else {
            let profile = Profile::open(Path::new(&base), &name).unwrap();
            profile.configure(&mut options, Some(&origin)).unwrap();
            (Some(profile), None)
        };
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
            assert!(value.bytes().all(|b| b.is_ascii_alphanumeric()));
            view.evaluate_javascript(format!("document.cookie='id={value}; Max-Age=3600; Path=/'; localStorage.setItem('id','{value}'); {check}"), |_| {});
            wait(&format!("id={value}|{value}"));
        }
        fs::write(Path::new(&base).join("checked"), b"ok").unwrap();
        if name == "private" || name == "regular" {
            let mut signal = String::new();
            io::stdin().read_line(&mut signal).unwrap();
            if name == "regular" {
                view.evaluate_javascript(
                    format!("document.title='recheck'; {check}; document.title+='!'"),
                    |_| {},
                );
                wait("id=a|a!");
            }
        }
    }

    fn process(
        base: &Path,
        name: &str,
        origin: &str,
        before: &str,
        write: Option<&str>,
    ) -> Command {
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args([
                "--ignored",
                "--exact",
                "profile::tests::restart::records",
                "--nocapture",
            ])
            .env("AETHER_TEST_ROOT", base)
            .env("AETHER_TEST_NAME", name)
            .env("AETHER_TEST_ORIGIN", origin)
            .env("AETHER_TEST_BEFORE", before)
            .env_remove("AETHER_TEST_SET");
        if let Some(value) = write {
            child.env("AETHER_TEST_SET", value);
        }
        child
    }

    fn wait_ready(child: &mut std::process::Child, base: &Path) {
        let start = Instant::now();
        let ready = base.join("checked");
        while !ready.exists() {
            assert!(
                child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(25)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::remove_file(ready).unwrap();
    }

    fn scan(base: &Path, marker: &str) {
        // A live engine can remove a journal between readdir and open.
        // Require a complete pass, including after the persistent process exits.
        let start = Instant::now();
        while let Err(error) = scan_once(base, marker) {
            assert!(
                error.kind() == io::ErrorKind::NotFound && start.elapsed() < Duration::from_secs(5),
                "incomplete marker scan: {error}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn scan_once(base: &Path, marker: &str) -> io::Result<()> {
        for entry in base.read_dir()? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                scan_once(&entry.path(), marker)?;
            } else if kind.is_file() {
                let bytes = fs::read(entry.path())?;
                assert!(
                    !bytes.windows(marker.len()).any(|b| b == marker.as_bytes()),
                    "private marker persisted"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn private_windows_do_not_share_or_restore_records() {
        let disk = tempfile::tempdir().unwrap();
        let memory = tempfile::tempdir_in("/dev/shm").unwrap();
        let base = memory.path();
        let persistent = disk.path().join("Aether");
        let marker = format!(
            "private{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut normal = process(&persistent, "regular", FIRST, "|null", Some("a"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        wait_ready(&mut normal, &persistent);
        for crash in [true, false] {
            let (temp, lock) = private::session(base).unwrap();
            let mut command = process(base, "private", FIRST, "|null", Some(&marker));
            private::isolate(&mut command, temp.path());
            let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
            wait_ready(&mut child, base);
            assert!(normal.try_wait().unwrap().is_none());
            scan(disk.path(), &marker);
            scan(base, &marker);
            if crash {
                // Simulate a dead supervisor. A new launch must spare the live window.
                let orphan = temp.keep();
                drop(lock);
                drop(private::session(base).unwrap());
                assert!(orphan.exists());
                child.kill().unwrap();
                child.wait().unwrap();
                drop(private::session(base).unwrap());
                assert!(!orphan.exists());
            } else {
                assert!(child.wait().unwrap().success());
                temp.close().unwrap();
            }
            assert_eq!(base.read_dir().unwrap().count(), 0);
        }
        assert!(normal.wait().unwrap().success());
        scan(disk.path(), &marker);
        assert!(
            process(&persistent, "regular", FIRST, "id=a|a", None)
                .stdin(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
    }

    #[test]
    fn profiles_survive_restart_and_clear() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("Aether");
        let run = |name: &str, origin: &str, before: &str, write: Option<&str>| {
            let mut child = process(&base, name, origin, before, write);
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

#[cfg(target_os = "linux")]
mod privacy;

#[test]
fn privacy_exception_scope() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("Aether");
    let profile = Profile::open(&base, "one").unwrap();
    let top = "https://alpha.test";
    let third = "https://tracker.test";
    for invalid in [
        top,
        "http://tracker.test",
        "https://tracker.test/path",
        "https://tracker.test?key=private",
        "https://user@tracker.test",
    ] {
        assert!(profile.set_embed(top, invalid, true).is_err());
    }
    profile.set_embed(top, third, true).unwrap();
    assert!(
        !profile
            .embed_allowed(top, "https://tracker.test:444")
            .unwrap()
    );
    assert!(!profile.embed_allowed(third, top).unwrap());
    assert!(
        !Profile::open(&base, "two")
            .unwrap()
            .embed_allowed(top, third)
            .unwrap()
    );
    profile.clear(top).unwrap();
    assert!(!profile.embed_allowed(top, third).unwrap());
}
