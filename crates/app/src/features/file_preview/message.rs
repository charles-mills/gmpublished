use gmpublished_domain::math::Vec3;
use std::time::Instant;

use iced::widget::pane_grid;

use super::state::OrbitPose;
use crate::generation::Generation;
use crate::media::preview_model::{PreviewData, PreviewLoadError, PreviewRequest};
use gmpublished_domain::particles::ControlPointIndex;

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
    BodygroupChoiceSelected {
        group: usize,
        choice: usize,
    },
    PhyDebugToggled(bool),
    OrbitPoseChanged(OrbitPose),
    ParticleSystemSelected(usize),
    ParticlePlayToggled,
    ParticleRestartRequested,
    ParticleSpeedSelected(f32),
    ParticleControlPointChanged {
        index: ControlPointIndex,
        position: Vec3,
    },
    InspectorResized {
        split: pane_grid::Split,
        ratio: f32,
    },
    InspectorLayoutChanged(f32),
    InspectorReset(f32),
    BackRequested,
    ExpandToggled,
    CloseFinished,
    RelatedPreviewRequested(String),
    LoadAnywayRequested,
    ExtractRequested,
}
