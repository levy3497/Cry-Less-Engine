//! What is done to the whole image: the scene is drawn into an image of its own,
//! shaded and blurred by its depth, then the game's own passes, glow, edges.

use std::cell::Cell;

/// What the scene of the realistic look is drawn in: light past white is kept.
/// What SMAA notes of each pixel.
const MARKS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(super) const WIDE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Half, a quarter, and so on: the glow spreads as far as the smallest.
const LEVELS: usize = 4;

/// The steps of the glow, which draw in the format of the scene.
struct Glow {
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
}

struct Images {
    size: (u32, u32),
    /// That of the screen, smaller than `size` with `Sky::antialias`.
    out: (u32, u32),
    /// That of the image after TAA: `out` when TAA builds it from a smaller scene.
    full: (u32, u32),
    wide: bool,
    /// Which of TAA, SMAA, shaping, motion blur, bounce, glow, glass, a last
    /// step after `finish`, reflections, passes before the tone and more than one
    /// after it and movement have their images whole; those of the others are one pixel.
    uses: [bool; 12],
    /// The depth of the scene when it is larger than the screen.
    depth: wgpu::TextureView,
    scene: wgpu::TextureView,
    /// How open each pixel is, at half the size, and the scene with that and the
    /// focus applied.
    shade: wgpu::TextureView,
    /// What smooth surfaces mirror, at half the size.
    mirrors: wgpu::TextureView,
    /// The light each pixel gets from those around it, at half the size.
    bounced: wgpu::TextureView,
    shaped: wgpu::TextureView,
    /// The solid things of the scene, for glass to bend.
    behind: wgpu::TextureView,
    /// The scene smeared by the movement of the camera.
    moved: wgpu::TextureView,
    /// This frame and the one before, mixed with those before them, for TAA.
    history: [wgpu::TextureView; 2],
    /// For SMAA: where the edges are, how much each pixel mixes, and the result.
    edges: wgpu::TextureView,
    weights: wgpu::TextureView,
    smoothed: wgpu::TextureView,
    /// The finished image, for the game's passes to read.
    done: wgpu::TextureView,
    /// What the passes before the tone draw in turn, and those after it, as large
    /// as the screen.
    early: [wgpu::TextureView; 2],
    late: [wgpu::TextureView; 2],
    /// How far each point moved since the frame before.
    moving: wgpu::TextureView,
    glow: [wgpu::TextureView; LEVELS],
}

/// What `run` reads of the frame besides the image: its depth, the way from the
/// screen back to the world, where the eye is and the game's time.
pub(super) struct Seen<'a> {
    pub depth: &'a wgpu::TextureView,
    /// From the screen, as this frame was drawn, to the world.
    pub back: glam::Mat4,
    /// The view before the last step.
    pub before: glam::Mat4,
    pub eye: [f32; 3],
    pub seconds: f32,
}

pub(super) struct Post {
    format: wgpu::TextureFormat,
    module: wgpu::ShaderModule,
    // Each step is prepared when a game first asks for it, for a narrow scene and
    // for a wide one.
    glows: [Option<Glow>; 2],
    finish: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    pub taa: super::taa::Taa,
    /// `edges`, `weigh` and `blend`, made when first asked.
    smaa: Option<[wgpu::RenderPipeline; 3]>,
    /// `occlude`, `gather`, `apply`, `smear` and `reflect_half`.
    shapes: [Option<[wgpu::RenderPipeline; 5]>; 2],
    shape: wgpu::Buffer,
    /// The source and format of each pass compiled, and its pipeline if it did.
    compiled: Vec<((String, wgpu::TextureFormat), Option<wgpu::RenderPipeline>)>,
    /// Those of this frame, as `passes` readied them.
    ready: Vec<Ready>,
    /// What each pass that reads `previous` wrote, in turns.
    past: Vec<(Past, [wgpu::TextureView; 2])>,
    flip: Cell<usize>,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    /// For `Sky::auto_exposure`: its step, the one pixel it keeps, and the game's
    /// time when it last ran.
    measure: Option<wgpu::RenderPipeline>,
    adapted: wgpu::TextureView,
    measured: Cell<Option<f32>>,
    images: Option<Images>,
}

