//! The shadows of the sun: a depth map drawn from its side.

use super::{depth_to, group};
use crate::World;
use glam::camera::rh::proj::directx::orthographic;
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec3};

pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
/// Half the width of the square around the camera target that casts shadows.
// shortcut: one fixed area; cascades when a game needs a large open scene.
const SHADOW_HALF: f32 = 20.0;

pub(super) fn shade(world: &World) -> Mat4 {
    let center = Vec3::from(world.camera.target);
    let sun = world.sky.toward_sun();
    let up = if sun.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
    let h = SHADOW_HALF;
    orthographic(-h, h, -h, h, 0.1, 4.0 * h) * look_at_mat4(center + sun * 2.0 * h, center, up)
}

pub(super) struct Shadows {
    pub pipeline: wgpu::RenderPipeline,
    frame: wgpu::BindGroup,
    pub map: wgpu::TextureView,
    pub compare: wgpu::Sampler,
}

impl Shadows {
    pub fn new(
        device: &wgpu::Device,
        pipeline: wgpu::RenderPipeline,
        uniform: &wgpu::Buffer,
    ) -> Self {
        let map = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SHADOW_SIZE,
                    height: SHADOW_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame = group(
            device,
            &pipeline.get_bind_group_layout(0),
            &[uniform.as_entire_binding()],
        );
        Self {
            pipeline,
            frame,
            map,
            compare,
        }
    }

    /// The pass that fills the map; the caller draws every caster in it.
    pub fn pass<'a>(&self, encoder: &'a mut wgpu::CommandEncoder) -> wgpu::RenderPass<'a> {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(depth_to(&self.map)),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.frame, &[]);
        pass
    }
}

#[cfg(test)]
mod tests {
    use crate::render::scene::Scene;
    use crate::render::tests::{EDGE, look, world};
    use crate::{Pos, Rotation, Shape};
    use gltf::texture::WrappingMode;

    /// Brightness of the floor under the middle of the view, seen from above.
    fn floor_under(box_above: bool, sun: [f32; 3]) -> u8 {
        let world = world(|w| {
            w.camera.eye = [0.0, 12.0, -0.1];
            w.sky.sun = sun;
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            if box_above {
                // Beside the view ray, so only its shadow is in the middle.
                w.spawn((Pos([1.2, 3.0, -0.9]), Shape::Box([1.0, 0.2, 1.0])));
            }
        });
        look(&world, [[50, 50]])[0][0]
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_above_shades_the_floor() {
        let sun = crate::Sky::default().sun;
        let (open, shaded) = (floor_under(false, sun), floor_under(true, sun));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
        // The other way around, the shadow falls on the other side.
        let turned = floor_under(true, [-0.4, 1.0, 0.3]);
        assert!(turned.abs_diff(open) <= 2, "open {open}, turned {turned}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_sun_straight_above_still_casts_shadows() {
        let world = world(|w| {
            w.camera.eye = [0.0, 4.0, 8.0];
            w.sky.sun = [0.0, 1.0, 0.0];
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            w.spawn((Pos([0.0, 3.0, 0.0]), Shape::Box([2.0, 0.2, 2.0])));
        });
        let [shaded, open] = look(&world, [[50, 50], [90, 50]]);
        assert!(shaded[0] + 30 < open[0], "open {open:?}, shaded {shaded:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_cut_surface_casts_a_shadow_with_the_same_holes() {
        // The sun is tilted, so the shadow falls beside the sheet, where the
        // camera looks. The sheet has four stripes: red, blue, red, blue.
        let stripes = |cutout| {
            let world = world(|w| {
                w.camera.eye = [-2.0, 8.0, -0.1];
                w.camera.target = [-2.0, 0.0, 0.0];
                w.sky.sun = [1.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                let glb = crate::model::sheet(WrappingMode::Repeat, true, [1.0; 3], cutout);
                let model = w.load_model(&glb);
                w.spawn((Pos([0.0, 2.0, 0.0]), Rotation([90.0, 0.0, 0.0]), model));
            });
            let [open, stripes @ ..] =
                look(&world, [[50, 90], [40, 50], [47, 50], [53, 50], [60, 50]]);
            stripes.map(|c| c[0] + 30 < open[0])
        };
        assert_eq!(stripes(None), [true; 4]);
        let cut = stripes(Some(0.5));
        assert!(
            cut == [true, false, true, false] || cut == [false, true, false, true],
            "{cut:?}"
        );
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_out_of_view_is_culled_but_still_casts_its_shadow() {
        let floor = |wall: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 6.0, -0.1];
                w.sky.sun = [1.0, 0.5, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                if wall {
                    w.spawn((Pos([6.0, 2.0, 0.0]), Shape::Box([0.5, 4.0, 4.0])));
                }
            });
            let scene = Scene::new(&world, (EDGE, EDGE));
            assert_eq!((scene.drawn, scene.culled), (1, usize::from(wall)));
            look(&world, [[50, 50]])[0][0]
        };
        let (open, shaded) = (floor(false), floor(true));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
    }
}
