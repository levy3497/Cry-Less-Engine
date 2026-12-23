use super::*;

pub(super) struct Offscreen {
    device: Device,
    queue: Queue,
}

impl Offscreen {
    pub(super) fn new() -> Self {
        let mut desc = InstanceDescriptor::new_without_display_handle();
        desc.backends = match std::env::var("WGPU_BACKEND").as_deref() {
            Ok("dx12") => Backends::DX12,
            _ => Backends::VULKAN,
        };
        let instance = Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .expect("offscreen test requires a real or software adapter");
        eprintln!("Offscreen backend {:?}", adapter.get_info().backend);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        Self { device, queue }
    }

    pub(super) fn render(&self, state: &State, size: Resolution) -> Vec<u8> {
        let layout = FrameLayout::new(size).unwrap();
        let device = &self.device;
        let format = TextureFormat::Rgba8Unorm;
        let mut scene = ScenePass::new(device, &self.queue, state, format).unwrap();
        scene
            .visibility
            .update(state, layout.aspect, &scene.geometry);
        for coat in &mut scene.coats {
            coat.layers = 3;
        }
        Uniforms::new(state).write_changes(state, layout.aspect, |offset, bytes| {
            self.queue.write_buffer(&scene.uniform, offset, bytes);
        });
        scene.upload_animated_shadow_bounds(&self.queue, state);
        scene
            .overlay
            .update(device, &self.queue, &state.shown, layout.extent);
        let color = texture(
            device,
            layout.extent,
            format,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        );
        let depth = texture(
            device,
            layout.extent,
            TextureFormat::Depth24Plus,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        scene.encode(&mut enc, &color, &depth, None);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: layout.readback_bytes,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(layout.padded_row),
                    ..Default::default()
                },
            },
            layout.extent,
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(MapMode::Read, move |result| tx.send(result).unwrap());
        let timeout = Duration::from_secs(10);
        device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(timeout),
            })
            .unwrap();
        rx.recv_timeout(timeout).unwrap().unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        layout.ppm(&mapped, false)
    }
}

pub(super) fn check_outside_shadow_caster(gpu: &Offscreen) {
    let mut scene =
        crate::runtime::Runtime::read(&include_bytes!("../../examples/scenes/solar.json")[..])
            .unwrap()
            .state;
    scene.camera.position = [0., 10., 1.];
    scene.camera.target = [0., -1., 0.];
    let sun = scene.sun.as_mut().unwrap();
    sun.direction = [-8., -3., 0.];
    sun.shadows = true;
    scene.objects[0].transform.position = [8., 2., 0.];
    scene.objects[0].transform.scale = [0.7; 3];
    let (geometry, _) = Geometry::prepare(&scene);
    let mut visibility = visibility::Visibility::new(&scene, &geometry);
    visibility.update(&scene, 1.5, &geometry);
    assert_eq!(visibility.count, 0, "caster is inside the color frustum");
    let shadow = gpu.render(&scene, Resolution::default());
    scene.objects.clear();
    let clear = gpu.render(&scene, Resolution::default());
    let header = b"P6\n768 512\n255\n".len();
    let darkened = shadow[header..]
        .as_chunks::<3>()
        .0
        .iter()
        .zip(clear[header..].as_chunks::<3>().0)
        .filter(|(a, b)| {
            let brightness = |pixel: &[u8; 3]| pixel.iter().map(|&v| u32::from(v)).sum::<u32>();
            brightness(a) + 20 < brightness(b)
        })
        .count();
    assert!(
        darkened > 50,
        "caster outside view lost its floor shadow ({darkened} pixels)"
    );
}

