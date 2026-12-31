use super::super::state::OrbitPose;
use std::sync::Arc;

use super::*;
use crate::bridge::{archive::PreviewArchiveSource, gma::PreviewArchive};
use crate::generation::Generation;
use crate::media::preview_model::{
    InfoReason, PreviewContent, PreviewData, RelatedPreviewKind, RelatedPreviewTarget,
};
use crate::test_support::GmaFixtureBuilder;

fn request() -> crate::media::preview_model::PreviewRequest {
    request_for("data/blob.bin")
}

fn request_for(entry_path: &str) -> crate::media::preview_model::PreviewRequest {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Fixture")
            .entry("data/blob.bin", vec![1, 2, 3])
            .build(),
    )
    .expect("fixture archive should load");

    crate::media::preview_model::PreviewRequest {
        request_id: Generation::from_raw(0),
        archive: PreviewArchiveSource::from_gma(Arc::new(archive)),
        entry_path: entry_path.to_owned(),
        display_name: entry_path
            .rsplit('/')
            .next()
            .unwrap_or(entry_path)
            .to_owned(),
        size_bytes: 3,
        crc32: 0x1234_5678,
        bypass_size_limits: false,
    }
}

fn model_request() -> crate::media::preview_model::PreviewRequest {
    request_for("models/test.mdl")
}

fn request_from_archive(
    archive: Arc<PreviewArchive>,
    entry_path: &str,
    size_bytes: u64,
    crc32: u32,
) -> crate::media::preview_model::PreviewRequest {
    crate::media::preview_model::PreviewRequest {
        request_id: Generation::from_raw(0),
        archive: PreviewArchiveSource::from_gma(archive),
        entry_path: entry_path.to_owned(),
        display_name: entry_path
            .rsplit('/')
            .next()
            .unwrap_or(entry_path)
            .to_owned(),
        size_bytes,
        crc32,
        bypass_size_limits: false,
    }
}

#[test]
fn open_requested_emits_load_effects_without_modal_stack_work() {
    let mut state = State::default();

    let effects = update(&mut state, Message::OpenRequested(request()));

    assert!(state.loading());
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::AudioStopRequested,
            Effect::LoadRequested(request)
        ] if request.request_id == Generation::from_raw(1)
    ));
}

#[test]
fn load_anyway_reloads_the_current_entry_without_size_gates() {
    let mut state = State::default();
    let _ = update(&mut state, Message::OpenRequested(request()));

    let effects = update(&mut state, Message::LoadAnywayRequested);

    assert!(state.loading());
    let load = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::LoadRequested(request) => Some(request),
            _ => None,
        })
        .expect("load anyway should re-request the entry");
    assert!(load.bypass_size_limits);
    assert_eq!(load.request_id, Generation::from_raw(2));

    let mut state = State::default();
    assert!(update(&mut state, Message::LoadAnywayRequested).is_empty());
}

#[test]
fn back_requested_asks_root_to_finish_preview_close() {
    let mut state = State::default();

    let effects = update(&mut state, Message::BackRequested);

    assert_eq!(effects, vec![Effect::ModalCloseRequested]);
}

#[test]
fn expand_toggled_updates_state() {
    let mut state = State::default();
    let _request = state.begin_open(request());

    assert!(update(&mut state, Message::ExpandToggled).is_empty());
    assert!(state.expanded());

    let effects = update(&mut state, Message::ExpandToggled);
    assert!(effects.is_empty());
    assert!(!state.expanded());
}

#[test]
fn related_preview_requested_opens_related_entry() {
    let archive = Arc::new(
        PreviewArchive::from_gma(
            GmaFixtureBuilder::new("Fixture")
                .entry("materials/test/thing.vmt", b"vmt".to_vec())
                .entry("materials/test/thing.vtf", b"vtf".to_vec())
                .build(),
        )
        .expect("fixture archive should load"),
    );
    let source = request_from_archive(
        Arc::clone(&archive),
        "materials/test/thing.vmt",
        3,
        0x1111_1111,
    );
    let mut state = State::default();
    let source = state.begin_open(source);
    let mut data = PreviewData::from_request(
        &source,
        PreviewContent::Info {
            reason: InfoReason::Binary,
        },
    );
    data.related_preview = Some(RelatedPreviewTarget {
        entry_path: "materials/test/thing.vtf".to_owned(),
        kind: RelatedPreviewKind::Texture,
    });
    assert!(state.apply_loaded(source.request_id, Ok(data)));

    let effects = update(
        &mut state,
        Message::RelatedPreviewRequested("materials/test/thing.vtf".to_owned()),
    );

    assert!(state.loading());
    assert_eq!(
        state.request().map(|request| request.entry_path.as_str()),
        Some("materials/test/thing.vtf")
    );
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::AudioStopRequested,
            Effect::LoadRequested(request)
        ] if request.request_id == Generation::from_raw(2)
            && request.entry_path == "materials/test/thing.vtf"
            && request.size_bytes == 3
    ));
}

