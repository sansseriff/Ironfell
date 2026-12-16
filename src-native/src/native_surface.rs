//! Native GPU view below WKWebView. Tauri's root NSView includes the title bar;
//! the renderer must instead use the exact content rectangle the HTML measures.
use bevy::window::{RawHandleWrapper, WindowWrapper};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSColor, NSView, NSWindowOrderingMode};
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle};
use std::ptr::NonNull;

pub struct NativeSurface {
    view: Retained<NSView>,
    webview: Retained<NSView>,
    parent: Retained<NSView>,
    probe_frame: std::cell::Cell<Option<objc2_foundation::NSRect>>,
}
impl NativeSurface {
    /// Called only from Tauri's supported with_webview callback on the OS main thread.
    pub unsafe fn new(
        window: &tauri::WebviewWindow,
        webview: *mut std::ffi::c_void,
    ) -> Result<(Self, RawHandleWrapper), Box<dyn std::error::Error>> {
        let mtm = MainThreadMarker::new().ok_or("native surface requires OS main thread")?;
        let webview =
            unsafe { Retained::retain(webview.cast::<NSView>()) }.ok_or("missing WKWebView")?;
        let native_window = webview.window().ok_or("WKWebView has no window")?;
        // Only the webview overlay needs transparency. The OS window is fully
        // backed by the GPU/content background. Its title bar is Tauri's
        // overlay style (tauri.conf.json): no bar, the traffic lights drawn
        // over the app's own top row (src-ui/runtime/window_chrome.ts).
        native_window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        native_window.setOpaque(true);
        native_window.setAlphaValue(1.0);
        let parent = unsafe { webview.superview() }.ok_or("WKWebView has no parent")?;
        let view = NSView::initWithFrame(NSView::alloc(mtm), content_frame(&webview, &parent));
        // Both adapter selection and the final Bevy surface see this same
        // host-owned layer. Otherwise raw-window-metal creates helper sublayers
        // for each surface, including the temporary adapter-selection surface.
        let metal = objc2_quartz_core::CAMetalLayer::new();
        metal.setContentsScale(native_window.backingScaleFactor());
        // While the window is being resized, the view takes its new size
        // before the next frame is drawn at that size. Keep the last frame
        // pinned at the top left meanwhile, as the page's own layout is,
        // instead of stretching it to the new size.
        metal.setContentsGravity(unsafe { objc2_quartz_core::kCAGravityTopLeft });
        view.setLayer(Some(&metal));
        view.setWantsLayer(true);
        // Hidden until a page's engine session has drawn (Host::tick): pages
        // without a session (the scopes page) must never show a stale frame.
        view.setAlphaValue(0.0);
        // Resize with the window at once, as the webview does, rather than
        // on the next frame's `sync`.
        view.setAutoresizingMask(webview.autoresizingMask());
        parent.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, Some(&webview));
        let mut raw = RawHandleWrapper::new(&WindowWrapper::new(window.clone()))?;
        // The parent view retains this child for the Tauri window's lifetime;
        // RawHandleWrapper retains that window. Host also retains both views and
        // drains/drops the renderer before removing the GPU view on main thread.
        unsafe {
            raw.set_window_handle(RawWindowHandle::AppKit(AppKitWindowHandle::new(
                NonNull::from(&*view).cast(),
            )));
        }
        Ok((
            Self {
                view,
                webview,
                parent,
                probe_frame: std::cell::Cell::new(None),
            },
            raw,
        ))
    }
    pub fn view(&self) -> &NSView {
        &self.view
    }
    /// Show or hide the GPU view. The engine renders on demand and an idle
    /// frame keeps the last picture, so hiding is the only way to take a
    /// session's frame off screen. By alpha, not `setHidden`: the display link
    /// that drives every frame belongs to this view and stops firing while the
    /// view is hidden, so a hidden surface could never draw the frame that
    /// shows it again.
    pub fn set_shown(&self, shown: bool) {
        let alpha = if shown { 1.0 } else { 0.0 };
        if self.view.alphaValue() != alpha {
            self.view.setAlphaValue(alpha);
            println!("IRON_SURFACE_SHOWN {shown}");
        }
    }
    /// Diagnostic only: keep the native surface and its parent unchanged.
    pub fn probe_webview(&self, mode: &str) -> serde_json::Value {
        if mode != "overlay" { self.probe_frame.set(Some(self.view.frame())); }
        match mode {
            "hidden" => self.webview.setHidden(true),
            "detached" => self.webview.removeFromSuperview(),
            "overlay" => {},
            _ => unreachable!(),
        }
        serde_json::json!({"attached":unsafe {self.webview.superview()}.is_some(), "hidden":self.webview.isHidden(),
            "fixedNativeViewport":self.probe_frame.get().map(|r|[r.origin.x,r.origin.y,r.size.width,r.size.height])})
    }
    pub fn presentation(&self) -> serde_json::Value {
        let window = self.view.window().unwrap();
        let layer = self.view.layer().and_then(|root| {
            root.clone()
                .downcast::<objc2_quartz_core::CAMetalLayer>()
                .ok()
                .or_else(|| {
                    // Main-thread view hierarchy; we only read and retain the
                    // layer list while AppKit cannot mutate it concurrently.
                    unsafe { root.sublayers() }?
                        .iter()
                        .find_map(|l| l.downcast::<objc2_quartz_core::CAMetalLayer>().ok())
                })
        });
        serde_json::json!({
            "windowOpaque":window.isOpaque(), "windowAlpha":window.alphaValue(),
            "titlebarTransparent":window.titlebarAppearsTransparent(),
            "screenMaximumFps":window.screen().map(|s|s.maximumFramesPerSecond()),
            "metal":layer.map(|l|serde_json::json!({"displaySyncEnabled":l.displaySyncEnabled(),
                "maximumDrawableCount":l.maximumDrawableCount(),"presentsWithTransaction":l.presentsWithTransaction(),
                "contentsScale":l.contentsScale(),"drawableSize":[l.drawableSize().width,l.drawableSize().height]}))
        })
    }
    pub fn pointer(&self, point: objc2_foundation::NSPoint) -> (f32, f32) {
        let local = self.view.convertPoint_fromView(point, None);
        (
            local.x as f32,
            (self.view.bounds().size.height - local.y) as f32,
        )
    }
    pub fn sync(&self) -> (u32, u32) {
        if let (Some(layer), Some(window)) = (self.view.layer(), self.view.window()) {
            let scale = window.backingScaleFactor();
            if layer.contentsScale() != scale {
                layer.setContentsScale(scale);
            }
        }
        let frame = self.probe_frame.get().unwrap_or_else(||content_frame(&self.webview, &self.parent));
        if self.view.frame() != frame {
            println!("IRON_SURFACE_FRAME {:?} -> {:?}", self.view.frame(), frame);
            self.view.setFrame(frame);
        }
        let pixels = self.view.convertRectToBacking(self.view.bounds());
        (
            pixels.size.width.round().max(0.0) as u32,
            pixels.size.height.round().max(0.0) as u32,
        )
    }
}
impl Drop for NativeSurface {
    fn drop(&mut self) {
        self.view.removeFromSuperview();
    }
}

/// The rectangle the HTML viewport covers, in the sibling views' parent
/// coordinates. With the overlay title bar (tauri.conf.json: transparent, the
/// content under it) that is the whole webview: the page draws the window's
/// top row itself. Under an opaque title bar the webview's frame extends
/// beneath it while its HTML viewport excludes that obscured area, so it is
/// cut to AppKit's layout rectangle, the common content area.
fn content_frame(webview: &NSView, parent: &NSView) -> objc2_foundation::NSRect {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let web = webview.frame();
    let Some(window) = webview.window() else {
        return web;
    };
    if window.titlebarAppearsTransparent() {
        return web;
    }
    let layout = parent.convertRect_fromView(window.contentLayoutRect(), None);
    let x = web.origin.x.max(layout.origin.x);
    let y = web.origin.y.max(layout.origin.y);
    let right = (web.origin.x + web.size.width).min(layout.origin.x + layout.size.width);
    let top = (web.origin.y + web.size.height).min(layout.origin.y + layout.size.height);
    NSRect::new(
        NSPoint::new(x, y),
        NSSize::new((right - x).max(0.0), (top - y).max(0.0)),
    )
}
