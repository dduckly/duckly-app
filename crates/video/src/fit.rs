//! Frame sizes. Pure.

/// The size a frame is rendered at: the video's own size, scaled down to fit in `max`
/// with its shape kept. The width is a multiple of 16 pixels, so every row is a multiple
/// of 64 bytes, as mpv's software renderer prefers; mpv centres the picture in the few
/// pixels this takes away. Before mpv knows the video's size, `max` is used.
pub fn frame_size(video: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let max = (max.0.max(16), max.1.max(2));
    let (width, height) = if video.0 == 0 || video.1 == 0 {
        max
    } else {
        video
    };
    let scale = (f64::from(max.0) / f64::from(width))
        .min(f64::from(max.1) / f64::from(height))
        .min(1.0);
    let scaled = |side: u32| (f64::from(side) * scale).round() as u32;
    let width = scaled(width).max(16);
    let height = scaled(height).max(2);
    (width - width % 16, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_hd_video_keeps_its_size() {
        assert_eq!(frame_size((1920, 1080), (1920, 1080)), (1920, 1080));
    }

    #[test]
    fn a_4k_video_is_scaled_down_with_its_shape() {
        assert_eq!(frame_size((3840, 2160), (1920, 1080)), (1920, 1080));
        // A wide film: the height follows the width.
        assert_eq!(frame_size((3840, 1600), (1920, 1080)), (1920, 800));
    }

    #[test]
    fn small_videos_are_not_blown_up() {
        assert_eq!(frame_size((640, 360), (1920, 1080)), (640, 360));
    }

    #[test]
    fn the_width_is_a_multiple_of_sixteen() {
        let (width, height) = frame_size((1918, 1080), (1920, 1080));
        assert_eq!(width % 16, 0);
        assert_eq!((width, height), (1904, 1080));
    }

    #[test]
    fn an_unknown_size_uses_the_maximum() {
        assert_eq!(frame_size((0, 0), (1280, 720)), (1280, 720));
        assert_eq!(frame_size((0, 0), (0, 0)), (16, 2));
    }
}
