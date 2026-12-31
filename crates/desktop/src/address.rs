// SPDX-License-Identifier: MPL-2.0
//! One-shot host policy check. Never return input, start Servo or resolve a host.
use std::io::{self, Read};

fn classify(input: &str) -> &'static str {
    if input.len() > 8192 || input.chars().any(char::is_control) {
        return "invalid";
    }
    match input.trim() {
        "aether://newtab" => "newtab",
        "aether://welcome" if aether_core::allows_navigation(&aether_core::start_page()) => {
            "welcome"
        }
        _ if aether_core::web_address(input).is_some() => "offline",
        _ => "invalid",
    }
}

pub fn run() -> io::Result<()> {
    let mut input = String::new();
    io::stdin().take(8193).read_to_string(&mut input)?;
    println!("{}", classify(&input));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::classify;
    #[test]
    fn local_routes_are_exact_and_web_addresses_stay_offline() {
        assert_eq!(classify("aether://newtab"), "newtab");
        assert_eq!(classify(" aether://welcome "), "welcome");
        assert_eq!(classify("https://example.org/a"), "offline");
        for invalid in [
            "aether://welcome@evil",
            "aether://welcome\n",
            "file:///etc",
            "javascript:alert(1)",
            "https://user@example.org",
            "",
        ] {
            assert_eq!(classify(invalid), "invalid");
        }
        assert_eq!(classify(&"x".repeat(8193)), "invalid");
    }
}
