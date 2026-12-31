use gmpublished_domain::math::Vec3;
use std::sync::Arc;

use iced::widget::image;

use crate::bridge::archive::{PreviewArchiveSource, PreviewArchiveSourceError};
use crate::bridge::materials::{RenderMode, ResolvedTexture};
use crate::bridge::tasks::ScheduleError;
use crate::generation::Generation;

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PreviewLoadError {
    #[error(transparent)]
    Schedule(#[from] ScheduleError),
    #[error(transparent)]
    Archive(#[from] PreviewArchiveSourceError),
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ModelVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

impl From<&vformats::mdl::ModelVertex> for ModelVertex {
    fn from(vertex: &vformats::mdl::ModelVertex) -> Self {
        Self {
            position: Vec3::from(vertex.position),
            normal: Vec3::from(vertex.normal),
            uv: vertex.uv,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshData {
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u32>,
    pub material_index: usize,
    pub bodygroup: usize,
    pub bodygroup_choice: usize,
}

impl From<&vformats::mdl::MeshData> for MeshData {
    fn from(mesh: &vformats::mdl::MeshData) -> Self {
        Self {
            vertices: mesh.vertices.iter().map(ModelVertex::from).collect(),
            indices: mesh.indices.clone(),
            material_index: mesh.material_index,
            bodygroup: mesh.bodygroup,
            bodygroup_choice: mesh.bodygroup_choice,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelData {
    pub meshes: Vec<MeshData>,
    pub material_names: Vec<String>,
    pub material_dirs: Vec<String>,
    pub skin_tables: Vec<Vec<u16>>,
    pub bodygroups: Vec<usize>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub bone_count: u32,
    pub sequence_count: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
}

impl From<vformats::mdl::ModelData> for ModelData {
    fn from(model: vformats::mdl::ModelData) -> Self {
        Self {
            meshes: model.meshes.iter().map(MeshData::from).collect(),
            material_names: model.material_names,
            material_dirs: model.material_dirs,
            skin_tables: model.skin_tables,
            bodygroups: model.bodygroups,
            bounds_min: Vec3::from(model.bounds_min),
            bounds_max: Vec3::from(model.bounds_max),
            bone_count: model.bone_count,
            sequence_count: model.sequence_count,
            vertex_count: model.vertex_count,
            triangle_count: model.triangle_count,
        }
    }
}

pub const PHY_DEBUG_MATERIAL_NAME: &str = "__debug/phy_collision";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewRequest {
    pub(crate) request_id: Generation,
    pub(crate) archive: Arc<PreviewArchiveSource>,
    pub(crate) entry_path: String,
    pub(crate) display_name: String,
    pub(crate) size_bytes: u64,
    pub(crate) crc32: u32,
    pub(crate) bypass_size_limits: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewData {
    pub(crate) entry_path: String,
    pub(crate) display_name: String,
    pub(crate) size_bytes: u64,
    pub(crate) crc32: u32,
    pub(crate) related_preview: Option<RelatedPreviewTarget>,
    pub(crate) content: PreviewContent,
}

impl PreviewData {
    pub(crate) fn content_id(&self) -> u64 {
        u64::from(self.crc32) | (self.size_bytes << 32)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelatedPreviewTarget {
    pub(crate) entry_path: String,
    pub(crate) kind: RelatedPreviewKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelatedPreviewKind {
    Material,
    Texture,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PreviewContent {
    Code {
        lines: Vec<CodeLine>,
        truncated: bool,
    },
    Image {
        handle: image::Handle,
        width: u32,
        height: u32,
    },
    Font {
        handle: image::Handle,
        family: String,
    },
    Audio {
        bytes: Arc<[u8]>,
        duration_secs: Option<f32>,
    },
    Model(Arc<ModelPreview>),
    Particle(Arc<ParticlePreview>),
    Info {
        reason: InfoReason,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticlePreview {
    pub(crate) file: gmpublished_domain::scene::pcf::PcfFile,
    pub(crate) systems: Vec<ParticleSystemInfo>,
    pub(crate) materials: Vec<ParticleMaterialSlot>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParticleSystemInfo {
    pub(crate) name: String,
    pub(crate) coverage: Vec<gmpublished_domain::particles::CoverageEntry>,
    pub(crate) highest_control_point: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleMaterialSlot {
    pub(crate) name: String,
    pub(crate) texture: Option<Arc<ResolvedTexture>>,
    pub(crate) additive: bool,
    pub(crate) sheet: Option<Arc<vformats::vtf::SpriteSheet>>,
}

/// PCF material references are inconsistent ("effects\\spark.vmt",
/// "particle/foo"); loader keys and renderer lookups share this form.
pub fn normalize_particle_material(name: &str) -> String {
    gmpublished_domain::particles::normalize_material_name(name)
}

#[cfg(test)]
mod particle_material_tests {
    use super::normalize_particle_material;

    #[test]
    fn normalizes_every_pcf_material_spelling() {
        for (raw, expected) in [
            ("effects\\Gunshipmuzzle.VMT", "effects/gunshipmuzzle"),
            ("materials/particle/foo.vmt", "particle/foo"),
            ("particle/particle_glow_04", "particle/particle_glow_04"),
            (" vgui/white ", "vgui/white"),
        ] {
            assert_eq!(normalize_particle_material(raw), expected);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderScene {
    pub(crate) meshes: Vec<MeshData>,
    pub(crate) materials: Vec<MaterialSlot>,
    pub(crate) phy_debug_meshes: Vec<MeshData>,
    pub(crate) stats: ModelStats,
    pub(crate) bounds_min: Vec3,
    pub(crate) bounds_max: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelPreview {
    pub(crate) scene: Arc<RenderScene>,
    pub(crate) skin_tables: Vec<Vec<u16>>,
    pub(crate) bodygroups: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterialSlot {
    pub(crate) name: String,
    pub(crate) texture: Option<Arc<ResolvedTexture>>,
    pub(crate) force_opaque: bool,
    pub(crate) render_mode: RenderMode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelStats {
    pub(crate) bone_count: u32,
    pub(crate) sequence_count: u32,
    pub(crate) vertex_count: u32,
    pub(crate) triangle_count: u32,
    pub(crate) mesh_count: u32,
    pub(crate) material_count: u32,
    pub(crate) resolved_material_count: u32,
}

pub const MAX_PREVIEW_LINES: usize = 2_000;

pub type CodeLine = Vec<CodeSpan>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodeSpan {
    pub(crate) text: String,
    pub(crate) color: Option<[u8; 4]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InfoReason {
    Binary,
    TooLarge,
    DecodeFailed,
}

impl PreviewData {
    pub(crate) fn from_request(request: &PreviewRequest, content: PreviewContent) -> Self {
        Self {
            entry_path: request.entry_path.clone(),
            display_name: request.display_name.clone(),
            size_bytes: request.size_bytes,
            crc32: request.crc32,
            related_preview: None,
            content,
        }
    }
}
