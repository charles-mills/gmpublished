use std::sync::Arc;

use thiserror::Error;

use super::{
    ThumbnailCancellation,
    gif_preview::{AnimationBudget, LazyGifPreview, playback_frames},
    thumbnail::ThumbnailDecodeError,
    thumbnail_key::{ThumbnailKey, ThumbnailMode, normalize_url},
};

pub use super::gif_preview::GifPreviewFrame as PreparedAnimationFrame;
pub use super::thumbnail::{Thumbnail, ThumbnailMetadata};

pub type ThumbnailResult<T> = Result<T, ThumbnailError>;

#[derive(Clone, Debug)]
pub enum ThumbnailInput {
    Url { url: Arc<str> },
}

impl ThumbnailInput {
    #[must_use]
    pub fn from_url(url: impl Into<String>) -> Self {
        Self::Url {
            url: Arc::from(normalize_url(url.into())),
        }
    }

    #[must_use]
    #[cfg(test)]
    pub fn cache_key(&self, max_edge: u32) -> ThumbnailKey {
        match self {
            Self::Url { url } => {
                ThumbnailKey::for_normalized_url(url.clone(), max_edge, ThumbnailMode::Animated)
            }
        }
    }

    #[must_use]
    pub fn cache_key_with_mode(&self, max_edge: u32, mode: ThumbnailMode) -> ThumbnailKey {
        match self {
            Self::Url { url } => ThumbnailKey::for_normalized_url(url.clone(), max_edge, mode),
        }
    }

