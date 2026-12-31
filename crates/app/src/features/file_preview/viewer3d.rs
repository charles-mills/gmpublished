use gmpublished_domain::math::Vec3;
use std::sync::Arc;

use iced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Action, Viewport};
use iced::{Event, Point, Rectangle};

use crate::bridge::materials::{RenderMode, ResolvedBcMip, ResolvedTexture};
use crate::media::preview_model::ModelVertex;
use vformats::vtf::BcFormat;

use super::Message;
use super::state::OrbitPose;
use crate::media::preview_model::{MaterialSlot, MeshData, ModelPreview, PHY_DEBUG_MATERIAL_NAME};
mod camera;
mod pipeline;
mod texture;
use camera::Camera;
pub(super) use camera::Viewer3d;

use pipeline::ModelPrimitive;
use pipeline::Uniforms;
use texture::{
    TextureUploadLevel, bc_mip_is_valid, bc_texture_format, decode_bc_texture,
    write_bc_texture_level, write_texture_level,
};

const SHADER_SOURCE: &str = include_str!("model_viewer.wgsl");
const BLIT_SHADER_SOURCE: &str = r"
var<private> uvs: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(0.0, 0.0),
    vec2<f32>(1.0, 0.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, 0.0),
    vec2<f32>(0.0, 1.0),
    vec2<f32>(1.0, 1.0)
);

@group(0) @binding(0) var resolved_texture: texture_2d<f32>;
@group(0) @binding(1) var resolved_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    let uv = uvs[vertex_index];
    var out: VertexOutput;
    out.uv = uv;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(resolved_texture, resolved_sampler, input.uv);
}
";
const CHECKERBOARD_SIZE: u32 = 8;
const CHECKERBOARD_SIZE_USIZE: usize = CHECKERBOARD_SIZE as usize;
const CHECKERBOARD_BYTES: usize = CHECKERBOARD_SIZE_USIZE * CHECKERBOARD_SIZE_USIZE * 4;
const CHECKERBOARD_MIP_RGBA: [u8; 4] = [188, 11, 188, 255];
const CHECKERBOARD_MIP_4X4_BYTES: usize = 4 * 4 * 4;
const CHECKERBOARD_MIP_2X2_BYTES: usize = 2 * 2 * 4;
const CHECKERBOARD_MIP_1X1_BYTES: usize = 4;
const PHY_DEBUG_RGBA: [u8; 4] = [48, 210, 255, 96];
const MSAA_SAMPLE_COUNT: u32 = 4;
const MATERIAL_ANISOTROPY_CLAMP: u16 = 16;
const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
const AMBIENT: f32 = 0.35;
fn mid(min: Vec3, max: Vec3) -> Vec3 {
    Vec3::new(
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    )
}

fn half_extent(min: Vec3, max: Vec3) -> f32 {
    let dx = (max[0] - min[0]) * 0.5;
    let dy = (max[1] - min[1]) * 0.5;
    let dz = (max[2] - min[2]) * 0.5;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn normalize_or_up(v: Vec3) -> Vec3 {
    v.normalize().unwrap_or(SOURCE_UP)
}

/// Source is Z-up.
pub(super) const SOURCE_UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

/// Right-handed look-at, column-major.
pub(super) fn look_at(eye: Vec3, center: Vec3, up: Vec3) -> [[f32; 4]; 4] {
    let f = normalize_or_up(center - eye);
    let s = normalize_or_up(f.cross(up));
    let u = s.cross(f);
    [
        [s[0], u[0], -f[0], 0.0],
        [s[1], u[1], -f[1], 0.0],
        [s[2], u[2], -f[2], 0.0],
        [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0],
    ]
}

/// Right-handed perspective with reversed wgpu [0, 1] clip-space depth.
pub(super) fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (fov_y * 0.5).tan();
    let range = far - near;
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, near / range, -1.0],
        [0.0, 0.0, (far * near) / range, 0.0],
    ]
}

pub(super) fn mat_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0_f32; 4]; 4];
    for (column, out_column) in out.iter_mut().enumerate() {
        for row in 0..4 {
            out_column[row] = (0..4).map(|k| a[k][row] * b[column][k]).sum();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perspective_maps_near_to_one_and_far_to_zero() {
        let proj = perspective(FOV_Y, 1.0, 1.0, 100.0);
        assert!((proj[2][2] - 1.0 / 99.0).abs() < 1e-6);
        assert!((proj[3][2] - 100.0 / 99.0).abs() < 1e-6);

        let near_z = -proj[2][2] + proj[3][2];
        let near_w = 1.0;
        assert!((near_z / near_w - 1.0).abs() < 1e-6);
        let far_z = proj[2][2] * -100.0 + proj[3][2];
        let far_w = 100.0;
        assert!((far_z / far_w).abs() < 1e-6);
    }

    #[test]
    fn look_at_puts_eye_at_origin() {
        let view = look_at(
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            SOURCE_UP,
        );
        let x = view[0][0] * 5.0 + view[3][0];
        let y = view[0][1] * 5.0 + view[3][1];
        let z = view[0][2] * 5.0 + view[3][2];
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6 && z.abs() < 1e-6);
    }
}
