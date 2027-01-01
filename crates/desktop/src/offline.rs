// SPDX-License-Identifier: MPL-2.0
//! The bundled page needs no HTTP, auxiliary windows or privileged services.
use embedder_traits::{LoadStatus, WebResourceResponse};
use servo::{AllowOrDenyRequest, ServoDelegate, WebResourceLoad, WebView, WebViewDelegate};

pub fn options() -> servo::Opts {
    servo::Opts {
        temporary_storage: true,
        ignore_certificate_errors: false,
        ..Default::default()
    }
}

pub struct Offline {
    redraw: Box<dyn Fn(bool)>,
    pub ime: Option<Box<dyn Fn(bool)>>,
    active_view: std::cell::Cell<Option<servo::WebViewId>>,
    active_ime: std::cell::Cell<Option<servo::EmbedderControlId>>,
    #[cfg(test)]
    pub blocked: std::cell::RefCell<Vec<String>>,
    #[cfg(test)]
    pub popups: std::cell::Cell<usize>,
    #[cfg(test)]
    pub navigations: std::cell::Cell<usize>,
}

impl Offline {
    pub fn new(redraw: impl Fn(bool) + 'static) -> Self {
        Self {
            redraw: Box::new(redraw),
            ime: None,
            active_view: Default::default(),
            active_ime: Default::default(),
            #[cfg(test)]
            blocked: Default::default(),
            #[cfg(test)]
            popups: Default::default(),
            #[cfg(test)]
            navigations: Default::default(),
        }
    }

    pub fn select(&self, view: Option<servo::WebViewId>) {
        self.active_ime.set(None);
        self.active_view.set(view);
    }

    fn visible(&self, view: &WebView) -> bool {
        self.active_view.get().is_none_or(|id| id == view.id())
    }

    fn filter(&self, load: WebResourceLoad) {
        let url = load.request().url.as_url();
        // The bundled document never needs redirects, method changes or
        // privileged protocol requests (including certificate exceptions).
        if !load.request().is_redirect
            && load.request().method.as_str() == "GET"
            && aether_core::allows_navigation(url)
        {
            return;
        }
        #[cfg(test)]
        self.blocked.borrow_mut().push(url.scheme().to_owned());
        let response = WebResourceResponse::new(url.clone());
        load.intercept(response).cancel();
    }
}

impl ServoDelegate for Offline {
    fn request_devtools_connection(&self, request: AllowOrDenyRequest) {
        request.deny();
    }

    // Requests without a WebView have a different callback.
    fn load_web_resource(&self, load: WebResourceLoad) {
        self.filter(load);
    }
}

impl WebViewDelegate for Offline {
    fn show_embedder_control(&self, view: WebView, control: servo::EmbedderControl) {
        if !self.visible(&view) {
            return;
        }
        if let (Some(toggle), servo::EmbedderControl::InputMethod(method)) = (&self.ime, control) {
            self.active_ime.set(Some(method.id()));
            toggle(true);
        }
    }

    fn hide_embedder_control(&self, view: WebView, id: servo::EmbedderControlId) {
        if !self.visible(&view) {
            return;
        }
        if let Some(toggle) = &self.ime
            && self.active_ime.get() == Some(id)
        {
            self.active_ime.set(None);
            toggle(false);
        }
    }

    fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
        self.filter(load);
    }

    fn request_navigation(&self, _: WebView, request: servo::NavigationRequest) {
        if aether_core::allows_navigation(&request.url) {
            request.allow();
        } else {
            #[cfg(test)]
            self.navigations.set(self.navigations.get() + 1);
            request.deny();
        }
    }

    fn request_permission(&self, _: WebView, request: servo::PermissionRequest) {
        request.deny();
    }

    fn request_protocol_handler(
        &self,
        _: WebView,
        _: servo::protocol_handler::ProtocolHandlerRegistration,
        request: AllowOrDenyRequest,
    ) {
        request.deny();
    }

    fn request_create_new(&self, _: WebView, request: servo::CreateNewWebViewRequest) {
        // Servo rejects a popup when the request is dropped without creating a view.
        drop(request);
        #[cfg(test)]
        self.popups.set(self.popups.get() + 1);
    }

    fn notify_load_status_changed(&self, view: WebView, _: LoadStatus) {
        if !self.visible(&view) {
            return;
        }
        (self.redraw)(false);
    }

    fn notify_page_title_changed(&self, view: WebView, _: Option<String>) {
        if !self.visible(&view) {
            return;
        }
        (self.redraw)(false);
    }

    fn notify_new_frame_ready(&self, view: WebView) {
        if !self.visible(&view) {
            return;
        }
        (self.redraw)(true);
    }
}

// Override Servo's system clipboard delegate for every offline WebView.
// No clipboard content crosses the worker boundary, even for trusted input.
impl servo::ClipboardDelegate for Offline {
    fn get_text(&self, _: WebView, request: servo::StringRequest) {
        request.failure("Clipboard unavailable in offline mode".to_owned());
    }
    fn set_text(&self, _: WebView, _: String) {}
    fn clear(&self, _: WebView) {}
}
