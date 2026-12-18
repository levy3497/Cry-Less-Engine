use miniquad::*;
use std::{ffi::CStr, io::Write};

struct Probe {
    gpu: Box<dyn RenderingBackend>,
    pipeline: Pipeline,
    mesh: Bindings,
    frame: u32,
}

fn setup() -> Box<dyn EventHandler> {
    let mut gpu = window::new_rendering_backend();
    let coords: [[f32; 2]; 4] = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]];
    let mesh = Bindings {
        vertex_buffers: vec![gpu.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&coords),
        )],
        index_buffer: gpu.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&[0u16, 1, 2, 2, 1, 3]),
        ),
        images: vec![gpu.new_texture_from_rgba8(2, 1, &[255, 64, 0, 255, 0, 192, 255, 255])],
    };
    let shader = gpu
        .new_shader(
            ShaderSource::Glsl {
                vertex: "#version 110\nattribute vec2 p; varying vec2 uv;
            void main(){ uv=p*0.5+0.5; gl_Position=vec4(p*0.5,0.,1.); }",
                fragment: "#version 110\nvarying vec2 uv; uniform sampler2D paint;
            void main(){ gl_FragColor=texture2D(paint,uv); }",
            },
            ShaderMeta {
                images: vec!["paint".into()],
                uniforms: UniformBlockLayout { uniforms: vec![] },
            },
        )
        .unwrap();
    let pipeline = gpu.new_pipeline(
        &[BufferLayout::default()],
        &[VertexAttribute::new("p", VertexFormat::Float2)],
        shader,
        Default::default(),
    );
    Box::new(Probe {
        gpu,
        pipeline,
        mesh,
        frame: 0,
    })
}

impl EventHandler for Probe {
    fn update(&mut self) {}
    fn draw(&mut self) {
        self.gpu
            .begin_default_pass(PassAction::clear_color(0., 0., 0., 1.));
        self.gpu.apply_pipeline(&self.pipeline);
        self.gpu.apply_bindings(&self.mesh);
        self.gpu.draw(0, 6, 1);
        self.gpu.end_render_pass();
        self.gpu.commit_frame();
        self.frame += 1;
        if self.frame == 3 {
            let (w, h) = window::screen_size();
            let (w, h) = (w as usize, h as usize);
            let mut pixels = vec![0u8; w * h * 4];
            // OpenGL context is current on the draw thread. RGBA8 rows are 4-byte aligned.
            unsafe {
                let renderer = gl::glGetString(0x1F01);
                assert!(!renderer.is_null());
                println!("renderer={:?}", CStr::from_ptr(renderer.cast()));
                gl::glReadPixels(
                    0,
                    0,
                    w as i32,
                    h as i32,
                    gl::GL_RGBA,
                    gl::GL_UNSIGNED_BYTE,
                    pixels.as_mut_ptr().cast(),
                );
                assert_eq!(gl::glGetError(), 0);
            }
            let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
            for row in pixels.chunks_exact(w * 4).rev() {
                for p in row.chunks_exact(4) {
                    ppm.write_all(&p[..3]).unwrap();
                }
            }
            std::fs::write("frame.ppm", &ppm).unwrap();
            let pixel = |x, y| &pixels[(y * w + x) * 4..(y * w + x) * 4 + 3];
            let (bg, l, r) = (
                pixel(0, 0),
                pixel(w * 3 / 8, h / 2),
                pixel(w * 5 / 8, h / 2),
            );
            println!("frame=3 size={w}x{h} bg={bg:?} left={l:?} right={r:?}");
            assert!(bg == [0, 0, 0] && l[0] > 200 && r[2] > 200 && l[2] < 50 && r[0] < 50);
            window::quit();
        }
    }
}

fn main() {
    miniquad::start(
        conf::Conf {
            window_title: "Cry Less T0.2".into(),
            window_width: 256,
            window_height: 192,
            window_resizable: false,
            ..Default::default()
        },
        setup,
    );
}
