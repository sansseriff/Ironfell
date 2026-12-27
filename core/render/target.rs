//! Textures freed when the last use of them is over. In a browser a texture
//! that is only dropped stays until JavaScript next collects its garbage,
//! which knows nothing of its size: gigabytes stood waiting behind a page that
//! needs a hundred megabytes.
use std::{cell::RefCell, sync::Arc};
use wgpu::{Texture, TextureFormat, TextureView, TextureViewDescriptor};

thread_local! {
    /// Dropped, perhaps after a draw that has not been submitted.
    static DONE: RefCell<Vec<Texture>> = const { RefCell::new(Vec::new()) };
}

/// A view of a texture that goes when the last of its views does.
#[derive(Clone, PartialEq)]
pub struct Target {
    view: TextureView,
    whole: Arc<Whole>,
}
#[derive(PartialEq)]
struct Whole(Texture);
impl Drop for Whole {
    fn drop(&mut self) {
        // As the thread ends, everything on the GPU goes with it.
        let _ = DONE.try_with(|done| done.borrow_mut().push(self.0.clone()));
    }
}
impl From<Texture> for Target {
    fn from(texture: Texture) -> Self {
        Self { view: texture.create_view(&Default::default()), whole: Arc::new(Whole(texture)) }
    }
}
impl Target {
    pub fn shared(&self) -> bool {
        Arc::strong_count(&self.whole) > 1
    }

    /// The same texture, read as another format.
    pub fn read_as(&self, format: TextureFormat) -> Self {
        let view = self.whole.0.create_view(&TextureViewDescriptor { format: Some(format), ..Default::default() });
        Self { view, whole: self.whole.clone() }
    }
}
impl std::ops::Deref for Target {
    type Target = TextureView;
    fn deref(&self) -> &TextureView {
        &self.view
    }
}

/// Frees what was dropped while a frame was drawn, when this goes: declare it
/// before the encoder, whose commands are then submitted or given up.
pub struct Sweep;
impl Drop for Sweep {
    fn drop(&mut self) {
        DONE.with(RefCell::take).iter().for_each(Texture::destroy);
    }
}
