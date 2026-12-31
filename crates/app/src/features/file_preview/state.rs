use gmpublished_domain::math::Vec3;

use iced::widget::pane_grid;

use crate::generation::Generation;
use crate::media::preview_model::{PreviewContent, PreviewData, PreviewLoadError, PreviewRequest};
use crate::widgets::split_pane;
use gmpublished_domain::particles::{ControlPointIndex, MAX_CONTROL_POINTS};

const DEFAULT_VIEWER_RATIO: f32 = (704.0 - 236.0) / 704.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Pane {
    Viewer,
    Inspector,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitPose {
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) distance: f32,
}

impl Default for OrbitPose {
    fn default() -> Self {
        Self {
            yaw: std::f32::consts::FRAC_PI_4,
            pitch: 0.35,
            distance: 1.0,
        }
    }
}

impl OrbitPose {
    fn is_finite(self) -> bool {
        self.yaw.is_finite() && self.pitch.is_finite() && self.distance.is_finite()
    }
}

#[derive(Debug)]
pub struct State {
    open: bool,
    expanded: bool,
    load: LoadState,
    request_id: Generation,
    request: Option<PreviewRequest>,
    content_ui: ContentUiState,
    inspector_panes: split_pane::State<Pane>,
}

#[derive(Debug, Default)]
enum LoadState {
    #[default]
    Idle,
    Loading,
    Ready(Box<PreviewData>),
    Failed(PreviewLoadError),
}

/// CP0 is the effect origin, pinned at the viewport centre; the rest fan out
/// along +X so two-point effects (beams, tracers) are visible immediately.
const fn default_particle_control_points() -> [Vec3; MAX_CONTROL_POINTS] {
    let mut points = [Vec3::splat(0.0); MAX_CONTROL_POINTS];
    let mut index = 1;
    while index < MAX_CONTROL_POINTS {
        points[index] = Vec3::new(96.0 * index as f32, 0.0, 0.0);
        index += 1;
    }
    points
}

#[derive(Debug, Default)]
enum ContentUiState {
    #[default]
    None,
    Audio(AudioUiState),
    Model(ModelUiState),
    Particle(ParticleUiState),
}

#[derive(Debug)]
struct AudioUiState {
    playing: bool,
    position_secs: f32,
    duration_secs: Option<f32>,
}

#[derive(Debug, Default)]
struct ModelUiState {
    selected_skin: usize,
    bodygroup_choices: Vec<usize>,
    orbit_pose: Option<OrbitPose>,
    phy_debug_enabled: bool,
}

#[derive(Debug)]
struct ParticleUiState {
    system: usize,
    playing: bool,
    speed: f32,
    restart_epoch: Generation,
    control_points: [Vec3; MAX_CONTROL_POINTS],
    orbit_pose: Option<OrbitPose>,
}

impl Default for AudioUiState {
    fn default() -> Self {
        Self {
            playing: false,
            position_secs: 0.0,
            duration_secs: None,
        }
    }
}

impl Default for ParticleUiState {
    fn default() -> Self {
        Self {
            system: 0,
            playing: true,
            speed: 1.0,
            restart_epoch: Generation::INITIAL,
            control_points: default_particle_control_points(),
            orbit_pose: None,
        }
    }
}

impl ContentUiState {
    fn from_request(request: &PreviewRequest) -> Self {
        use crate::media::file_kind::{EntryClass, PreviewClass, classify_entry_path};
        match classify_entry_path(&request.entry_path) {
            EntryClass::ModelCompanion | EntryClass::Previewable(PreviewClass::Model) => {
                Self::Model(ModelUiState::default())
            }
            EntryClass::Previewable(PreviewClass::Particle) => {
                Self::Particle(ParticleUiState::default())
            }
            EntryClass::Previewable(PreviewClass::Audio) => Self::Audio(AudioUiState::default()),
            EntryClass::Previewable(_) => Self::None,
        }
    }

