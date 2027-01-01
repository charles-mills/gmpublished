use std::sync::Arc;

use super::*;
use crate::bridge::{archive::PreviewArchiveSource, gma::PreviewArchive};
use crate::generation::Generation;
use crate::media::preview_model::{InfoReason, PreviewContent};
use crate::media::preview_model::{MaterialSlot, MeshData, ModelPreview, ModelStats, RenderScene};
use crate::test_support::GmaFixtureBuilder;
use gmpublished_domain::math::Vec3;

fn archive() -> Arc<PreviewArchiveSource> {
    PreviewArchiveSource::from_gma(Arc::new(
        PreviewArchive::from_gma(
            GmaFixtureBuilder::new("Fixture")
                .entry("lua/autorun/init.lua", b"print('ok')\n".to_vec())
                .build(),
        )
        .expect("fixture archive should load"),
    ))
}

fn request(path: &str) -> PreviewRequest {
    PreviewRequest {
        request_id: Generation::from_raw(0),
        archive: archive(),
        entry_path: path.to_owned(),
        display_name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        size_bytes: 12,
        crc32: 0xABCD_EF01,
        bypass_size_limits: false,
    }
}

fn info_data(request: &PreviewRequest) -> PreviewData {
    PreviewData::from_request(
        request,
        PreviewContent::Info {
            reason: InfoReason::Binary,
        },
    )
}

fn load_audio_state(state: &mut State, duration_secs: f32, position_secs: f32) {
    let request = state.begin_open(request("sound/music.wav"));
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Audio {
            bytes: Arc::from(Vec::new()),
            duration_secs: Some(duration_secs),
        },
    );
    assert!(state.apply_loaded(request.request_id, Ok(data)));
    state.start_audio(request.request_id);
    state.update_audio_position(request.request_id, position_secs);
}

fn empty_stats() -> ModelStats {
    ModelStats {
        bone_count: 0,
        sequence_count: 0,
        vertex_count: 0,
        triangle_count: 0,
        mesh_count: 0,
        material_count: 0,
        resolved_material_count: 0,
    }
}

fn render_scene(
    meshes: Vec<MeshData>,
    materials: Vec<MaterialSlot>,
    phy_debug_meshes: Vec<MeshData>,
    stats: ModelStats,
    bounds_min: Vec3,
    bounds_max: Vec3,
) -> Arc<RenderScene> {
    Arc::new(RenderScene {
        meshes,
        materials,
        phy_debug_meshes,
        stats,
        bounds_min,
        bounds_max,
    })
}

fn blank_scene() -> Arc<RenderScene> {
    render_scene(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        empty_stats(),
        Vec3::splat(0.0),
        Vec3::splat(0.0),
    )
}

#[test]
fn begin_open_marks_modal_loading_and_stamps_request_id() {
    let mut state = State::default();

    let request = state.begin_open(request("lua/autorun/init.lua"));

    assert!(state.is_open());
    assert!(state.loading());
    assert_eq!(request.request_id, Generation::from_raw(1));
    assert_eq!(state.request().unwrap().request_id, Generation::from_raw(1));
    assert!(state.current().is_none());
    assert!(!state.expanded());
}

#[test]
fn begin_open_resets_expanded_state() {
    let mut state = State::default();
    let _request = state.begin_open(request("lua/autorun/init.lua"));
    state.toggle_expanded();
    assert!(state.expanded());

    let _request = state.begin_open(request("materials/icon.vtf"));

    assert!(!state.expanded());
}

#[test]
fn begin_open_clears_audio_state() {
    let mut state = State::default();
    load_audio_state(&mut state, 30.0, 12.5);

    let _request = state.begin_open(request("sound/music.wav"));

    assert!(!state.audio_playing());
    assert_eq!(state.audio_position_secs(), 0.0);
    assert_eq!(state.audio_duration_secs(), None);
}

#[test]
fn begin_open_clears_viewer_poses() {
    let mut state = State::default();
    let _request = state.begin_open(request("models/other.mdl"));
    state.set_orbit_pose(OrbitPose {
        yaw: 0.5,
        pitch: 0.25,
        distance: 3.0,
    });

    let _request = state.begin_open(request("models/test/thing.mdl"));

    assert_eq!(state.orbit_pose(), None);
}

#[test]
fn apply_loaded_stores_current_preview() {
    let mut state = State::default();
    let request = state.begin_open(request("lua/autorun/init.lua"));
    let data = info_data(&request);

    assert!(state.apply_loaded(request.request_id, Ok(data.clone())));

    assert!(!state.loading());
    assert_eq!(state.current(), Some(&data));
    assert!(state.error().is_none());
}

