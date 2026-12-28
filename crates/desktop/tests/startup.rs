// SPDX-License-Identifier: MPL-2.0
#![cfg(target_os = "linux")]

use std::process::Command;

#[test]
fn missing_display_exits_with_a_diagnostic() {
    let output = Command::new(env!("CARGO_BIN_EXE_aether"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .expect("run the desktop executable");
    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(message.contains("Check the display session"), "{message}");
    assert!(!message.contains("panicked"), "{message}");
}
