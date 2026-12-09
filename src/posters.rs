//! Poster images for the screens: a GPUI entity over [`ImageCache`]. Screens ask for the
//! posters they draw (so loading is lazy); the root fetches them through the engine and
//! hands the bytes back.

use std::sync::Arc;

use duckly::model::Url;
use gpui::{Context, EventEmitter, Image, ImageFormat, ImageSource};

use crate::image_cache::{ImageCache, ImageKind, sniff};

/// Posters kept in memory; the engine keeps its own byte cache as well. GPUI holds a
/// decoded copy of each (about 2 MB for a usual poster), so this is enough for a full
/// home screen and the pages around it, not for everything seen in a session.
const CAPACITY: usize = 240;

/// New URLs to fetch.
#[derive(Debug, Clone)]
pub struct Wanted(pub Vec<Url>);

/// The posters entity.
pub struct Posters {
    cache: ImageCache<Url, Arc<Image>>,
}

impl EventEmitter<Wanted> for Posters {}

impl Default for Posters {
    fn default() -> Self {
        Self {
            cache: ImageCache::new(CAPACITY),
        }
    }
}

impl Posters {
    /// The image for `url`, once it has arrived.
    pub fn get(&self, url: &Url) -> Option<Arc<Image>> {
        self.cache.get(url)
    }

    /// Screens call this with the posters they are about to draw. URLs never seen before
    /// are reported as `Wanted`; nothing is redrawn until images arrive.
    pub fn want(&mut self, urls: Vec<Url>, cx: &mut Context<Self>) {
        let new = self.cache.want(urls);
        // GPUI keeps a decoded copy of every image it drew; posters that left our cache
        // leave GPUI's too, or a long session would keep every poster ever seen.
        for image in self.cache.take_evicted() {
            ImageSource::from(image).remove_asset(cx);
        }
        if !new.is_empty() {
            cx.emit(Wanted(new));
        }
    }

    /// The engine answered for `url`. Unknown formats count as failed.
    pub fn arrived(&mut self, url: &Url, bytes: Result<Vec<u8>, String>, cx: &mut Context<Self>) {
        let image = bytes.ok().and_then(|bytes| {
            let format = match sniff(&bytes)? {
                ImageKind::Png => ImageFormat::Png,
                ImageKind::Jpeg => ImageFormat::Jpeg,
                ImageKind::Webp => ImageFormat::Webp,
                ImageKind::Gif => ImageFormat::Gif,
                ImageKind::Bmp => ImageFormat::Bmp,
            };
            Some(Arc::new(Image::from_bytes(format, bytes)))
        });
        let loaded = image.is_some();
        if self.cache.arrived(url, image) && loaded {
            cx.notify();
        }
    }
}