#[test]
fn stale_loaded_result_is_ignored() {
    let mut state = State::default();
    let first = state.begin_open(request("lua/autorun/init.lua"));
    let _second = state.begin_open(request("materials/icon.vtf"));

    assert!(!state.apply_loaded(first.request_id, Ok(info_data(&first))));

    assert!(state.loading());
    assert!(state.current().is_none());
    assert_eq!(state.request().unwrap().entry_path, "materials/icon.vtf");
}

#[test]
fn close_clears_modal_state_and_invalidates_stale_loads() {
    let mut state = State::default();
    let request = state.begin_open(request("lua/autorun/init.lua"));

    state.close();

    assert!(!state.is_open());
    assert!(!state.loading());
    assert!(state.current().is_none());
    assert!(state.request().is_none());
    assert!(!state.expanded());
    assert!(!state.apply_loaded(request.request_id, Ok(info_data(&request))));
}

#[test]
fn close_clears_viewer_poses() {
    let mut state = State::default();
    let _request = state.begin_open(request("models/other.mdl"));
    state.set_orbit_pose(OrbitPose {
        yaw: 0.5,
        pitch: 0.25,
        distance: 3.0,
    });

    state.close();

    assert_eq!(state.orbit_pose(), None);
}

#[test]
fn close_clears_audio_state() {
    let mut state = State::default();
    load_audio_state(&mut state, 16.0, 8.0);
    state.close();

    assert!(!state.audio_playing());
    assert_eq!(state.audio_position_secs(), 0.0);
    assert_eq!(state.audio_duration_secs(), None);
}

#[test]
fn truncated_code_loaded_state_is_preserved() {
    let mut state = State::default();
    let request = state.begin_open(request("lua/autorun/init.lua"));
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Code {
            lines: vec![vec![crate::media::preview_model::CodeSpan {
                text: "print('ok')".to_owned(),
                color: None,
            }]],
            truncated: true,
        },
    );

    assert!(state.apply_loaded(request.request_id, Ok(data)));

    assert!(matches!(
        state.current().map(|data| &data.content),
        Some(PreviewContent::Code {
            truncated: true,
            ..
        })
    ));
}

#[test]
fn phy_debug_control_is_visible_for_models_with_debug_meshes() {
    let mut state = State::default();
    let render_scene = render_scene(
        Vec::new(),
        Vec::new(),
        vec![MeshData {
            vertices: Vec::new(),
            indices: Vec::new(),
            material_index: 0,
            bodygroup: 0,
            bodygroup_choice: 0,
        }],
        empty_stats(),
        Vec3::splat(0.0),
        Vec3::splat(0.0),
    );
    let model_scene = Arc::new(ModelPreview {
        scene: render_scene,
        skin_tables: vec![vec![0]],
        bodygroups: Vec::new(),
    });
    let model_request = state.begin_open(request("models/test/thing.mdl"));
    let model = PreviewData::from_request(&model_request, PreviewContent::Model(model_scene));
    assert!(state.apply_loaded(model_request.request_id, Ok(model)));

    assert!(!state.phy_debug_enabled());
    assert!(state.phy_debug_control_visible());
}

#[test]
fn model_selections_apply_within_bounds_and_reset_on_close() {
    let mut state = State::default();
    let request = state.begin_open(request("models/test/thing.mdl"));
    let data = PreviewData::from_request(
        &request,
        PreviewContent::Model(Arc::new(ModelPreview {
            scene: blank_scene(),
            skin_tables: vec![vec![0], vec![0]],
            bodygroups: vec![3],
        })),
    );
    assert!(state.apply_loaded(request.request_id, Ok(data)));
    assert_eq!(state.selected_skin(), 0);
    assert_eq!(state.bodygroup_choices(), &[0]);

    state.select_skin(1);
    state.select_bodygroup_choice(0, 2);
    assert_eq!(state.selected_skin(), 1);
    assert_eq!(state.bodygroup_choices(), &[2]);

    state.select_skin(5);
    state.select_bodygroup_choice(0, 9);
    state.select_bodygroup_choice(4, 0);
    assert_eq!(state.selected_skin(), 1);
    assert_eq!(state.bodygroup_choices(), &[2]);

    state.close();
    assert_eq!(state.selected_skin(), 0);
    assert!(state.bodygroup_choices().is_empty());
}

#[test]
fn loading_ui_uses_the_same_companion_and_audio_rules_as_the_decoder() {
    for path in [
        "models/example.ANI",
        "models/example.dx90.vtx",
        "models/example.PHY",
    ] {
        let mut state = State::default();
        state.begin_open(request(path));
        assert!(
            matches!(state.content_ui, ContentUiState::Model(_)),
            "{path}"
        );
    }
    let mut state = State::default();
    state.begin_open(request("sound/example.FLAC"));
    assert!(matches!(state.content_ui, ContentUiState::None));
    state.begin_open(request("sound/example.OGG"));
    assert!(matches!(state.content_ui, ContentUiState::Audio(_)));
}