pub(super) fn check_contact_shadow_limit(gpu: &Offscreen) {
    let mut scene =
        crate::runtime::Runtime::read(&include_bytes!("../../examples/scenes/solar.json")[..])
            .unwrap()
            .state;
    scene.sun = None;
    scene.camera.position = [0., 10., 1.];
    scene.camera.target = [0., -1., 0.];
    let mut distant = scene.objects[0].clone();
    distant.transform.position = [50., 0., 0.];
    for i in 1..128 {
        distant.id = format!("far{i}");
        scene.objects.push(distant.clone());
    }
    let shadow = gpu.render(&scene, Resolution::default());
    distant.id = "last".into();
    scene.objects.push(distant);
    let clear = gpu.render(&scene, Resolution::default());
    assert!(
        shadow != clear,
        "contact shadow must be disabled above 128 objects"
    );
    // With only distant objects, increasing the count cannot change the
    // contact shadow when every footprint is outside the floor view.
    let mark =
        serde_json::from_value(json!({"rgb":[40,200,60],"cast":false,"receive":true})).unwrap();
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .insert("mark".into(), mark);
    let id = scene.objects[0].id.clone();
    scene
        .environment
        .as_mut()
        .unwrap()
        .assignments
        .insert(id, "mark".into());
    let clear_129 = gpu.render(&scene, Resolution::default());
    scene.objects.pop();
    assert!(clear_129 == gpu.render(&scene, Resolution::default()));
}

pub(super) fn check_shadow(gpu: &Offscreen) {
    let request: Value =
        serde_json::from_slice(include_bytes!("../../examples/scenes/solar.json")).unwrap();
    let samples = |x: i32, angle: i32, enabled: bool, caster: bool| {
        let mut input = request.clone();
        let state = &mut input["state"];
        state["camera"]["position"] = json!([0, 14, 1]);
        state["camera"]["target"] = json!([0, -1, 0]);
        state["sun"]["direction"] = json!([x, -1, 0]);
        state["sun"]["shadows"] = json!(enabled);
        state["objects"][0]["transform"]["rotation_degrees"][1] = json!(angle);
        if !caster {
            state["objects"] = json!([]);
            state["environment"]["assignments"] = json!({});
        }
        let scene = crate::runtime::Runtime::read(input.to_string().as_bytes())
            .unwrap()
            .state;
        let ppm = gpu.render(&scene, Resolution::default());
        // Perspective projection onto the ground from (0,14,1), 40 degree vertical FOV.
        [
            (1.5, 0.),
            (-1.5, 0.),
            (1.5, 0.8),
            (-1.5, 0.8),
            (3.5, 0.),
            (0., 2.),
        ]
        .map(|(x, z)| {
            let f = 256. * 226_f64.sqrt() / ((226. - z) * 20_f64.to_radians().tan());
            let u = (384. + f * x) as usize;
            let v = (256. + f * 15. * z / 226_f64.sqrt()) as usize;
            let i = ppm.len() - 768 * 512 * 3 + 3 * (768 * v + u);
            ppm[i..i + 3].iter().map(|&v| v as u32).sum::<u32>()
        })
    };
    let clear = samples(1, 0, false, true);
    assert_eq!(clear, samples(1, 0, true, false));
    for (x, angle, mask) in [(1, 0, 5), (-1, 0, 10), (1, 90, 1)] {
        let pixels = samples(x, angle, true, true);
        eprintln!("angle {angle} light {x} {pixels:?}");
        for i in 0..6 {
            assert!(clear[i] > 40);
            if mask & (1 << i) != 0 {
                assert!(pixels[i] * 2 < clear[i], "{pixels:?} vs {clear:?}");
            } else {
                assert!(pixels[i].abs_diff(clear[i]) < 4, "{pixels:?} vs {clear:?}");
            }
        }
    }
}