impl Post {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post.wgsl"),
            source: wgpu::ShaderSource::Wgsl(super::shaders::source("post.wgsl").into()),
        });
        Self {
            format,
            finish: pipeline(device, &module, "finish", None, format),
            shrink: pipeline(device, &module, "shrink", None, format),
            taa: super::taa::Taa::new(device),
            smaa: None,
            module,
            glows: Default::default(),
            shapes: Default::default(),
            shape: uniform(device, 240),
            compiled: vec![],
            ready: vec![],
            past: vec![],
            flip: Cell::new(0),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            uniform: uniform(device, 32),
            measure: None,
            adapted: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: Default::default(),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: WIDE,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
            measured: Cell::new(None),
            images: None,
        }
    }

    /// The next image owes nothing to the ones before.
    pub fn forget(&self) {
        self.taa.forget();
        self.measured.set(None);
    }

    /// Copies what the scene has so far, and gives the copy.
    pub fn keep_behind(&self, encoder: &mut wgpu::CommandEncoder) -> Option<wgpu::TextureView> {
        let images = self.images.as_ref()?;
        let [from, to] = [&images.scene, &images.behind].map(|view| view.texture());
        encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
        Some(images.behind.clone())
    }

    /// Where the movement of the frame goes, when something asks for it.
    pub fn motion(&self) -> Option<wgpu::TextureView> {
        let images = self.images.as_ref()?;
        // TAA, or a pass of the game that reads it.
        images.uses[11].then(|| images.moving.clone())
    }

    /// The depth that goes with a scene larger than the screen.
    pub fn depth(&self) -> Option<wgpu::TextureView> {
        let images = self.images.as_ref()?;
        (images.size != images.out).then(|| images.depth.clone())
    }

    /// Where the scene is drawn before `run`, `size` large for a screen of `out`.
    pub fn scene(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        out: (u32, u32),
        wide: bool,
        sky: &crate::Sky,
        glass: bool,
    ) -> wgpu::TextureView {
        self.prepare(device, wide, sky);
        if sky.smaa && self.smaa.is_none() {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("smaa.wgsl"),
                source: wgpu::ShaderSource::Wgsl(super::shaders::source("smaa.wgsl").into()),
            });
            self.smaa = Some(
                [("edges", MARKS), ("weigh", MARKS), ("blend", self.format)]
                    .map(|(entry, format)| pipeline(device, &module, entry, None, format)),
            );
        }
        let upscale = sky.taa && size.0 < out.0;
        let full = if upscale { out } else { size };
        if sky.taa {
            let format = if wide { WIDE } else { self.format };
            self.taa.prepare(device, wide, upscale, format);
        } else {
            self.taa.forget();
        }
        let shaping = [sky.contact, sky.focus, sky.reflections, sky.bounce];
        let shaping = shaping.iter().any(|&v| v > 0.0);
        // As `run` picks where `finish` draws.
        let early = self.ready.iter().filter(|one| one.before_tone).count();
        let late = self.ready.len() - early;
        let after = sky.smaa || late > 0 || full != out;
        let uses = [
            sky.taa,
            sky.smaa,
            shaping,
            sky.motion_blur > 0.0,
            sky.bounce > 0.0,
            sky.bloom > 0.0,
            glass,
            after,
            sky.reflections > 0.0,
            early > 0,
            late > 1,
            sky.taa || self.ready.iter().any(|one| one.moves),
        ];
        if self
            .images
            .as_ref()
            .is_none_or(|i| (i.size, i.out, i.wide, i.uses) != (size, out, wide, uses))
        {
            // The history is of the old size.
            self.taa.forget();
            let format = if wide { WIDE } else { self.format };
            let image = |size: (u32, u32), halved: usize, format| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width: (size.0 >> halved).max(1),
                        height: (size.1 >> halved).max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                texture.create_view(&Default::default())
            };
            // What an effect that is off would use takes no memory.
            let only = |used: bool| if used { size } else { (1, 1) };
            let whole = |used: bool| if used { full } else { (1, 1) };
            let [
                taa,
                smaa,
                shaping,
                blur,
                bounce,
                bloom,
                glass,
                after,
                mirrors,
                early,
                late,
                moving,
            ] = uses;
            self.images = Some(Images {
                size,
                out,
                full,
                wide,
                uses,
                depth: image(only(size != out), 0, super::DEPTH),
                scene: image(size, 0, format),
                shade: image(only(shaping), 1, format),
                mirrors: image(only(mirrors), 1, format),
                bounced: image(only(bounce), 1, format),
                shaped: image(only(shaping), 0, format),
                moved: image(whole(blur), 0, format),
                behind: image(only(glass), 0, format),
                history: std::array::from_fn(|_| image(whole(taa), 0, format)),
                done: image(whole(after), 0, self.format),
                moving: image(only(moving), 0, super::motion::FORMAT),
                early: std::array::from_fn(|_| image(whole(early), 0, format)),
                late: std::array::from_fn(|_| {
                    image(if late { out } else { (1, 1) }, 0, self.format)
                }),
                edges: image(whole(smaa), 0, MARKS),
                weights: image(whole(smaa), 0, MARKS),
                smoothed: image(whole(smaa), 0, self.format),
                // Of the screen, or the glow would spread less with a larger scene.
                glow: std::array::from_fn(|i| {
                    let size = if bloom { out } else { (1, 1) };
                    image(size, i + 1, format)
                }),
            });
        }
        let mut old = std::mem::take(&mut self.past);
        let ready = self.ready.iter().enumerate();
        self.past = ready
            .filter_map(|(slot, one)| {
                let (code, format) = one.keeps.as_ref()?;
                let size = if one.before_tone { full } else { out };
                let past = (slot, code.clone(), *format, size);
                let views = match old.iter().position(|one| one.0 == past) {
                    Some(at) => old.swap_remove(at).1,
                    None => std::array::from_fn(|_| kept(device, size, *format)),
                };
                Some((past, views))
            })
            .collect();
        let images = self.images.as_ref().expect("just made");
        images.scene.clone()
    }

    fn prepare(&mut self, device: &wgpu::Device, wide: bool, sky: &crate::Sky) {
        let format = if wide { WIDE } else { self.format };
        let i = usize::from(wide);
        if wide && sky.auto_exposure > 0.0 && self.measure.is_none() {
            let mix = Some(wgpu::BlendState::ALPHA_BLENDING);
            self.measure = Some(pipeline(device, &self.module, "measure", mix, WIDE));
        }
        if sky.bloom > 0.0 && self.glows[i].is_none() {
            let step = |entry, blend| pipeline(device, &self.module, entry, blend, format);
            let add = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            let add = wgpu::BlendState {
                color: add,
                alpha: add,
            };
            self.glows[i] = Some(Glow {
                bright: step("bright", None),
                down: step("down", None),
                up: step("up", Some(add)),
            });
        }
        if [
            sky.contact,
            sky.focus,
            sky.reflections,
            sky.bounce,
            sky.motion_blur,
        ]
        .iter()
        .any(|&v| v > 0.0)
            && self.shapes[i].is_none()
        {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("shape.wgsl"),
                source: wgpu::ShaderSource::Wgsl(super::shaders::source("shape.wgsl").into()),
            });
            self.shapes[i] = Some(
                ["occlude", "gather", "apply", "smear", "reflect_half"]
                    .map(|entry| pipeline(device, &module, entry, None, format)),
            );
        }
    }

    /// Compiles the game's passes, once for each source, for a narrow or a wide
    /// scene. True when there is one to run.
    pub fn passes(
        &mut self,
        device: &wgpu::Device,
        passes: &[crate::ScreenPass],
        wide: bool,
    ) -> bool {
        let format = |before: bool| {
            if before && wide { WIDE } else { self.format }
        };
        self.compiled.retain(|((code, made), _)| {
            passes
                .iter()
                .any(|one| one.code == *code && format(one.before_tone) == *made)
        });
        self.ready.clear();
        for one in passes.iter().filter(|one| !one.code.is_empty()) {
            let key = (one.code.clone(), format(one.before_tone));
            let found = self.compiled.iter().position(|(made, _)| *made == key);
            let at = found.unwrap_or_else(|| {
                let made = compile(device, &key.0, key.1);
                self.compiled.push((key.clone(), made));
                self.compiled.len() - 1
            });
            if let Some(pipeline) = &self.compiled[at].1 {
                self.ready.push(Ready {
                    pipeline: pipeline.clone(),
                    before_tone: one.before_tone,
                    values: one.values,
                    moves: one.code.contains("motion("),
                    keeps: one
                        .code
                        .contains("previous(")
                        .then(|| (key.0.clone(), key.1)),
                });
            }
        }
        !self.ready.is_empty()
    }

    /// From the image of `scene` to `target`.
    pub fn run(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        sky: &crate::Sky,
        seen: Seen,
    ) {
        let Some(images) = &self.images else { return };
        let [bloom, exposure, contact, focus, reflections, bounce] = [
            sky.bloom,
            sky.exposure,
            sky.contact,
            sky.focus,
            sky.reflections,
            sky.bounce,
        ]
        .map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
        let smooth = f32::from(u8::from(sky.smooth && !sky.smaa));
        let [saturation, contrast, warmth] = [sky.saturation, sky.contrast, sky.warmth].map(|v| {
            if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        });
        let adapt = match images.wide && sky.auto_exposure > 0.0 {
            true => sky.auto_exposure.min(1.0),
            false => 0.0,
        };
        let now = (adapt > 0.0).then_some(seen.seconds);
        let part = now.map_or(0.0, |now| adapts(self.measured.get(), now));
        self.measured.set(now);
        let with = [
            bloom, smooth, exposure, adapt, saturation, contrast, warmth, part,
        ];
        queue.write_buffer(&self.uniform, 0, &super::bytes(&with));
        let mut pass = |pipeline: &wgpu::RenderPipeline,
                        entries: &[(u32, wgpu::BindingResource)],
                        to: &wgpu::TextureView,
                        load| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        };
        let from = |view| {
            [
                (0, wgpu::BindingResource::TextureView(view)),
                (1, wgpu::BindingResource::Sampler(&self.sampler)),
            ]
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let mut source = &images.scene;
        let i = usize::from(images.wide);
        let (glows, shapes) = (&self.glows[i], &self.shapes[i]);
        let blur = if sky.motion_blur > 0.0 {
            sky.motion_blur.min(1.0)
        } else {
            0.0
        };
        if let Some([occlude, gather, apply, _, reflect]) = shapes.as_ref().filter(|_| {
            [contact, focus, reflections, bounce, blur]
                .iter()
                .any(|&v| v > 0.0)
        }) {
            let mut shape = seen.back.to_cols_array().to_vec();
            shape.extend(seen.eye);
            shape.extend([0.0, contact, focus, reflections, bounce]);
            shape.extend(seen.back.inverse().to_cols_array());
            shape.extend(seen.before.to_cols_array());
            let far = if sky.contact_far > 0.0 {
                sky.contact_far
            } else {
                0.0
            };
            shape.extend([blur, f32::from(u8::from(sky.horizon_contact)), far, 0.0]);
            queue.write_buffer(&self.shape, 0, &super::bytes(&shape));
            let depth = (2, wgpu::BindingResource::TextureView(seen.depth));
            let shape = (3, self.shape.as_entire_binding());
            if [contact, focus, reflections, bounce]
                .iter()
                .any(|&v| v > 0.0)
            {
                pass(
                    occlude,
                    &[depth.clone(), shape.clone()],
                    &images.shade,
                    clear,
                );
                let [scene, sampler] = from(source);
                if bounce > 0.0 {
                    let entries = [scene.clone(), depth.clone(), shape.clone()];
                    pass(gather, &entries, &images.bounced, clear);
                }
                if reflections > 0.0 {
                    let entries = [scene.clone(), sampler.clone(), depth.clone(), shape.clone()];
                    pass(reflect, &entries, &images.mirrors, clear);
                }
                let mirrors = (6, wgpu::BindingResource::TextureView(&images.mirrors));
                let shade = (4, wgpu::BindingResource::TextureView(&images.shade));
                let bounced = (5, wgpu::BindingResource::TextureView(&images.bounced));
                let depth = depth.clone();
                let entries = [
                    scene,
                    sampler,
                    depth,
                    shape.clone(),
                    shade,
                    bounced,
                    mirrors,
                ];
                pass(apply, &entries, &images.shaped, clear);
                source = &images.shaped;
            }
        }
        let smear = shapes.as_ref().filter(|_| blur > 0.0).map(|all| &all[3]);
        // What a pass of the game is told, for an image of `size`.
        let told = |one: &Ready, size: (u32, u32)| {
            let mut info = vec![seen.seconds, size.0 as f32, size.1 as f32, 0.0];
            info.extend(one.values);
            info.extend(seen.eye);
            info.push(0.0);
            info.extend(seen.back.to_cols_array());
            super::buffer(device, &info, wgpu::BufferUsages::UNIFORM)
        };
        let turn = self.taa.turn();
        if let Some((resolve, past)) = sky
            .taa
            .then(|| {
                let ratio = images.full.0 as f32 / images.size.0 as f32;
                self.taa.next(queue, images.wide, ratio.max(1.0))
            })
            .flatten()
        {
            let [scene, sampler] = from(source);
            let depth = (2, wgpu::BindingResource::TextureView(seen.depth));
            let past = (3, past.as_entire_binding());
            let history = &images.history[1 - turn];
            let history = (4, wgpu::BindingResource::TextureView(history));
            let moving = (5, wgpu::BindingResource::TextureView(&images.moving));
            let entries = [scene, sampler, depth, past, history, moving];
            pass(resolve, &entries, &images.history[turn], clear);
            source = &images.history[turn];
        }
        if let Some(smear) = smear {
            let [scene, sampler] = from(source);
            let depth = (2, wgpu::BindingResource::TextureView(seen.depth));
            let shape = (3, self.shape.as_entire_binding());
            pass(smear, &[scene, sampler, depth, shape], &images.moved, clear);
            source = &images.moved;
        }
        let flip = self.flip.replace(1 - self.flip.get());
        let own = |slot: usize| {
            let found = self.past.iter().find(|one| one.0.0 == slot);
            found.map(|one| &one.1)
        };
        let early = self.ready.iter().enumerate();
        let early = early.filter(|(_, one)| one.before_tone);
        for (i, (slot, one)) in early.enumerate() {
            let [scene, sampler] = from(source);
            let info = told(one, images.full);
            let info = (2, info.as_entire_binding());
            let depth = (3, wgpu::BindingResource::TextureView(seen.depth));
            let to = own(slot).map_or(&images.early[i % 2], |views| &views[flip]);
            let past = own(slot).map_or(source, |views| &views[1 - flip]);
            let past = (5, wgpu::BindingResource::TextureView(past));
            let moving = (4, wgpu::BindingResource::TextureView(&images.moving));
            pass(
                &one.pipeline,
                &[scene, sampler, info, depth, moving, past],
                to,
                clear,
            );
            source = to;
        }
        if let Some(measure) = self.measure.as_ref().filter(|_| adapt > 0.0) {
            let [scene, sampler] = from(source);
            let with = (3, self.uniform.as_entire_binding());
            let load = wgpu::LoadOp::Load;
            pass(measure, &[scene, sampler, with], &self.adapted, load);
        }
        let adapted = (4, wgpu::BindingResource::TextureView(&self.adapted));
        // Without bloom its strength is 0, and what the small images hold is not seen.
        if let Some(glows) = glows.as_ref().filter(|_| bloom > 0.0) {
            let [scene, sampler] = from(source);
            let with = (3, self.uniform.as_entire_binding());
            let entries = [scene, sampler, with, adapted.clone()];
            pass(&glows.bright, &entries, &images.glow[0], clear);
            for i in 1..LEVELS {
                pass(
                    &glows.down,
                    &from(&images.glow[i - 1]),
                    &images.glow[i],
                    clear,
                );
            }
            for i in (1..LEVELS).rev() {
                let load = wgpu::LoadOp::Load;
                pass(&glows.up, &from(&images.glow[i]), &images.glow[i - 1], load);
            }
        }
        let [scene, sampler] = from(source);
        let glow = (2, wgpu::BindingResource::TextureView(&images.glow[0]));
        let with = (3, self.uniform.as_entire_binding());
        let entries = [scene, sampler, glow, with, adapted];
        let late = self.ready.iter().enumerate();
        let late: Vec<(usize, &Ready)> = late.filter(|(_, one)| !one.before_tone).collect();
        let smaa = self.smaa.as_ref().filter(|_| sky.smaa);
        // As large as the screen and with nothing after it, a step goes there.
        let direct = late.is_empty() && images.full == images.out;
        if direct && smaa.is_none() {
            pass(&self.finish, &entries, target, clear);
            return;
        }
        pass(&self.finish, &entries, &images.done, clear);
        let mut done = &images.done;
        if let Some([edges, weigh, blend]) = smaa {
            let read = |binding, view| (binding, wgpu::BindingResource::TextureView(view));
            pass(edges, &[read(0, done)], &images.edges, clear);
            pass(weigh, &[read(1, &images.edges)], &images.weights, clear);
            let entries = [read(0, done), read(1, &images.weights)];
            if direct {
                pass(blend, &entries, target, clear);
                return;
            }
            pass(blend, &entries, &images.smoothed, clear);
            done = &images.smoothed;
        }
        if late.is_empty() {
            pass(&self.shrink, &from(done), target, clear);
            return;
        }
        for (i, &(slot, one)) in late.iter().enumerate() {
            let [scene, sampler] = from(done);
            let info = told(one, images.out);
            let info = (2, info.as_entire_binding());
            let depth = (3, wgpu::BindingResource::TextureView(seen.depth));
            let last = i + 1 == late.len();
            let to = match own(slot) {
                Some(views) => &views[flip],
                None if last => target,
                None => &images.late[i % 2],
            };
            let past = own(slot).map_or(done, |views| &views[1 - flip]);
            let past = (5, wgpu::BindingResource::TextureView(past));
            let moving = (4, wgpu::BindingResource::TextureView(&images.moving));
            pass(
                &one.pipeline,
                &[scene, sampler, info, depth, moving, past],
                to,
                clear,
            );
            done = to;
            // One that is kept is drawn aside, and then shown.
            if last && own(slot).is_some() {
                pass(&self.shrink, &from(done), target, clear);
            }
        }
    }
}

