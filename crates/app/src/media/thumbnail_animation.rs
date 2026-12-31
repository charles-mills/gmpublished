use std::{sync::Arc, time::Duration};

use iced::widget::image;

use crate::media::thumbnail_demand::ReadyThumbnail;

pub const ANIMATION_TICK_INTERVAL: Duration = Duration::from_millis(16);

/// Clamp zero-delay frames so playback cannot spin, including non-GIF sources.
const NON_ZERO_FRAME_DELAY: Duration = Duration::from_millis(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayPolicy {
    OnHover,
}

impl PlayPolicy {
    pub(crate) const fn should_play(
        self,
        visible: bool,
        play_requested: bool,
        play_gifs_by_default: bool,
    ) -> bool {
        match self {
            Self::OnHover => visible && (play_requested || play_gifs_by_default),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playback {
    frames: Arc<[Frame]>,
    current_frame: usize,
    position: Duration,
}

impl Playback {
    pub(crate) fn from_frame_handles(
        frames: impl IntoIterator<Item = (image::Handle, Duration)>,
    ) -> Option<Self> {
        let mut end = Duration::ZERO;
        let frames: Arc<[Frame]> = frames
            .into_iter()
            .map(|(handle, delay)| {
                end = end.saturating_add(delay.max(NON_ZERO_FRAME_DELAY));
                Frame { handle, end }
            })
            .collect();
        (frames.len() > 1).then_some(Self {
            frames,
            current_frame: 0,
            position: Duration::ZERO,
        })
    }

    pub(crate) fn from_ready(ready: &ReadyThumbnail) -> Option<Self> {
        Some(ready.animation()?.playback.clone())
    }

    pub(crate) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self::from_frame_handles([
            (
                image::Handle::from_rgba(1, 1, vec![b'a', 0, 0, 255]),
                Duration::from_millis(30),
            ),
            (
                image::Handle::from_rgba(1, 1, vec![b'b', 0, 0, 255]),
                Duration::from_millis(90),
            ),
        ])
        .unwrap()
    }

    pub(crate) fn current_handle(&self) -> &image::Handle {
        &self.frames[self.current_frame].handle
    }

    pub(crate) fn remaining(&self) -> Duration {
        self.frames[self.current_frame].end - self.position
    }

    pub(crate) fn advance(&mut self, elapsed: Duration) -> bool {
        // Solve directly for the current frame, even after hours of suspension.
        let cycle = self.frames[self.frames.len() - 1].end.as_nanos();
        let phase = (self.position.as_nanos() + elapsed.as_nanos()) % cycle;
        self.position = Duration::new(
            (phase / 1_000_000_000) as u64,
            (phase % 1_000_000_000) as u32,
        );
        let previous = self.current_frame;
        self.current_frame = self
            .frames
            .partition_point(|frame| frame.end <= self.position);
        self.current_frame != previous
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Frame {
    handle: image::Handle,
    end: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_policy_respects_visibility_hover_and_user_default() {
        assert!(!PlayPolicy::OnHover.should_play(true, false, false));
        assert!(PlayPolicy::OnHover.should_play(true, true, false));
        assert!(PlayPolicy::OnHover.should_play(true, false, true));
        assert!(!PlayPolicy::OnHover.should_play(false, true, true));
    }

    #[test]
    fn cloned_players_share_frame_storage_but_keep_independent_clocks() {
        let first = Playback::for_test();
        let mut second = first.clone();
        assert!(Arc::ptr_eq(&first.frames, &second.frames));
        assert!(second.advance(Duration::from_secs(3600) + Duration::from_millis(35)));
        assert_eq!(second.remaining(), Duration::from_millis(85));
        assert_eq!(first.remaining(), Duration::from_millis(30));
        assert!(second.advance(Duration::from_millis(85)));
        assert_eq!(first, second);
    }

    #[test]
    fn playback_advances_by_frame_delay_and_loops() {
        let mut playback = Playback::for_test();
        let first = playback.current_handle().clone();

        assert!(!playback.advance(Duration::from_millis(29)));
        assert_eq!(playback.current_handle(), &first);
        assert!(playback.advance(Duration::from_millis(1)));
        assert_ne!(playback.current_handle(), &first);
        assert!(playback.advance(Duration::from_millis(90)));
        assert_eq!(playback.current_handle(), &first);
    }

    #[test]
    fn playback_can_be_built_from_cached_frame_handles() {
        let playback = Playback::from_frame_handles([
            (
                image::Handle::from_rgba(1, 1, vec![255, 0, 0, 255]),
                Duration::from_millis(0),
            ),
            (
                image::Handle::from_rgba(1, 1, vec![0, 255, 0, 255]),
                Duration::from_millis(30),
            ),
        ])
        .expect("two cached handles should produce playback");

        assert_eq!(playback.remaining(), NON_ZERO_FRAME_DELAY);
        assert_eq!(playback.frames.len(), 2);
    }
}