pub(super) fn check_slots(gpu: &Offscreen) {
    let mut scene =
        crate::runtime::Runtime::read(&include_bytes!("../../examples/scenes/pyramids.json")[..])
            .unwrap()
            .state;
    scene.sun = Some(crate::runtime::Sun {
        direction: [1., -1., -0.2],
        intensity: 1.,
        color: [1.; 3],
        shadows: true,
    });
    let mut hidden = scene.objects[0].clone();
    hidden.transform.position = [0., 0., 0.];
    hidden.transform.scale = [0.001; 3];
    let mut right = scene.objects.pop().unwrap();
    right.transform.position[2] = -0.5;
    let left = scene.objects.pop().unwrap();
    scene.objects = (0..2050)
        .map(|i| Object {
            model: None,
            from_model: false,
            id: format!("hidden{i}"),
            ..hidden.clone()
        })
        .collect();
    scene.objects[2047] = left;
    scene.objects[2048] = right;
    let blue = serde_json::json!({"floor":true,"palette":{"wall":{"rgb":[56,74,102],"cast":true,"receive":true}},
        "assignments":{scene.objects[2048].id.clone():"wall"}});
    scene.environment = Some(Box::new(serde_json::from_value(blue).unwrap()));
    scene.validate().unwrap();
    for shadows in [true, false] {
        scene.sun.as_mut().unwrap().shadows = shadows;
        let original = gpu.render(&scene, Resolution::default());
        scene.objects.swap(0, 2047);
        scene.objects.swap(1, 2048);
        assert!(
            original == gpu.render(&scene, Resolution::default()),
            "slot remap changed pixels"
        );
        scene.objects.swap(0, 2047);
        scene.objects.swap(1, 2048);
    }

    let bytes = std::fs::read("examples/projects/street/assets/bear.glb").unwrap();
    let (mut actor, _) =
        crate::model::build("actor", crate::import::decode_fixture(&bytes)).unwrap();
    let mut coat = actor.objects.remove(0);
    coat.material = Some(Material::FurShell);
    coat.transform.position = [0., 0., 0.];
    scene.meshes.extend(actor.meshes);
    scene.objects.push(coat);
    scene.sun.as_mut().unwrap().shadows = true;
    scene.validate().unwrap();
    let last = scene.objects.len() - 1;
    let original = gpu.render(&scene, Resolution::default());
    scene.objects.swap(0, last);
    assert!(
        original == gpu.render(&scene, Resolution::default()),
        "fur slot changed pixels"
    );
    scene.objects[0].material = None;
    assert!(
        original != gpu.render(&scene, Resolution::default()),
        "coat not visible"
    );
}

pub(super) fn check_material_precedence(gpu: &Offscreen) {
    let mut scene = super::test_scene();
    scene.objects.truncate(1);
    scene.camera.position = [0., 0., 6.];
    scene.camera.target = [0.; 3];
    scene.objects[0].transform.position = [0.; 3];
    scene.objects[0].transform.scale = [0.5; 3];
    scene.objects[0].material = None;
    scene.environment=Some(Box::new(serde_json::from_value(serde_json::json!({"floor":true,"palette":{"custom":{"rgb":[80,180,210],"cast":true,"receive":true}},"assignments":{scene.objects[0].id.clone():"custom"}})).unwrap()));
    scene.sun = Some(crate::runtime::Sun {
        direction: [1., -1., -0.5],
        color: [1.; 3],
        intensity: 1.,
        shadows: true,
    });
    let expected = gpu.render(&scene, Resolution::default());
    scene.objects[0].material = Some(Material::Panel);
    assert!(
        expected == gpu.render(&scene, Resolution::default()),
        "the palette lost precedence over the named material"
    );
    scene.objects[0].material = None;
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("custom")
        .unwrap()
        .cast = false;
    let no_cast = gpu.render(&scene, Resolution::default());
    assert!(
        no_cast != expected,
        "cast=false did not change floor shadow"
    );
    scene.sun.as_mut().unwrap().shadows = false;
    assert!(
        no_cast == gpu.render(&scene, Resolution::default()),
        "disabling depth shadows should match cast=false"
    );
    scene.sun = None;
    let fallback = gpu.render(&scene, Resolution::default());
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("custom")
        .unwrap()
        .cast = true;
    assert!(
        fallback != gpu.render(&scene, Resolution::default()),
        "cast=false did not change the contact shadow"
    );
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("custom")
        .unwrap()
        .cast = false;
}