    fn from_content(content: &PreviewContent) -> Self {
        match content {
            PreviewContent::Audio { duration_secs, .. } => Self::Audio(AudioUiState {
                duration_secs: *duration_secs,
                ..AudioUiState::default()
            }),
            PreviewContent::Model(model) => Self::Model(ModelUiState {
                bodygroup_choices: vec![0; model.bodygroups.len()],
                ..ModelUiState::default()
            }),
            PreviewContent::Particle(_) => Self::Particle(ParticleUiState::default()),
            PreviewContent::Code { .. }
            | PreviewContent::Image { .. }
            | PreviewContent::Font { .. }
            | PreviewContent::Info { .. } => Self::None,
        }
    }

    fn reconcile_with_content(&mut self, content: &PreviewContent) {
        match (&mut *self, content) {
            (Self::Audio(audio), PreviewContent::Audio { duration_secs, .. }) => {
                audio.duration_secs = *duration_secs;
            }
            (Self::Model(model_ui), PreviewContent::Model(model)) => {
                model_ui.selected_skin = 0;
                model_ui.bodygroup_choices = vec![0; model.bodygroups.len()];
            }
            (Self::Particle(_), PreviewContent::Particle(_)) => {}
            (state, content) => *state = Self::from_content(content),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            expanded: false,
            load: LoadState::Idle,
            request_id: Generation::INITIAL,
            request: None,
            content_ui: ContentUiState::None,
            inspector_panes: split_pane::State::vertical(
                Pane::Viewer,
                Pane::Inspector,
                DEFAULT_VIEWER_RATIO,
            ),
        }
    }
}

