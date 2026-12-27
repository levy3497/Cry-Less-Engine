//! Draws what egui painted over the finished frame: the lines of `Text`, and
//! the menus that it left in `World::ui`.

use crate::{Text, World};
use egui::{ClippedPrimitive, TextureId, TexturesDelta};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};

pub(crate) struct Menus {
    renderer: Renderer,
    /// Textures that the last frame may still use.
    old: Vec<TextureId>,
}

/// One frame of menus, ready to draw.
pub(crate) struct Ready(Vec<ClippedPrimitive>, ScreenDescriptor);

impl Menus {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let options = RendererOptions {
            // Shares the scene pass.
            depth_stencil_format: Some(super::DEPTH),
            // Colors are drawn exactly as written.
            dithering: false,
            ..Default::default()
        };
        Self {
            renderer: Renderer::new(device, format, options),
            old: vec![],
        }
    }

    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &World,
        (width, height): (u32, u32),
        encoder: &mut wgpu::CommandEncoder,
    ) -> Ready {
        let textures = world.parts.ui.take_textures();
        let (shapes, pixels_per_point) = world.parts.ui.shapes(height);
        let screen = ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point,
        };
        self.upload(device, queue, encoder, textures, shapes, screen)
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        mut textures: TexturesDelta,
        shapes: Vec<ClippedPrimitive>,
        screen: ScreenDescriptor,
    ) -> Ready {
        for id in self.old.drain(..) {
            self.renderer.free_texture(&id);
        }
        for (id, changes) in textures.set.drain() {
            for change in changes {
                self.renderer.update_texture(device, queue, id, &change);
            }
        }
        self.old.extend(textures.free.drain());
        // Only paint callbacks return commands, and games cannot make them.
        self.renderer
            .update_buffers(device, queue, encoder, &shapes, &screen);
        Ready(shapes, screen)
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'static>, Ready(shapes, screen): &Ready) {
        self.renderer.render(pass, shapes, screen);
    }
}

/// The lines of `Text`, under the menus, with fonts of their own: they show
/// before the first step and in a game without menus.
pub(crate) struct Texts {
    painter: Menus,
    context: egui::Context,
    shown: (Vec<Text>, (u32, u32)),
    ready: Option<Ready>,
}

