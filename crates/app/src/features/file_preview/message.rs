use std::time::Instant;

use iced::widget::pane_grid;

use super::state::OrbitPose;
use crate::generation::Generation;
use crate::media::preview_model::{PreviewData, PreviewLoadError, PreviewRequest};

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    OpenRequested(PreviewRequest),
    Loaded(Generation, Box<Result<PreviewData, PreviewLoadError>>),
    AnimationTick(Instant),
    AudioToggleRequested,
    AudioPlaybackStarted(Generation),
    AudioPlaybackPaused(Generation),
    AudioPlaybackEnded(Generation),
    AudioPositionUpdated(Generation, f32),
    SkinSelected(usize),
    BodygroupChoiceSelected { group: usize, choice: usize },
    PhyDebugToggled(bool),
    OrbitPoseChanged(OrbitPose),
    InspectorResized { split: pane_grid::Split, ratio: f32 },
    InspectorLayoutChanged(f32),
    InspectorReset(f32),
    BackRequested,
    ExpandToggled,
    CloseFinished,
    RelatedPreviewRequested(String),
    LoadAnywayRequested,
    ExtractRequested,
}
