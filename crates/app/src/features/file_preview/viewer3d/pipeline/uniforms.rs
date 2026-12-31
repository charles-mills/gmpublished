use super::super::{
    AMBIENT, Camera, FOV_Y, ModelPreview, Rectangle, RenderMode, SOURCE_UP, Vec3, half_extent,
    look_at, mat_mul, mid, perspective,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub view_proj: [[f32; 4]; 4],
    pub light: [f32; 4],
    pub camera_position: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaterialUniform {
    pub flags: [u32; 4],
}

impl MaterialUniform {
    pub const fn new(force_opaque: bool, render_mode: RenderMode) -> Self {
        Self {
            flags: [
                (force_opaque && matches!(render_mode, RenderMode::Opaque)) as u32,
                matches!(render_mode, RenderMode::Cutout) as u32,
                0,
                0,
            ],
        }
    }
}

impl Uniforms {
    pub fn for_model(model: &ModelPreview, camera: &Camera, bounds: Rectangle) -> Self {
        let center = mid(model.scene.bounds_min, model.scene.bounds_max);
        let radius = half_extent(model.scene.bounds_min, model.scene.bounds_max).max(1.0);
        let distance = radius * 2.2 * camera.orbit.distance();

        let eye = [
            center[0] + distance * camera.orbit.pitch().cos() * camera.orbit.yaw().sin(),
            center[1] + distance * camera.orbit.pitch().cos() * camera.orbit.yaw().cos(),
            center[2] + distance * camera.orbit.pitch().sin(),
        ];
        // Source models are Z-up.
        let view = look_at(Vec3::from(eye), center, SOURCE_UP);
        let aspect = (bounds.width / bounds.height.max(1.0)).max(0.1);
        let proj = perspective(FOV_Y, aspect, radius * 0.01, radius * 20.0 + distance);

        Self {
            view_proj: mat_mul(proj, view),
            light: [0.4, 0.6, 0.8, AMBIENT],
            camera_position: [eye[0], eye[1], eye[2], 0.0],
        }
    }
}
