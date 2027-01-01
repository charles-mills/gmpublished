use crate::generation::Generation;
use std::sync::Arc;

use iced::Task;

use super::{App, RootMessage, file_preview};
use crate::media::audio_playback::AudioPlayback;

impl App {
    fn ensure_audio_playback(&mut self) -> Option<&mut AudioPlayback> {
        if self.audio_playback.is_none() {
            match AudioPlayback::new() {
                Ok(playback) => self.audio_playback = Some(playback),
                Err(error) => {
                    log::debug!("audio output unavailable: {error}");
                    return None;
                }
            }
        }
        self.audio_playback.as_mut()
    }

    pub(super) fn file_preview_audio_play_task(
        &mut self,
        request_id: Generation,
        bytes: Arc<[u8]>,
        resume_at: f32,
    ) -> Task<RootMessage> {
        let Some(playback) = self.ensure_audio_playback() else {
            return Task::done(RootMessage::FilePreview(
                file_preview::Message::AudioPlaybackEnded(request_id),
            ));
        };

        match playback.play(bytes, resume_at) {
            Ok(()) => Task::done(RootMessage::FilePreview(
                file_preview::Message::AudioPlaybackStarted(request_id),
            )),
            Err(error) => {
                log::debug!("file preview audio playback failed: {error}");
                self.audio_playback = None;
                Task::done(RootMessage::FilePreview(
                    file_preview::Message::AudioPlaybackEnded(request_id),
                ))
            }
        }
    }

    pub(super) fn file_preview_audio_pause_task(
        &self,
        request_id: Generation,
    ) -> Task<RootMessage> {
        if let Some(playback) = self.audio_playback.as_ref() {
            playback.pause();
        }
        Task::done(RootMessage::FilePreview(
            file_preview::Message::AudioPlaybackPaused(request_id),
        ))
    }

    pub(super) fn file_preview_audio_stop_task(&mut self) -> Task<RootMessage> {
        self.audio_playback = None;
        Task::none()
    }

    pub(super) fn file_preview_audio_position_poll_task(
        &mut self,
        request_id: Generation,
    ) -> Task<RootMessage> {
        let Some(playback) = self.audio_playback.as_ref() else {
            return Task::done(RootMessage::FilePreview(
                file_preview::Message::AudioPlaybackEnded(request_id),
            ));
        };

        if playback.empty() {
            self.audio_playback = None;
            Task::done(RootMessage::FilePreview(
                file_preview::Message::AudioPlaybackEnded(request_id),
            ))
        } else {
            Task::done(RootMessage::FilePreview(
                file_preview::Message::AudioPositionUpdated(request_id, playback.position_secs()),
            ))
        }
    }
}
