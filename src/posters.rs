//! Poster images for the screens: a GPUI entity over [`ImageCache`]. Screens ask for the
//! posters they draw (so loading is lazy); the root fetches them through the engine,
//! decodes them off the UI thread with [`decode`] and hands the images back.
//!
//! Images are decoded here, at the size they are drawn, rather than by GPUI: GPUI would
//! keep a full-size copy of every image in its caches and its GPU atlas for as long as
//! the app runs. An image that leaves the cache is handed to the root through
//! [`Posters::take_retired`], which frees its place in the atlas.

use std::sync::Arc;

use duckly::model::Url;
use gpui::{Context, EventEmitter, RenderImage};
use image::imageops::{self, FilterType};

use crate::image_cache::{ImageCache, ImageKind, sniff};

/// Images kept decoded; the engine keeps its own byte cache as well. A poster drawn at
/// its size is under 1 MB, so this is about a home screen and the pages around it.
const CAPACITY: usize = 240;

/// Widest a portrait image (a poster) is kept: a card's width on a 2× screen.
const PORTRAIT_WIDTH: u32 = 360;

/// Widest a landscape image (a backdrop, an episode still) is kept: a full-width
/// backdrop on a large screen.
const LANDSCAPE_WIDTH: u32 = 1920;

/// New URLs to fetch.
#[derive(Debug, Clone)]
pub struct Wanted(pub Vec<Url>);

/// The posters entity.
pub struct Posters {
    cache: ImageCache<Url, Arc<RenderImage>>,
    /// Images that left the cache, for the root to remove from GPUI's atlas.
    retired: Vec<Arc<RenderImage>>,
}

impl EventEmitter<Wanted> for Posters {}

impl Default for Posters {
    fn default() -> Self {
        Self {
            cache: ImageCache::new(CAPACITY),
            retired: Vec::new(),
        }
    }
}

impl Posters {
    /// The image for `url`, once it has arrived.
    pub fn get(&self, url: &Url) -> Option<Arc<RenderImage>> {
        self.cache.get(url)
    }

    /// Screens call this with the posters they are about to draw. URLs never seen before
    /// are reported as `Wanted`; nothing is redrawn until images arrive.
    pub fn want(&mut self, urls: Vec<Url>, cx: &mut Context<Self>) {
        let new = self.cache.want(urls);
        self.retired.extend(self.cache.take_evicted());
        if !new.is_empty() {
            cx.emit(Wanted(new));
        }
    }

    /// The image for `url` arrived, decoded; `None` when it could not be fetched or read.
    pub fn arrived(&mut self, url: &Url, image: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let loaded = image.is_some();
        if self.cache.arrived(url, image) && loaded {
            cx.notify();
        }
    }

    /// Images that left the cache since the last call; the root frees them in GPUI's
    /// atlas (an image that was never drawn is simply dropped).
    pub fn take_retired(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.retired)
    }
}

/// Decodes image bytes from the engine and scales them down to the size they are drawn
/// at, in GPUI's pixel order (blue, green, red, alpha). `None` for unknown formats and
/// broken files. Slow for large images: call it off the UI thread.
pub fn decode(bytes: &[u8]) -> Option<RenderImage> {
    let format = match sniff(bytes)? {
        ImageKind::Png => image::ImageFormat::Png,
        ImageKind::Jpeg => image::ImageFormat::Jpeg,
        ImageKind::Webp => image::ImageFormat::WebP,
        ImageKind::Gif => image::ImageFormat::Gif,
        ImageKind::Bmp => image::ImageFormat::Bmp,
    };
    let mut pixels = image::load_from_memory_with_format(bytes, format)
        .ok()?
        .into_rgba8();
    let (width, height) = pixels.dimensions();
    let widest = if height > width {
        PORTRAIT_WIDTH
    } else {
        LANDSCAPE_WIDTH
    };
    if width > widest {
        let scaled = u64::from(height) * u64::from(widest) / u64::from(width);
        let scaled = u32::try_from(scaled).ok()?.max(1);
        pixels = imageops::resize(&pixels, widest, scaled, FilterType::Triangle);
    }
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(RenderImage::new(vec![image::Frame::new(pixels)]))
}
