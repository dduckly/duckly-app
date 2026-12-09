//! Which poster images were asked for, which arrived and which failed. Pure and generic
//! over the image type, so it is tested without GPUI. The bytes come from the engine
//! (`fetch_image`), never from a URL loaded by the UI (spec section 6).

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

/// What is known about one image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot<T> {
    /// Asked for, not here yet.
    Loading,
    /// Here it is.
    Ready(T),
    /// It could not be loaded; the placeholder stays (no toast per poster, spec 6).
    Failed,
}

/// Image kinds the app can decode, found from the first bytes of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    Webp,
    /// GIF.
    Gif,
    /// BMP.
    Bmp,
}

/// The kind of an image from its magic bytes; `None` when it is none of the known kinds.
pub fn sniff(bytes: &[u8]) -> Option<ImageKind> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(ImageKind::Png),
        [0xFF, 0xD8, 0xFF, ..] => Some(ImageKind::Jpeg),
        [b'G', b'I', b'F', b'8', ..] => Some(ImageKind::Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageKind::Webp),
        [b'B', b'M', ..] => Some(ImageKind::Bmp),
        _ => None,
    }
}

/// Images by key, at most `capacity` of them; the oldest finished ones go first.
#[derive(Debug)]
pub struct ImageCache<K, T> {
    slots: HashMap<K, Slot<T>>,
    order: VecDeque<K>,
    capacity: usize,
    /// Images dropped to stay under capacity, until `take_evicted`: the caller frees
    /// what it keeps for them elsewhere (GPUI's decoded copy).
    evicted: Vec<T>,
}

impl<K: Clone + Eq + Hash, T: Clone> ImageCache<K, T> {
    /// An empty cache for at most `capacity` images.
    pub fn new(capacity: usize) -> Self {
        Self {
            slots: HashMap::new(),
            order: VecDeque::new(),
            capacity,
            evicted: Vec::new(),
        }
    }

    /// The images dropped since the last call.
    pub fn take_evicted(&mut self) -> Vec<T> {
        std::mem::take(&mut self.evicted)
    }

    /// The image, if it has arrived.
    pub fn get(&self, key: &K) -> Option<T> {
        match self.slots.get(key) {
            Some(Slot::Ready(image)) => Some(image.clone()),
            _ => None,
        }
    }

    /// Marks keys as wanted. Returns the ones never asked for before, in order: those
    /// must be fetched. Keys already loading, loaded or failed are not asked again.
    pub fn want(&mut self, keys: impl IntoIterator<Item = K>) -> Vec<K> {
        let mut new = Vec::new();
        for key in keys {
            if self.slots.contains_key(&key) {
                continue;
            }
            self.slots.insert(key.clone(), Slot::Loading);
            self.order.push_back(key.clone());
            new.push(key);
        }
        self.evict();
        new
    }

    /// An answer arrived: the image, or `None` when it failed. Ignored for keys that
    /// were evicted meanwhile.
    pub fn arrived(&mut self, key: &K, image: Option<T>) -> bool {
        match self.slots.get_mut(key) {
            Some(slot) => {
                *slot = image.map_or(Slot::Failed, Slot::Ready);
                true
            }
            None => false,
        }
    }

    /// Drops the oldest finished entries while over capacity. Loading ones stay, so an
    /// answer always has a place to land.
    fn evict(&mut self) {
        let mut checked = 0;
        while self.slots.len() > self.capacity && checked < self.order.len() {
            let Some(key) = self.order.pop_front() else {
                break;
            };
            if matches!(self.slots.get(&key), Some(Slot::Loading)) {
                self.order.push_back(key);
                checked += 1;
            } else if let Some(Slot::Ready(image)) = self.slots.remove(&key) {
                self.evicted.push(image);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl<K, T> ImageCache<K, T> {
        fn len(&self) -> usize {
            self.slots.len()
        }
    }

    #[test]
    fn known_kinds_are_found_from_their_first_bytes() {
        assert_eq!(sniff(&[0x89, b'P', b'N', b'G', 0x0D]), Some(ImageKind::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageKind::Jpeg));
        assert_eq!(sniff(b"GIF89a"), Some(ImageKind::Gif));
        assert_eq!(sniff(b"RIFF\x10\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
        assert_eq!(sniff(b"BM\0\0"), Some(ImageKind::Bmp));
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn each_key_is_asked_for_once() {
        let mut cache: ImageCache<&str, u8> = ImageCache::new(10);
        assert_eq!(cache.want(["a", "b", "a"]), vec!["a", "b"]);
        assert_eq!(cache.want(["a", "c"]), vec!["c"]);
        assert_eq!(cache.get(&"a"), None);
        assert!(cache.arrived(&"a", Some(7)));
        assert_eq!(cache.get(&"a"), Some(7));
        assert!(cache.arrived(&"b", None));
        assert!(cache.want(["b"]).is_empty());
        assert!(!cache.arrived(&"zzz", Some(1)));
    }

    #[test]
    fn the_oldest_finished_images_go_first_and_loading_ones_stay() {
        let mut cache: ImageCache<u32, u8> = ImageCache::new(3);
        cache.want([1, 2, 3]);
        cache.arrived(&2, Some(2));
        cache.arrived(&3, Some(3));
        cache.want([4]);
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get(&2), None);
        assert_eq!(cache.get(&3), Some(3));
        assert!(cache.arrived(&1, Some(1)));
        // The dropped image is handed back once, so its decoded copy can be freed.
        assert_eq!(cache.take_evicted(), vec![2]);
        assert!(cache.take_evicted().is_empty());
    }
}