impl State {
    pub(crate) const fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) const fn expanded(&self) -> bool {
        self.expanded
    }

    pub(crate) const fn loading(&self) -> bool {
        matches!(self.load, LoadState::Loading)
    }

    pub(crate) fn error(&self) -> Option<&PreviewLoadError> {
        match &self.load {
            LoadState::Failed(error) => Some(error),
            _ => None,
        }
    }

    pub(crate) fn current(&self) -> Option<&PreviewData> {
        match &self.load {
            LoadState::Ready(data) => Some(data.as_ref()),
            _ => None,
        }
    }

    pub(super) const fn inspector_panes(&self) -> &pane_grid::State<Pane> {
        self.inspector_panes.grid()
    }

    pub(super) const fn inspector_ratio(&self) -> f32 {
        self.inspector_panes.ratio()
    }

    pub(super) fn resize_inspector(&mut self, split: pane_grid::Split, ratio: f32) {
        self.inspector_panes.resize(split, ratio);
    }

    pub(super) fn set_inspector_ratio(&mut self, ratio: f32) {
        self.inspector_panes.set_ratio(ratio);
    }

    pub(super) fn reset_inspector(&mut self) {
        self.inspector_panes.reset();
    }

    pub(crate) const fn audio_playing(&self) -> bool {
        match &self.content_ui {
            ContentUiState::Audio(audio) => audio.playing,
            _ => false,
        }
    }

    pub(crate) const fn audio_position_secs(&self) -> f32 {
        match &self.content_ui {
            ContentUiState::Audio(audio) => audio.position_secs,
            _ => 0.0,
        }
    }

    pub(crate) const fn audio_duration_secs(&self) -> Option<f32> {
        match &self.content_ui {
            ContentUiState::Audio(audio) => audio.duration_secs,
            _ => None,
        }
    }

    pub(crate) fn current_audio_bytes(&self) -> Option<std::sync::Arc<[u8]>> {
        match self.current().map(|data| &data.content) {
            Some(PreviewContent::Audio { bytes, .. }) => Some(std::sync::Arc::clone(bytes)),
            _ => None,
        }
    }

    /// Only loaded audio has a playback identity; ignore callbacks while a request is loading.
    pub(crate) fn current_audio_request_id(&self) -> Option<Generation> {
        matches!(
            self.current().map(|data| &data.content),
            Some(PreviewContent::Audio { .. })
        )
        .then_some(self.request_id)
    }

    pub(crate) const fn request(&self) -> Option<&PreviewRequest> {
        self.request.as_ref()
    }

    pub(crate) fn related_preview(
        &self,
    ) -> Option<&crate::media::preview_model::RelatedPreviewTarget> {
        self.current()?.related_preview.as_ref()
    }

    pub(crate) fn related_preview_request(&self, entry_path: &str) -> Option<PreviewRequest> {
        let archive = &self.request.as_ref()?.archive;
        let entry = archive.entry(entry_path).ok()?;
        Some(PreviewRequest {
            request_id: Generation::INITIAL,
            archive: std::sync::Arc::clone(archive),
            entry_path: entry.path.to_owned(),
            display_name: entry
                .path
                .rsplit_once('/')
                .map_or(entry.path, |(_, name)| name)
                .to_owned(),
            size_bytes: entry.size,
            crc32: entry.crc32,
            bypass_size_limits: false,
        })
    }

    pub(crate) fn load_anyway_request(&self) -> Option<PreviewRequest> {
        let mut request = self.request.as_ref()?.clone();
        request.bypass_size_limits = true;
        Some(request)
    }

    pub(crate) fn begin_open(&mut self, mut request: PreviewRequest) -> PreviewRequest {
        self.request_id.bump();
        request.request_id = self.request_id;
        self.open = true;
        self.expanded = false;
        self.load = LoadState::Loading;
        self.request = Some(request.clone());
        self.content_ui = ContentUiState::from_request(&request);
        request
    }

    pub(crate) const fn orbit_pose(&self) -> Option<OrbitPose> {
        match &self.content_ui {
            ContentUiState::Model(model) => model.orbit_pose,
            ContentUiState::Particle(particle) => particle.orbit_pose,
            _ => None,
        }
    }

    pub(crate) fn apply_loaded(
        &mut self,
        request_id: Generation,
        result: Result<PreviewData, PreviewLoadError>,
    ) -> bool {
        if !self.open || self.request_id != request_id {
            return false;
        }

        match result {
            Ok(data) => {
                self.content_ui.reconcile_with_content(&data.content);
                self.load = LoadState::Ready(Box::new(data));
            }
            Err(error) => {
                self.content_ui = ContentUiState::None;
                self.load = LoadState::Failed(error);
            }
        }
        true
    }

    pub(super) fn set_orbit_pose(&mut self, pose: OrbitPose) {
        if !self.open || !pose.is_finite() {
            return;
        }
        match &mut self.content_ui {
            ContentUiState::Model(model) => model.orbit_pose = Some(pose),
            ContentUiState::Particle(particle) => particle.orbit_pose = Some(pose),
            _ => {}
        }
    }

    pub(crate) const fn selected_skin(&self) -> usize {
        match &self.content_ui {
            ContentUiState::Model(model) => model.selected_skin,
            _ => 0,
        }
    }

    pub(crate) fn bodygroup_choices(&self) -> &[usize] {
        match &self.content_ui {
            ContentUiState::Model(model) => &model.bodygroup_choices,
            _ => &[],
        }
    }

    pub(crate) const fn phy_debug_enabled(&self) -> bool {
        match &self.content_ui {
            ContentUiState::Model(model) => model.phy_debug_enabled,
            _ => false,
        }
    }

    pub(crate) fn phy_debug_control_visible(&self) -> bool {
        match self.current().map(|data| &data.content) {
            Some(PreviewContent::Model(model)) => !model.scene.phy_debug_meshes.is_empty(),
            _ => false,
        }
    }

    pub(super) fn set_phy_debug_enabled(&mut self, enabled: bool) {
        if let ContentUiState::Model(model) = &mut self.content_ui {
            model.phy_debug_enabled = enabled;
        }
    }

    pub(super) fn select_skin(&mut self, skin: usize) {
        let skin_count = self
            .current_model()
            .map_or(0, |model| model.skin_tables.len());
        if skin < skin_count
            && let ContentUiState::Model(model) = &mut self.content_ui
        {
            model.selected_skin = skin;
        }
    }

    pub(super) fn select_bodygroup_choice(&mut self, group: usize, choice: usize) {
        let Some(choices) = self
            .current_model()
            .and_then(|model| model.bodygroups.get(group).copied())
        else {
            return;
        };
        if choice < choices
            && let ContentUiState::Model(model) = &mut self.content_ui
            && let Some(slot) = model.bodygroup_choices.get_mut(group)
        {
            *slot = choice;
        }
    }

    pub(crate) fn current_model(
        &self,
    ) -> Option<&std::sync::Arc<crate::media::preview_model::ModelPreview>> {
        match self.current().map(|data| &data.content) {
            Some(PreviewContent::Model(model)) => Some(model),
            _ => None,
        }
    }

    pub(crate) const fn particle_system(&self) -> usize {
        match &self.content_ui {
            ContentUiState::Particle(particle) => particle.system,
            _ => 0,
        }
    }

    pub(crate) const fn particle_playing(&self) -> bool {
        match &self.content_ui {
            ContentUiState::Particle(particle) => particle.playing,
            _ => false,
        }
    }

    pub(crate) const fn particle_speed(&self) -> f32 {
        match &self.content_ui {
            ContentUiState::Particle(particle) => particle.speed,
            _ => 1.0,
        }
    }

    pub(crate) const fn particle_restart_epoch(&self) -> Generation {
        match &self.content_ui {
            ContentUiState::Particle(particle) => particle.restart_epoch,
            _ => Generation::INITIAL,
        }
    }

    pub(crate) const fn particle_control_points(&self) -> [Vec3; MAX_CONTROL_POINTS] {
        match &self.content_ui {
            ContentUiState::Particle(particle) => particle.control_points,
            _ => default_particle_control_points(),
        }
    }

    pub(super) fn select_particle_system(&mut self, index: usize) {
        let ContentUiState::Particle(particle) = &mut self.content_ui else {
            return;
        };
        if particle.system == index {
            return;
        }
        particle.system = index;
        particle.playing = true;
        particle.restart_epoch.bump();
    }

    pub(super) fn toggle_particle_playing(&mut self) {
        if let ContentUiState::Particle(particle) = &mut self.content_ui {
            particle.playing = !particle.playing;
        }
    }

    pub(super) fn request_particle_restart(&mut self) {
        if let ContentUiState::Particle(particle) = &mut self.content_ui {
            particle.restart_epoch.bump();
            particle.playing = true;
        }
    }

    pub(super) fn set_particle_speed(&mut self, speed: f32) {
        if speed.is_finite()
            && let ContentUiState::Particle(particle) = &mut self.content_ui
        {
            particle.speed = speed.clamp(0.05, 10.0);
        }
    }

    pub(super) fn set_particle_control_point(&mut self, index: ControlPointIndex, position: Vec3) {
        if position.is_finite()
            && let ContentUiState::Particle(particle) = &mut self.content_ui
        {
            particle.control_points[index.get()] = position;
        }
    }

    pub(crate) fn extract_entry_path(&self) -> Option<String> {
        let request = self.request.as_ref()?;
        if !request.archive.supports_entry_extraction() {
            return None;
        }
        self.current().map(|data| data.entry_path.clone())
    }

    pub(super) fn toggle_expanded(&mut self) {
        if self.open {
            self.expanded = !self.expanded;
        }
    }

    pub(super) fn start_audio(&mut self, request_id: Generation) {
        if self.current_audio_request_id() == Some(request_id)
            && let ContentUiState::Audio(audio) = &mut self.content_ui
        {
            audio.playing = true;
        }
    }

    pub(super) fn pause_audio(&mut self, request_id: Generation) {
        if self.current_audio_request_id() == Some(request_id)
            && let ContentUiState::Audio(audio) = &mut self.content_ui
        {
            audio.playing = false;
        }
    }

    pub(super) fn finish_audio(&mut self, request_id: Generation) {
        if self.current_audio_request_id() == Some(request_id)
            && let ContentUiState::Audio(audio) = &mut self.content_ui
        {
            audio.playing = false;
            audio.position_secs = 0.0;
        }
    }

    pub(super) fn update_audio_position(&mut self, request_id: Generation, position_secs: f32) {
        if position_secs.is_finite()
            && self.current_audio_request_id() == Some(request_id)
            && let ContentUiState::Audio(audio) = &mut self.content_ui
        {
            audio.position_secs = position_secs.max(0.0);
        }
    }

    pub(crate) fn close(&mut self) {
        if !self.open && !self.loading() && self.current().is_none() && self.request.is_none() {
            return;
        }
        self.request_id.bump();
        self.open = false;
        self.expanded = false;
        self.request = None;
        self.load = LoadState::Idle;
        self.content_ui = ContentUiState::None;
    }
}

#[cfg(test)]
mod tests;