impl Texts {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            painter: Menus::new(device, format),
            context: Default::default(),
            shown: Default::default(),
            ready: None,
        }
    }

    /// Lays out again only when the lines or the frame size change.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        lines: Vec<Text>,
        fonts: &[&'static [u8]],
        size: (u32, u32),
        encoder: &mut wgpu::CommandEncoder,
    ) {
        if self.shown.0 == lines && self.shown.1 == size {
            return;
        }
        let (_, output) = crate::text::paint(&self.context, fonts, &lines, size);
        let scale = output.pixels_per_point;
        let shapes = self.context.tessellate(output.shapes, scale);
        let screen = ScreenDescriptor {
            size_in_pixels: [size.0, size.1],
            pixels_per_point: scale,
        };
        let textures = output.textures_delta;
        let painter = &mut self.painter;
        self.ready = Some(painter.upload(device, queue, encoder, textures, shapes, screen));
        self.shown = (lines, size);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(ready) = &self.ready {
            self.painter.draw(pass, ready);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Camera2Image;
    use super::super::tests::decode;
    use crate::*;
    use egui::Color32;

    /// Pixels of a widget in `describe`: left, top, width and height.
    fn rect(g: &mut Game, label: &str) -> [usize; 4] {
        let seen = g.handle(&json!({"op":"describe"}));
        let ui = seen["ui"].as_array().unwrap();
        let found = ui
            .iter()
            .find(|e| e["label"] == label || e["value"] == label);
        serde_json::from_value(found.unwrap()["rect"].clone()).unwrap()
    }

    struct Frame(Vec<u8>, usize);

    impl Frame {
        fn new(camera: &mut Camera2Image, g: &Game, (width, height): (u32, u32)) -> Self {
            let png = camera.png(&g.world, width, height, &[]).unwrap();
            Self(decode(png), width as usize)
        }

        fn at(&self, x: usize, y: usize) -> [u8; 3] {
            let i = (y * self.1 + x) * 4;
            [self.0[i], self.0[i + 1], self.0[i + 2]]
        }

        /// How many pixels inside a rectangle are light.
        fn ink(&self, [x, y, w, h]: [usize; 4]) -> usize {
            let all = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y)));
            all.filter(|&(x, y)| self.at(x, y)[1] > 128).count()
        }
    }

    const RED: [u8; 3] = [200, 0, 0];

    fn step(g: &mut Game, n: u64) {
        assert!(g.handle(&json!({"op":"step","n":n}))["error"].is_null());
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_menu_stays_in_the_shot_after_the_draw_was_timed() {
        let mut g = Game::new().tick(|w| {
            egui::Area::new(egui::Id::unique("menu")).show(&w.ui(), |ui| {
                let button = egui::Button::new("Jogar").fill(Color32::from_rgb(200, 0, 0));
                ui.add_sized([200.0, 60.0], button.stroke(egui::Stroke::NONE));
            });
        });
        step(&mut g, 30);
        assert!(g.handle(&json!({"op":"draw_time"}))["error"].is_null());
        let path = std::env::temp_dir().join(format!("cryless-menu-{}.png", std::process::id()));
        assert!(g.handle(&json!({"op":"shot","path":path}))["error"].is_null());
        let frame = Frame(decode(std::fs::read(&path).unwrap()), FRAME.0 as usize);
        std::fs::remove_file(path).unwrap();
        let [x, y, ..] = rect(&mut g, "Jogar");
        assert_eq!(frame.at(x + 6, y + 6), RED);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_menu_is_drawn_where_describe_says_even_after_many_steps() {
        let mut g = Game::new()
            .setup(|w| w.sky.background = [0.0, 0.0, 1.0])
            .tick(|w| {
                let tick = w.tick();
                let ui = w.ui();
                let area = |name: &str, at| egui::Area::new(egui::Id::unique(name)).fixed_pos(at);
                area("button", [100.0, 100.0]).show(&ui, |ui| {
                    let button = egui::Button::new("Jogar").fill(Color32::from_rgb(200, 0, 0));
                    ui.add_sized([200.0, 60.0], button.stroke(egui::Stroke::NONE));
                });
                // New letters change the font texture in later steps.
                let text = if tick < 50 { "ab" } else { "ação" };
                area("text", [500.0, 300.0]).show(&ui, |ui| {
                    let text = egui::RichText::new(text).size(40.0);
                    ui.label(text.color(Color32::WHITE));
                });
            });
        step(&mut g, 100);
        let mut camera = Camera2Image::new().unwrap();
        let background = [0, 0, 255];
        let [x, y, w, h] = rect(&mut g, "Jogar");
        let text = rect(&mut g, "ação");
        let frame = Frame::new(&mut camera, &g, FRAME);
        for (x, y) in [(x + 6, y + 6), (x + w - 7, y + h - 7)] {
            assert_eq!(frame.at(x, y), RED);
        }
        for (x, y) in [(x - 4, y + 9), (x + w + 4, y + 9), (x + 9, y + h + 4)] {
            assert_eq!(frame.at(x, y), background);
        }
        let ink = frame.ink(text);
        let area = text[2] * text[3];
        // Letters, and not a block without its texture.
        assert!((area / 20..area / 2).contains(&ink), "{ink} of {area}");

        // Nothing is left to upload, and the menu stays.
        step(&mut g, 1);
        assert_eq!(Frame::new(&mut camera, &g, FRAME).ink(text), ink);
        // A larger image has a larger menu.
        let double = Frame::new(&mut camera, &g, (1920, 1080));
        assert_eq!(double.at(2 * x + 12, 2 * y + 12), RED);
        assert_eq!(double.at(2 * (x + w) + 8, 2 * y + 18), background);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn an_image_is_drawn_and_can_be_dropped() {
        let mut held = None;
        let mut g = Game::new().tick(move |w| {
            let ui = w.ui();
            if w.tick() == 1 {
                let image = egui::ColorImage::filled([4, 4], Color32::from_rgb(200, 0, 0));
                held = Some(ui.load_texture("red", image, Default::default()));
            }
            if let Some(texture) = &held {
                egui::Area::new(egui::Id::unique("image"))
                    .fixed_pos([100.0, 100.0])
                    .show(&ui, |ui| ui.image((texture.id(), egui::vec2(50.0, 50.0))));
            }
            // Shown for the last time and dropped in the same step.
            if w.tick() == 21 {
                held = None;
            }
        });
        let mut camera = Camera2Image::new().unwrap();
        // An area fades in during the first steps.
        for (steps, shown) in [(20, true), (1, true), (1, false), (1, false)] {
            step(&mut g, steps);
            let frame = Frame::new(&mut camera, &g, FRAME);
            assert_eq!(frame.at(125, 125) == RED, shown, "{}", g.world.tick());
        }
    }
}