#[test]
fn phy_debug_toggle_defaults_off_and_round_trips_without_effects() {
    let mut state = State::default();
    let _request = state.begin_open(model_request());

    assert!(!state.phy_debug_enabled());
    assert!(update(&mut state, Message::PhyDebugToggled(true)).is_empty());
    assert!(state.phy_debug_enabled());

    assert!(update(&mut state, Message::PhyDebugToggled(false)).is_empty());
    assert!(!state.phy_debug_enabled());
}

#[test]
fn pose_messages_update_state_without_effects() {
    let mut state = State::default();
    let orbit_pose = OrbitPose {
        yaw: 0.5,
        pitch: 0.25,
        distance: 3.0,
    };

    let _request = state.begin_open(model_request());
    assert!(update(&mut state, Message::OrbitPoseChanged(orbit_pose)).is_empty());
    assert_eq!(state.orbit_pose(), Some(orbit_pose));
}

#[test]
fn expanded_round_trip_preserves_viewer_poses() {
    let mut state = State::default();
    let orbit_pose = OrbitPose {
        yaw: 0.5,
        pitch: 0.25,
        distance: 3.0,
    };
    let _request = state.begin_open(model_request());
    state.set_orbit_pose(orbit_pose);
    assert!(update(&mut state, Message::ExpandToggled).is_empty());
    assert_eq!(state.orbit_pose(), Some(orbit_pose));
}

#[test]
fn extract_requested_emits_current_info_path() {
    let mut state = State::default();
    let request = state.begin_open(request());
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Info {
            reason: InfoReason::Binary,
        },
    );
    state.apply_loaded(request.request_id, Ok(data));

    let effects = update(&mut state, Message::ExtractRequested);

    assert_eq!(
        effects,
        vec![Effect::ExtractRequested {
            entry_path: "data/blob.bin".to_owned(),
        }]
    );
}

#[test]
fn audio_toggle_requests_play_then_pause_via_state_messages() {
    let mut state = State::default();
    let request = state.begin_open(request());
    let bytes: Arc<[u8]> = Arc::from(vec![1, 2, 3]);
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Audio {
            bytes: Arc::clone(&bytes),
            duration_secs: Some(4.0),
        },
    );
    state.apply_loaded(request.request_id, Ok(data));
    state.update_audio_position(request.request_id, 1.25);

    let effects = update(&mut state, Message::AudioToggleRequested);

    assert_eq!(
        effects,
        vec![Effect::AudioPlayRequested {
            request_id: request.request_id,
            bytes,
            resume_at: 1.25,
        }]
    );
    assert!(!state.audio_playing());

    assert!(
        update(
            &mut state,
            Message::AudioPlaybackStarted(request.request_id)
        )
        .is_empty()
    );
    assert!(state.audio_playing());

    let effects = update(&mut state, Message::AudioToggleRequested);

    assert_eq!(
        effects,
        vec![Effect::AudioPauseRequested(request.request_id)]
    );

    assert!(update(&mut state, Message::AudioPlaybackPaused(request.request_id)).is_empty());
    assert!(!state.audio_playing());
}

#[test]
fn animation_tick_polls_audio_position_only_while_playing() {
    let mut state = State::default();
    let request = state.begin_open(request());
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Audio {
            bytes: Arc::from(vec![1, 2, 3]),
            duration_secs: None,
        },
    );
    state.apply_loaded(request.request_id, Ok(data));
    let now = std::time::Instant::now();

    assert!(update(&mut state, Message::AnimationTick(now)).is_empty());

    assert!(
        update(
            &mut state,
            Message::AudioPlaybackStarted(request.request_id)
        )
        .is_empty()
    );
    assert_eq!(
        update(&mut state, Message::AnimationTick(now)),
        vec![Effect::AudioPositionPollRequested(request.request_id)]
    );
}

#[test]
fn stale_audio_callback_cannot_start_a_new_loading_preview() {
    let mut state = State::default();
    let first = state.begin_open(request_for("sound/first.wav"));
    let data = PreviewData::from_request(
        &first,
        PreviewContent::Audio {
            bytes: Arc::from(vec![1, 2, 3]),
            duration_secs: None,
        },
    );
    assert!(state.apply_loaded(first.request_id, Ok(data)));
    assert_eq!(
        update(&mut state, Message::AudioToggleRequested),
        vec![Effect::AudioPlayRequested {
            request_id: first.request_id,
            bytes: Arc::from(vec![1, 2, 3]),
            resume_at: 0.0,
        }]
    );

    let second = state.begin_open(request_for("sound/second.wav"));
    assert_ne!(first.request_id, second.request_id);
    assert!(update(&mut state, Message::AudioPlaybackStarted(first.request_id)).is_empty());

    assert!(!state.audio_playing());
}

#[test]
fn inspector_ratio_clamps_to_layout_and_survives_modal_close() {
    let mut state = State::default();
    state.set_inspector_ratio(0.2);

    assert!(update(&mut state, Message::InspectorLayoutChanged(1000.0)).is_empty());
    assert!((state.inspector_ratio() - 0.58).abs() < f32::EPSILON);

    let _effects = update(&mut state, Message::CloseFinished);
    assert!((state.inspector_ratio() - 0.58).abs() < f32::EPSILON);
}