pub(super) fn check_local_material_coordinates_and_receiving(gpu: &Offscreen) {
    let mut scene = super::test_scene();
    scene.objects.truncate(1);
    scene.meshes.clear();
    scene.objects[0].transform.position = [0.; 3];
    scene.objects[0].transform.scale = [0.5; 3];
    scene.objects[0].material = None;
    scene.camera.position = [0., 0., 6.];
    scene.camera.target = [0.; 3];
    let id = scene.objects[0].id.clone();
    scene.environment=Some(Box::new(serde_json::from_value(json!({"floor":false,"palette":{"surface":{"rgb":[50,120,180],"cast":true,"receive":true,"layers":[{"type":"checker","scale":[5,3],"factor":0.25}]}},"assignments":{id:"surface"}})).unwrap()));
    let original = gpu.render(&scene, Resolution::default());
    let finish = scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("surface")
        .unwrap();
    let checker = std::mem::take(&mut finish.layers);
    assert!(
        original != gpu.render(&scene, Resolution::default()),
        "UV checker did not change pixels"
    );
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("surface")
        .unwrap()
        .layers = checker;
    scene.objects[0].transform.position = [4., 0., 2.];
    scene.camera.position = [4., 0., 8.];
    scene.camera.target = [4., 0., 2.];
    assert!(
        original == gpu.render(&scene, Resolution::default()),
        "UV material changed after translation"
    );
    scene.objects[0].transform.position = [0.; 3];
    scene.camera.position = [0., 0., 6.];
    scene.camera.target = [0.; 3];
    let finish = scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("surface")
        .unwrap();
    finish.layers=serde_json::from_value(json!([{"type":"band","space":"world_xz","axis":0,"center":0,"half_width":0.15,"rgb":[240,30,20]}])).unwrap();
    finish.unlit = true;
    let original = gpu.render(&scene, Resolution::default());
    let ppm_header = b"P6\n768 512\n255\n";
    let center = ppm_header.len() + 3 * (256 * 768 + 384);
    assert_eq!(
        &original[center..center + 3],
        &[240, 30, 20],
        "band lost material-wide unlit"
    );
    scene.objects[0].transform.position = [4., 0., 2.];
    scene.camera.position = [4., 0., 8.];
    scene.camera.target = [4., 0., 2.];
    assert!(
        original != gpu.render(&scene, Resolution::default()),
        "explicit world coordinates ignored"
    );

    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("surface")
        .unwrap()
        .unlit = false;
    scene.objects[0].transform.position = [0.; 3];
    scene.camera.position = [0., 4., 6.];
    scene.camera.target = [0., -0.5, 0.];
    scene.meshes.push(serde_json::from_value(json!({"id":"receiver","triangles":[[[-4,0,-4],[4,0,4],[4,0,-4]],[[-4,0,-4],[-4,0,4],[4,0,4]]]})).unwrap());
    let mut receiver = scene.objects[0].clone();
    receiver.id = "receiver".into();
    receiver.mesh = Some("receiver".into());
    receiver.transform.position = [0., -1., 0.];
    receiver.transform.scale = [1.; 3];
    scene.objects.push(receiver);
    let env = scene.environment.as_mut().unwrap();
    env.palette.insert(
        "receiver".into(),
        serde_json::from_value(json!({"rgb":[220,220,220],"cast":false,"receive":true})).unwrap(),
    );
    env.assignments.insert("receiver".into(), "receiver".into());
    scene.sun = Some(crate::runtime::Sun {
        direction: [1., -1., 0.],
        intensity: 1.,
        color: [1.; 3],
        shadows: true,
    });
    scene.validate().unwrap();
    let shadowed = gpu.render(&scene, Resolution::default());
    scene
        .environment
        .as_mut()
        .unwrap()
        .palette
        .get_mut("receiver")
        .unwrap()
        .receive = false;
    let clear = gpu.render(&scene, Resolution::default());
    let header = b"P6\n768 512\n255\n";
    let mut darker = 0;
    for (a, b) in shadowed[header.len()..]
        .as_chunks::<3>()
        .0
        .iter()
        .zip(clear[header.len()..].as_chunks::<3>().0.iter())
    {
        if a.iter().map(|&v| v as u32).sum::<u32>() + 80 < b.iter().map(|&v| v as u32).sum::<u32>()
        {
            darker += 1;
        }
    }
    assert!(
        darker > 50,
        "receive flag did not remove semantic shadow pixels"
    );
}

