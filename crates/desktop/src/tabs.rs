// SPDX-License-Identifier: MPL-2.0
use super::AppState;
use euclid::Scale;
use servo::{LoadStatus, WebView, WebViewBuilder};
use winit::event::WindowEvent;
use winit::keyboard::{Key, ModifiersState, NamedKey};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Create,
    Close,
    Next,
    Previous,
    Select(usize),
    Back,
    Forward,
}

pub fn shortcut(mods: ModifiersState, key: &Key) -> Option<Action> {
    use Action::*;
    let primary = if cfg!(target_os = "macos") {
        ModifiersState::SUPER
    } else {
        ModifiersState::CONTROL
    };
    if key == &Key::Named(NamedKey::Tab) {
        if mods == ModifiersState::CONTROL {
            return Some(Next);
        }
        if mods == (ModifiersState::CONTROL | ModifiersState::SHIFT) {
            return Some(Previous);
        }
    }
    if mods == ModifiersState::ALT && !cfg!(target_os = "macos") {
        return match key {
            Key::Named(NamedKey::ArrowLeft) => Some(Back),
            Key::Named(NamedKey::ArrowRight) => Some(Forward),
            _ => None,
        };
    }
    let Key::Character(text) = key else {
        return None;
    };
    if mods != primary {
        return None;
    }
    match text.as_str() {
        "t" | "T" => Some(Create),
        "w" | "W" => Some(Close),
        "[" if cfg!(target_os = "macos") => Some(Back),
        "]" if cfg!(target_os = "macos") => Some(Forward),
        n if matches!(n.as_bytes(), [b'1'..=b'9']) => {
            Some(Select(usize::from(n.as_bytes()[0] - b'1')))
        }
        _ => None,
    }
}

pub struct Tabs {
    views: Vec<WebView>,
    selected: usize,
}

impl Tabs {
    pub fn new(view: WebView) -> Self {
        Self {
            views: vec![view],
            selected: 0,
        }
    }
    pub fn active(&self) -> &WebView {
        &self.views[self.selected]
    }
    pub fn len(&self) -> usize {
        self.views.len()
    }
}

impl AppState {
    pub fn update_title(&self) {
        let view = self.tabs.active();
        let address = match view.url() {
            Some(url) if aether_core::allows_navigation(&url) => "aether://welcome",
            _ => "Offline",
        };
        let title = match self.delegate.upgrade().and_then(|policy| policy.notice()) {
            Some(crate::offline::Blocked::Permission) => {
                "Aether · Permission denied · Requesting origin unavailable".to_owned()
            }
            Some(crate::offline::Blocked::Network) => {
                "Aether · Network request blocked · Offline mode".to_owned()
            }
            Some(crate::offline::Blocked::Popup) => "Aether · Pop-up blocked".to_owned(),
            None => view.page_title().unwrap_or_else(|| "Aether".into()),
        };
        let status = if matches!(
            view.load_status(),
            LoadStatus::Started | LoadStatus::HeadParsed
        ) {
            "Loading · "
        } else {
            ""
        };
        let mode = if self.private { "Private · " } else { "" };
        let caption = format!(
            "{mode}{status}{title} · {address} · Tab {} of {}",
            self.tabs.selected + 1,
            self.tabs.len()
        );
        if self.display.window.title() != caption {
            self.display.window.set_title(&caption);
        }
    }

    // Return false to exit the event loop. The last view stays owned until App::close.
    pub fn tab_action(&mut self, action: Action) -> bool {
        use Action::*;
        let active = self.tabs.active();
        let current = self.tabs.selected;
        let count = self.tabs.len();
        let index = match action {
            Back | Forward => {
                if action == Back && active.can_go_back() {
                    active.go_back(1);
                }
                if action == Forward && active.can_go_forward() {
                    active.go_forward(1);
                }
                return true;
            }
            Create => count,
            Close if count == 1 => return false,
            Close => current.min(count - 2),
            Next => (current + 1) % count,
            Previous => (current + count - 1) % count,
            Select(8) => count - 1,
            Select(n) if n < count => n,
            Select(_) => return true,
        };
        if index == current && action != Close {
            return true;
        }
        let window = &self.display.window;
        self.input.handle(active, WindowEvent::Focused(false));
        active.hide();
        window.set_ime_allowed(false);
        let policy = self
            .delegate
            .upgrade()
            .expect("Servo owns the offline delegate");
        match action {
            Create => {
                let view = WebViewBuilder::new(&self.servo, self.rendering_context.clone())
                    .url(aether_core::start_page())
                    .hidpi_scale_factor(Scale::new(window.scale_factor() as f32))
                    .clipboard_delegate(policy.clone())
                    .delegate(policy.clone())
                    .build();
                self.tabs.views.push(view);
            }
            Close => {
                self.tabs.views.remove(current);
            }
            _ => {}
        }
        self.tabs.selected = index;
        let view = self.tabs.active();
        policy.select(Some(view.id()));
        view.set_hidpi_scale_factor(Scale::new(window.scale_factor() as f32));
        view.set_focused(window.has_focus());
        view.show();
        self.display.frame_ready.set(false);
        window.request_redraw();
        self.update_title();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_shortcuts_are_exact() {
        let primary = if cfg!(target_os = "macos") {
            ModifiersState::SUPER
        } else {
            ModifiersState::CONTROL
        };
        let t = Key::Character("t".into());
        assert_eq!(shortcut(primary, &t), Some(Action::Create));
        assert_eq!(shortcut(primary | ModifiersState::ALT, &t), None);
        assert_eq!(
            shortcut(
                ModifiersState::CONTROL | ModifiersState::SHIFT,
                &Key::Named(NamedKey::Tab)
            ),
            Some(Action::Previous)
        );
    }
}