    #[must_use]
    pub fn source_url(&self) -> &str {
        match self {
            Self::Url { url } => url,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreparedThumbnail {
    thumbnail: Thumbnail,
    animation: Option<PreparedAnimation>,
}

impl PreparedThumbnail {
    #[cfg(test)]
    pub(crate) fn from_thumbnail(thumbnail: Thumbnail) -> Self {
        Self::prepare(
            thumbnail,
            ThumbnailMode::Animated,
            &ThumbnailCancellation::default(),
        )
    }

    pub(super) fn prepare(
        thumbnail: Thumbnail,
        mode: ThumbnailMode,
        cancellation: &ThumbnailCancellation,
    ) -> Self {
        let animation = match mode {
            ThumbnailMode::Static | ThumbnailMode::Poster => None,
            ThumbnailMode::GridPlayback | ThumbnailMode::Animated => {
                let budget = if mode == ThumbnailMode::GridPlayback {
                    AnimationBudget::GRID
                } else {
                    AnimationBudget::DETAIL
                };
                thumbnail
                    .animation()
                    .filter(|preview| preview.frame_count() > 1)
                    .and_then(|preview| prepare_animation_fail_open(preview, budget, cancellation))
            }
        };
        Self {
            thumbnail,
            animation,
        }
    }

    pub(crate) fn thumbnail(&self) -> &Thumbnail {
        &self.thumbnail
    }

    pub(crate) fn animation(&self) -> Option<&PreparedAnimation> {
        self.animation.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn byte_len(&self) -> usize {
        self.thumbnail.byte_len()
            + self
                .animation
                .as_ref()
                .map_or(0, PreparedAnimation::byte_len)
    }
}

#[derive(Clone, Debug)]
pub struct PreparedAnimation {
    frames: Vec<PreparedAnimationFrame>,
}

impl PreparedAnimation {
    pub(crate) fn from_encoded_gif(bytes: &[u8], max_edge: u32) -> ThumbnailResult<Self> {
        Self::decode(
            bytes,
            max_edge,
            AnimationBudget::DETAIL,
            &ThumbnailCancellation::default(),
        )
    }

    fn decode(
        bytes: &[u8],
        max_edge: u32,
        budget: AnimationBudget,
        cancellation: &ThumbnailCancellation,
    ) -> ThumbnailResult<Self> {
        let frames = playback_frames(bytes, max_edge, budget, cancellation)
            .map_err(ThumbnailDecodeError::GifDecode)?;
        Ok(Self { frames })
    }

    pub(crate) fn frames(&self) -> &[PreparedAnimationFrame] {
        &self.frames
    }

    #[cfg(test)]
    pub(crate) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    #[cfg(test)]
    fn byte_len(&self) -> usize {
        self.frames
            .iter()
            .map(PreparedAnimationFrame::byte_len)
            .sum()
    }
}

fn prepare_animation_fail_open(
    preview: &LazyGifPreview,
    budget: AnimationBudget,
    cancellation: &ThumbnailCancellation,
) -> Option<PreparedAnimation> {
    match PreparedAnimation::decode(
        preview.encoded_bytes(),
        preview.max_edge(),
        budget,
        cancellation,
    ) {
        Ok(_) if cancellation.is_cancelled() => None,
        Ok(animation) => Some(animation),
        Err(error) => {
            let frame = preview.first_frame();
            log::warn!(
                "animated thumbnail bake failed; keeping the static frame ({}x{}, {} frames, max edge {}): {error:?}",
                frame.width(),
                frame.height(),
                preview.frame_count(),
                preview.max_edge(),
            );
            None
        }
    }
}

#[derive(Debug, Error)]
pub enum ThumbnailError {
    #[error(transparent)]
    Decode(#[from] ThumbnailDecodeError),
    #[error("invalid thumbnail URL {url}")]
    InvalidUrl { url: String },
    #[error("unsupported thumbnail URL scheme for {url}")]
    UnsupportedUrlScheme { url: String },
    #[error("failed to fetch thumbnail URL {url}")]
    UrlFetch {
        url: String,
        #[source]
        source: ureq::Error,
    },
    #[error("failed to read thumbnail URL response {url}")]
    UrlRead {
        url: String,
        #[source]
        source: ureq::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn thumbnails_url_cache_keys_are_trimmed_and_distinct_from_other_sources() {
        let input = ThumbnailInput::from_url(" https://example.invalid/preview.jpg ");
        let url_key = input.cache_key(128);
        let direct_key = ThumbnailKey::for_url("https://example.invalid/preview.jpg", 128);
        let bytes_key = ThumbnailKey::for_bytes("https://example.invalid/preview.jpg", 128);

        assert_eq!(url_key, direct_key);
        assert_ne!(url_key, bytes_key);
        assert_ne!(
            url_key.disk_file_name(),
            ThumbnailKey::for_url("https://example.invalid/preview.jpg", 256).disk_file_name()
        );
    }

    #[test]
    fn prepared_thumbnail_bakes_animated_gif_frames() {
        let dir = crate::test_support::TestDir::new("gmpublished-prepared-thumbnail-gif");
        let gif = dir.gif("animated.gif", 8, 8);
        let thumbnail = crate::media::thumbnail_worker::ThumbnailDecoder::new()
            .decode_and_resize_file(gif, 64)
            .expect("animated GIF thumbnail should decode");

        let prepared = PreparedThumbnail::from_thumbnail(thumbnail);
        let animation = prepared
            .animation()
            .expect("multi-frame GIF should have prepared animation");

        assert_eq!(animation.frame_count(), 2);
        assert!(prepared.byte_len() > prepared.thumbnail().byte_len());
        assert!(animation.frames().iter().all(|frame| frame.width() == 8
            && frame.height() == 8
            && frame.delay() > Duration::ZERO
            && frame.rgba_bytes().len() == 8 * 8 * 4));
    }

    #[test]
    fn animation_bake_failure_degrades_to_static_thumbnail() {
        let preview = super::super::gif_preview::broken_multi_frame_gif_preview();
        let thumbnail =
            Thumbnail::from_gif_preview(preview, super::super::gif_preview::GIF_PREVIEW_MAX_EDGE);

        let prepared = PreparedThumbnail::from_thumbnail(thumbnail);

        assert!(prepared.animation().is_none());
        assert_eq!(prepared.thumbnail().rgba_bytes().len(), 2 * 2 * 4);
    }
}

#[derive(Clone, Debug)]
pub struct ThumbnailRequest {
    key: ThumbnailKey,
    input: ThumbnailInput,
    physical_max_edge: u32,
}

impl ThumbnailRequest {
    #[must_use]
    pub fn new(input: ThumbnailInput, physical_max_edge: u32, mode: ThumbnailMode) -> Self {
        Self {
            key: input.cache_key_with_mode(physical_max_edge, mode),
            input,
            physical_max_edge,
        }
    }

    #[must_use]
    pub const fn key(&self) -> &ThumbnailKey {
        &self.key
    }

    #[must_use]
    pub const fn input(&self) -> &ThumbnailInput {
        &self.input
    }

    #[must_use]
    pub const fn physical_max_edge(&self) -> u32 {
        self.physical_max_edge
    }
}