/// Declared text reaches the pixels, over geometry, and only while shown.
pub(super) fn check_text(gpu: &Offscreen) {
    let mut scene = super::test_scene();
    scene.objects.truncate(1);
    scene.camera.position = [0., 0., 6.];
    scene.camera.target = [0.; 3];
    scene.objects[0].transform.position = [0.; 3];
    let size = Resolution::default();
    let clear = gpu.render(&scene, size);
    scene.shown = vec![
        serde_json::from_value(
            json!({"text":"ÁÇÃO","position":[0.5,0.5],"size":4,"color":[255,0,255]}),
        )
        .unwrap(),
    ];
    let written = gpu.render(&scene, size);
    let header = b"P6\n768 512\n255\n".len();
    let magenta = |frame: &[u8]| {
        frame[header..]
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|&&pixel| pixel == [255, 0, 255])
            .count()
    };
    assert_eq!(magenta(&clear), 0);
    assert!(magenta(&written) > 500, "text is missing from the frame");
    // The top of the frame is untouched: text sits where it was declared.
    assert_eq!(
        &written[..header + 768 * 3 * 100],
        &clear[..header + 768 * 3 * 100]
    );
}

/// Exact texel colors, upright UVs and a visible reverse side.
pub(super) fn check_texture(gpu: &Offscreen) {
    let bytes = include_bytes!("../../examples/projects/textured/assets/quad.glb");
    let (mut scene, _) = crate::model::build("quad", crate::import::decode_fixture(bytes)).unwrap();
    scene.camera.position = [0., 0., 3.2];
    // A head-on light whose diffuse plus ambient adds to one.
    scene.sun = Some(crate::runtime::Sun {
        direction: [0., 0., -1.],
        color: [1.; 3],
        intensity: 0.82,
        shadows: false,
    });
    let size = Resolution::default();
    let header = b"P6\n768 512\n255\n".len();
    let quadrants = |frame: &[u8]| {
        [(324, 196), (444, 196), (324, 316), (444, 316)].map(|(x, y): (usize, usize)| {
            let at = header + (y * 768 + x) * 3;
            [frame[at], frame[at + 1], frame[at + 2]]
        })
    };
    let near = |seen: [[u8; 3]; 4], wanted: [[u8; 3]; 4]| {
        assert!(
            seen.iter()
                .flatten()
                .zip(wanted.iter().flatten())
                .all(|(&a, &b)| a.abs_diff(b) <= 1),
            "{seen:?} instead of {wanted:?}"
        );
    };
    let (red, green) = ([220, 40, 40], [40, 200, 60]);
    let (blue, white) = ([40, 70, 220], [235, 235, 235]);
    near(
        quadrants(&gpu.render(&scene, size)),
        [red, green, blue, white],
    );
    // From behind the image is mirrored; without the reverse side it is culled.
    scene.camera.position = [0., 0., -3.2];
    scene.sun.as_mut().unwrap().direction = [0., 0., 1.];
    near(
        quadrants(&gpu.render(&scene, size)),
        [green, red, white, blue],
    );
    // UVs moved one tile away show what each wrap mode does outside 0..1.
    scene.camera.position = [0., 0., 3.2];
    scene.sun.as_mut().unwrap().direction = [0., 0., -1.];
    let primitive = std::sync::Arc::make_mut(scene.meshes[0].primitive.as_mut().unwrap());
    for vertex in &mut primitive.vertices {
        vertex[3] += 1.;
        vertex[7] += 1.;
    }
    let original = primitive.texture.clone().unwrap();
    for (mode, wanted) in [
        (0, [red, green, blue, white]),
        (1, [white; 4]),
        (2, [white, blue, green, red]),
    ] {
        let primitive = std::sync::Arc::make_mut(scene.meshes[0].primitive.as_mut().unwrap());
        primitive.texture = Some(std::sync::Arc::new(crate::model::Texture {
            width: original.width,
            height: original.height,
            wrap: [mode; 2],
            rgba: original.rgba.clone(),
        }));
        near(quadrants(&gpu.render(&scene, size)), wanted);
    }
    scene.sun.as_mut().unwrap().direction = [0., 0., 1.];
    // One-texel checkers seen from afar average to grey instead of sparkling.
    scene.camera.position = [0., 0., -70.];
    let primitive = std::sync::Arc::make_mut(scene.meshes[0].primitive.as_mut().unwrap());
    primitive.texture = Some(std::sync::Arc::new(crate::model::Texture {
        width: 64,
        height: 64,
        wrap: [0; 2],
        rgba: (0..64 * 64)
            .flat_map(|i| {
                let v = if (i + i / 64) % 2 == 0 { 0 } else { 254 };
                [v, v, v, 255]
            })
            .collect(),
    }));
    let frame = gpu.render(&scene, size);
    for (x, y) in (380..388).flat_map(|x| (252..260).map(move |y| (x, y))) {
        let seen = frame[header + (y * 768 + x) * 3];
        assert!(seen.abs_diff(127) <= 2, "{seen} at {x},{y}");
    }
    check_cutout(gpu, scene);
}

