use super::{
    Arc, MSAA_SAMPLE_COUNT, MeshData, ModelPreview, PHY_DEBUG_MATERIAL_NAME, Rectangle, RenderMode,
    Vec3, Viewport, shader, wgpu,
};
use wgpu::util::DeviceExt;
mod materials;
mod resources;
mod targets;
mod uniforms;
use resources::RenderResources;
use targets::RenderTargets;
use uniforms::MaterialUniform;
pub use uniforms::Uniforms;

#[derive(Debug)]
pub struct ModelPrimitive {
    pub(super) preview: Arc<ModelPreview>,
    pub(super) skin_remap: Vec<u16>,
    pub(super) bodygroup_choices: Vec<usize>,
    pub(super) phy_debug_visible: bool,
    pub(super) uniforms: Uniforms,
}

#[derive(Debug)]
struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    center: Vec3,
}

impl Geometry {
    fn upload(device: &wgpu::Device, mesh: &MeshData) -> Self {
        let center = mesh
            .vertices
            .iter()
            .fold(Vec3::ZERO, |sum, v| sum + v.position)
            / mesh.vertices.len().max(1) as f32;
        Self {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("model vertices"),
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("model indices"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            center,
        }
    }
}

#[derive(Debug)]
struct Upload {
    model: std::sync::Weak<ModelPreview>,
    geometry: Vec<Geometry>,
    materials: Vec<wgpu::BindGroup>,
}

#[derive(Debug)]
pub struct ModelPipeline {
    resources: RenderResources,
    targets: Option<RenderTargets>,
    upload: Option<Upload>,
}

impl shader::Pipeline for ModelPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            resources: RenderResources::new(device, format),
            targets: None,
            upload: None,
        }
    }

    fn trim(&mut self) {
        if self
            .upload
            .as_ref()
            .is_some_and(|u| u.model.strong_count() == 0)
        {
            self.upload = None;
            self.targets = None;
        }
    }
}

fn selected_material(mesh: &MeshData, choices: &[usize], skin: &[u16]) -> Option<usize> {
    (choices.get(mesh.bodygroup).copied().unwrap_or_default() == mesh.bodygroup_choice).then(|| {
        skin.get(mesh.material_index)
            .map_or(mesh.material_index, |&slot| usize::from(slot))
    })
}

impl shader::Primitive for ModelPrimitive {
    type Pipeline = ModelPipeline;

    fn prepare(
        &self,
        pipeline: &mut ModelPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let size = viewport.physical_size();

        let scene = &self.preview.scene;
        let resources = &pipeline.resources;
        RenderTargets::ensure(
            &mut pipeline.targets,
            device,
            resources,
            size.width,
            size.height,
        );
        queue.write_buffer(
            &resources.uniform_buffer,
            0,
            bytemuck::bytes_of(&self.uniforms),
        );
        let model = Arc::downgrade(&self.preview);
        if pipeline
            .upload
            .as_ref()
            .is_some_and(|u| u.model.ptr_eq(&model))
        {
            return;
        }
        let geometry = scene
            .meshes
            .iter()
            .chain(&scene.phy_debug_meshes)
            .map(|mesh| Geometry::upload(device, mesh))
            .collect();
        let mut textures = std::collections::HashMap::new();
        let materials = scene
            .materials
            .iter()
            .map(|slot| {
                let key = (
                    slot.texture.as_ref().map(Arc::as_ptr),
                    slot.name == PHY_DEBUG_MATERIAL_NAME,
                );
                let view = textures.entry(key).or_insert_with(|| {
                    resources.create_slot_texture_view(
                        device,
                        queue,
                        "model material",
                        slot,
                        slot.texture.as_deref(),
                    )
                });
                resources.create_material(device, queue, view, slot)
            })
            .collect();
        pipeline.upload = Some(Upload {
            model,
            geometry,
            materials,
        });
    }