/// One pass of the game, compiled, with its numbers of this frame.
struct Ready {
    pipeline: wgpu::RenderPipeline,
    before_tone: bool,
    values: [f32; 4],
    /// It asks how things move, which then has to be drawn.
    moves: bool,
    /// It reads what it wrote before: its source and format.
    keeps: Option<(String, wgpu::TextureFormat)>,
}

/// Which pass keeps an image, and of what format and size.
type Past = (usize, String, wgpu::TextureFormat, (u32, u32));

/// Black until it is drawn.
fn kept(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

fn compile(
    device: &wgpu::Device,
    source: &str,
    format: wgpu::TextureFormat,
) -> Option<wgpu::RenderPipeline> {
    let failed = |error: &dyn std::fmt::Display| {
        eprintln!("a pass of World::passes does not compile: {error}");
        None
    };
    if let Err(error) = crate::effect::check(source) {
        return failed(&error);
    }
    let code = crate::effect::whole(source);
    // What is right may still be refused by the driver.
    let inner = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("World::passes"),
        source: wgpu::ShaderSource::Wgsl(code.into()),
    });
    let made = pipeline(device, &module, "show", None, format);
    let refused = pollster::block_on(scope.pop());
    match refused.or(pollster::block_on(inner.pop())) {
        None => Some(made),
        Some(error) => failed(&error),
    }
}

/// How much of the light seen `now` replaces what the eye was used to: all of it at
/// first or when time went back, as in a loaded game, and none while time is still.
fn adapts(before: Option<f32>, now: f32) -> f32 {
    match before {
        Some(before) if before <= now => 1.0 - (2.0 * (before - now)).exp(),
        _ => 1.0,
    }
}

fn uniform(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A step over the whole image: the `whole` vertices and one fragment entry.
pub(super) fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    blend: Option<wgpu::BlendState>,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("whole"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            targets: &[Some(wgpu::ColorTargetState {
                blend,
                ..format.into()
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::adapts;

    #[test]
    fn the_eye_adapts_with_the_time_of_the_game() {
        assert_eq!(adapts(None, 5.0), 1.0);
        assert_eq!(adapts(Some(5.0), 1.0), 1.0);
        assert_eq!(adapts(Some(5.0), 5.0), 0.0);
        // Two halves of a second leave as much as a whole one.
        let left = |seconds| 1.0 - adapts(Some(0.0), seconds);
        assert!((left(0.5) * left(0.5) - left(1.0)).abs() < 1e-6);
        assert!(left(1.0) < 0.2 && left(1.0 / 60.0) > 0.9);
    }
}