/// Texels under the threshold vanish from the color pass and cast no shadow.
fn check_cutout(gpu: &Offscreen, mut scene: State) {
    scene.camera.position = [0., 0., 3.2];
    scene.sun = Some(crate::runtime::Sun {
        direction: [0., -1., -1.],
        color: [1.; 3],
        intensity: 1.,
        shadows: true,
    });
    let empty = {
        let mut empty = scene.clone();
        empty.objects[0].transform.position = [1000., 0., 0.];
        gpu.render(&empty, Resolution::default())
    };
    let frame = |scene: &mut State, alpha: u8, cutoff: u8| {
        let primitive = std::sync::Arc::make_mut(scene.meshes[0].primitive.as_mut().unwrap());
        primitive.cutoff = cutoff;
        primitive.texture = Some(std::sync::Arc::new(crate::model::Texture {
            width: 1,
            height: 1,
            wrap: [0; 2],
            rgba: vec![200, 200, 200, alpha],
        }));
        gpu.render(scene, Resolution::default())
    };
    let opaque = frame(&mut scene, 0, 0);
    assert_ne!(opaque, empty, "an opaque material ignores texel alpha");
    assert_eq!(frame(&mut scene, 128, 128), opaque);
    assert_eq!(
        frame(&mut scene, 127, 128),
        empty,
        "a cut texel left pixels or shadow"
    );
}

pub(super) fn check_linear(gpu: &Offscreen) {
    let bytes = include_bytes!("../../examples/projects/textured/assets/quad.glb");
    let (mut scene, _) = crate::model::build("quad", crate::import::decode_fixture(bytes)).unwrap();
    scene.camera.position = [0., 0., 3.2];
    scene.sun = Some(crate::runtime::Sun {
        direction: [0., 0., -1.],
        color: [1.; 3],
        intensity: 0.82,
        shadows: false,
    });
    let red = |state: &State| {
        let frame = gpu.render(state, Resolution::default());
        let at = b"P6\n768 512\n255\n".len() + (196 * 768 + 324) * 3;
        [frame[at], frame[at + 1], frame[at + 2]]
    };
    let near = |seen: [u8; 3], wanted: [u8; 3]| {
        assert!(
            seen.iter().zip(wanted).all(|(&a, b)| a.abs_diff(b) <= 1),
            "{seen:?} instead of {wanted:?}"
        );
    };
    // Under a total light of one the conversion cancels out.
    scene.color_space = Some(crate::runtime::ColorSpace::Linear);
    near(red(&scene), [220, 40, 40]);
    // Under half the light the stored color is not halved: the light is.
    scene.sun.as_mut().unwrap().intensity = 0.32;
    near(red(&scene), [161, 27, 27]);
    scene.color_space = None;
    near(red(&scene), [110, 20, 20]);
    // A black and white checker seen from afar: half the light, not half the bytes.
    scene.sun.as_mut().unwrap().intensity = 0.82;
    scene.camera.position = [0., 0., 70.];
    let primitive = std::sync::Arc::make_mut(scene.meshes[0].primitive.as_mut().unwrap());
    primitive.texture = Some(std::sync::Arc::new(crate::model::Texture {
        width: 64,
        height: 64,
        wrap: [0; 2],
        rgba: (0..64 * 64)
            .flat_map(|i| {
                let v = if (i + i / 64) % 2 == 0 { 0 } else { 255 };
                [v, v, v, 255]
            })
            .collect(),
    }));
    let center = |state: &State| {
        let frame = gpu.render(state, Resolution::default());
        frame[b"P6\n768 512\n255\n".len() + (256 * 768 + 384) * 3]
    };
    assert!(center(&scene).abs_diff(128) <= 2, "{}", center(&scene));
    scene.color_space = Some(crate::runtime::ColorSpace::Linear);
    assert!(center(&scene).abs_diff(188) <= 2, "{}", center(&scene));
}