    fn render(
        &self,
        pipeline: &ModelPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let Some(upload) = &pipeline.upload else {
            return;
        };
        let Some(targets) = &pipeline.targets else {
            return;
        };
        let resources = &pipeline.resources;
        let scene = &self.preview.scene;
        let eye = Vec3::new(
            self.uniforms.camera_position[0],
            self.uniforms.camera_position[1],
            self.uniforms.camera_position[2],
        );
        // Opaque surfaces write depth first, then blended materials draw back to front.
        let mut draws = Vec::new();
        for (i, (mesh, gpu)) in scene
            .meshes
            .iter()
            .chain(&scene.phy_debug_meshes)
            .zip(&upload.geometry)
            .enumerate()
        {
            let collision = i >= scene.meshes.len();
            let slot = if collision {
                if !self.phy_debug_visible {
                    continue;
                }
                mesh.material_index
            } else {
                let Some(index) =
                    selected_material(mesh, &self.bodygroup_choices, &self.skin_remap)
                else {
                    continue;
                };
                index
            };
            let Some(material) = scene.materials.get(slot) else {
                continue;
            };
            if mesh.indices.is_empty() || mesh.vertices.is_empty() {
                continue;
            }
            let (order, pipeline) = if collision {
                (2, &resources.phy_debug_pipeline)
            } else {
                match material.render_mode {
                    RenderMode::Opaque | RenderMode::Cutout => (0, &resources.opaque_pipeline),
                    RenderMode::Translucent => (1, &resources.translucent_pipeline),
                    RenderMode::Additive => (1, &resources.additive_pipeline),
                }
            };
            let delta = gpu.center - eye;
            draws.push((
                order,
                delta.dot(delta),
                pipeline,
                slot,
                gpu,
                mesh.indices.len() as u32,
            ));
        }
        draws.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)));
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("file_preview.model_viewer.model"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color,
                    resolve_target: Some(&targets.resolve_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            configure_scene_pass(&mut pass, clip_bounds);
            pass.set_bind_group(0, &resources.uniform_bind_group, &[]);
            for (_, _, pipeline, slot, gpu, count) in draws {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &upload.materials[slot], &[]);
                pass.set_vertex_buffer(0, gpu.vertices.slice(..));
                pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..count, 0, 0..1);
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("file_preview.model_viewer.blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(
            0.0,
            0.0,
            targets.size.0 as f32,
            targets.size.1 as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(
            clip_bounds.x,
            clip_bounds.y,
            clip_bounds.width,
            clip_bounds.height,
        );
        pass.set_pipeline(&pipeline.resources.blit_pipeline);
        pass.set_bind_group(0, &targets.blit_bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}

fn configure_scene_pass(pass: &mut wgpu::RenderPass<'_>, clip_bounds: &Rectangle<u32>) {
    pass.set_scissor_rect(
        clip_bounds.x,
        clip_bounds.y,
        clip_bounds.width,
        clip_bounds.height,
    );
    pass.set_viewport(
        clip_bounds.x as f32,
        clip_bounds.y as f32,
        clip_bounds.width as f32,
        clip_bounds.height as f32,
        0.0,
        1.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_bodygroup_uses_the_selected_skin() {
        let mesh = MeshData {
            vertices: vec![],
            indices: vec![],
            material_index: 1,
            bodygroup: 0,
            bodygroup_choice: 2,
        };
        assert_eq!(selected_material(&mesh, &[0], &[1, 3]), None);
        assert_eq!(selected_material(&mesh, &[2], &[1, 3]), Some(3));
        assert_eq!(selected_material(&mesh, &[2], &[]), Some(1));
    }

    #[test]
    fn viewer_shaders_validate() {
        use wgpu::naga::{
            front::wgsl,
            valid::{Capabilities, ValidationFlags, Validator},
        };
        for source in [
            super::super::SHADER_SOURCE,
            super::super::BLIT_SHADER_SOURCE,
        ] {
            let module = wgsl::parse_str(source).unwrap();
            Validator::new(ValidationFlags::all(), Capabilities::empty())
                .validate(&module)
                .unwrap();
        }
    }
}
