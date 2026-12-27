//! The game's surface shaders, `World::load_surface`: put together with the engine's
//! object shader and checked without a GPU.

use crate::World;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wgpu::naga;

/// A shader of `World::load_surface`. Load the same ones in the same order in `setup`:
/// saves keep the handle, not the code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Surface(pub usize);

/// Draws a `Shape` or a `Model` with a shader of the game, which reads `values`. It
/// takes the place of `Pattern::Checker` and `Grid`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Surfaced {
    pub surface: Surface,
    #[serde(default)]
    pub values: [f32; 4],
}

pub(crate) struct Loaded {
    pub code: String,
    /// Why it does not compile; what has it is then drawn without it.
    pub error: Option<String>,
    /// It has a `displace`: what it draws may leave its bounds.
    pub moves: bool,
    /// It reads the time, so its shadows change while nothing else does.
    pub timed: bool,
}

/// Whether the game's code has a function of this name.
fn defines(code: &str, name: &str) -> bool {
    let name = format!("fn {name}(");
    let mut lines = code.lines().map(|l| l.split("//").next().unwrap_or(l));
    lines.any(|line| line.contains(&name))
}

/// The object shader with the game's functions in place of the engine's. The game's
/// part goes first, so that the lines an error tells are the game's own.
pub(crate) fn whole(own: &str, engine: &str) -> String {
    let kept = engine.lines().filter(|line| {
        let hook = line.ends_with("// hook");
        !hook
            || !["surface", "displace"]
                .iter()
                .any(|name| line.starts_with(&format!("fn {name}(")) && defines(own, name))
    });
    let kept: Vec<&str> = kept.collect();
    format!("{own}\n{}", kept.join("\n"))
}

fn check(own: &str) -> Result<(), String> {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    if !defines(own, "surface") && !defines(own, "displace") {
        return Err("a surface defines `fn surface` or `fn displace`".into());
    }
    let parse = |code: &str| naga::front::wgsl::parse_str(code).map_err(|e| e.emit_to_string(code));
    let engine = include_str!("render.wgsl");
    let code = whole(own, engine);
    let module = parse(&code)?;
    Validator::new(ValidationFlags::all(), Capabilities::MULTISAMPLED_SHADING)
        .validate(&module)
        .map_err(|e| e.emit_to_string(&code))?;
    let added = |m: &naga::Module| {
        let bound = m.global_variables.iter();
        let bound = bound.filter(|(_, v)| v.binding.is_some()).count();
        (bound, m.overrides.len(), m.entry_points.len())
    };
    if added(&module) != added(&parse(engine)?) {
        return Err("a surface cannot have `@binding`, `override` or entry points".into());
    }
    Ok(())
}

impl World {
    /// A surface of the game's own, in WGSL, for `Surfaced`. It defines one or both of
    /// `fn surface(at: Point, base: Surface) -> Surface`, run for each pixel before the
    /// light, and `fn displace(at: Point) -> vec3f`, which moves each vertex, in metres
    /// of the world. One that does not compile is not used, and `describe` warns.
    pub fn load_surface(&mut self, wgsl: &str) -> Surface {
        self.surfaces.push(Arc::new(Loaded {
            code: wgsl.to_owned(),
            error: check(wgsl).err(),
            moves: defines(wgsl, "displace"),
            timed: wgsl.contains("time"),
        }));
        Surface(self.surfaces.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Surfaced, check};
    use crate::render::tests::{FRONT, look, world};
    use crate::{Color, Game, Opacity, Pos, Shape, World};
    use serde_json::json;

    const GREEN: &str = "fn surface(at: Point, base: Surface) -> Surface {
        var s = base;
        s.color = vec3f(0.0);
        s.glow = vec3f(0.0, at.values.x, 0.0);
        return s;
    }";

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_ready_looks_change_how_the_light_answers() {
        let drawn = |look_of: &str| {
            let code =
                format!("fn surface(at: Point, base: Surface) -> Surface {{ return {look_of}; }}");
            let world = front(|w| {
                // The sun behind the box, as it is for a leaf lit from behind.
                w.sky.sun = [0.0, 0.6, -1.0];
                let surface = w.load_surface(&code);
                let values = [0.0; 4];
                w.spawn((
                    Pos::default(),
                    Shape::Box([1.0, 1.0, 0.05]),
                    Color([0.3, 0.8, 0.3]),
                    Surfaced { surface, values },
                ));
            });
            look(&world, [[50, 50]])[0][1]
        };
        let plain = drawn("base");
        let leaf = drawn("as_leaf(at, base)");
        assert!(leaf > plain.saturating_add(30), "{plain} {leaf}");
        // Each of them compiles.
        for code in [
            "as_water(at, base)",
            "as_skin(at, base)",
            "as_cloth(at, base)",
        ] {
            assert!(drawn(code) > 0, "{code}");
        }
    }

    fn front(setup: impl FnOnce(&mut World)) -> World {
        world(|w| {
            (w.camera.eye, w.camera.target) = (FRONT, [0.0; 3]);
            setup(w);
        })
    }

    #[test]
    fn a_broken_surface_is_told_and_one_that_compiles_is_not() {
        let mut g = Game::new().setup(|w| {
            w.load_surface(GREEN);
            w.load_surface("fn surface() {}");
        });
        let told = g.handle(&json!({"op": "describe"}))["warnings"].to_string();
        assert!(told.contains("bad_surface"), "{told}");
        assert!(told.contains("\"surface\":1"), "{told}");
        assert!(!told.contains("\"surface\":0"), "{told}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_surface_draws_and_moves_shapes_and_models_and_their_shadows() {
        let drawn = |code: &str, clear: Option<Opacity>, model: bool| {
            let world = front(|w| {
                let surface = w.load_surface(code);
                let values = [1.0, 0.0, 0.0, 0.0];
                let own = Surfaced { surface, values };
                let color = Color([1.0, 0.0, 0.0]);
                let id = if model {
                    let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
                    w.spawn((Pos([0.0, -0.5, 0.0]), model, color, own))
                } else {
                    w.spawn((Pos::default(), Shape::Box([1.0; 3]), color, own))
                };
                if let Some(clear) = clear {
                    w.set(id, clear);
                }
            });
            look(&world, [[50, 50], [72, 50]])
        };
        let green = |p: [u8; 3]| p[1] > 200 && p[0] < 60;
        let [middle, side] = drawn(GREEN, None, false);
        assert!(green(middle) && !green(side), "{middle:?} {side:?}");
        // Moved a metre to the side, about 22 pixels.
        let moved =
            format!("{GREEN} fn displace(at: Point) -> vec3f {{ return vec3f(1.0, 0.0, 0.0); }}");
        let [middle, side] = drawn(&moved, None, false);
        assert!(!green(middle) && green(side), "{middle:?} {side:?}");
        let gone = GREEN.replace("return s;", "s.alpha = 0.0; return s;");
        assert!(!green(drawn(&gone, None, false)[0]));
        let half = drawn(GREEN, Some(Opacity(0.5)), false)[0];
        assert!(half[1] > 60 && half[1] < 250, "{half:?}");
        // A broken one is not used: the box keeps its red.
        let [middle, _] = drawn("fn surface() {}", None, false);
        assert!(middle[0] > middle[1], "{middle:?}");
        let close = front(|w| {
            let surface = w.load_surface(GREEN);
            let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
            let own = Surfaced {
                surface,
                values: [1.0; 4],
            };
            w.camera.eye = [0.0, 1.0, 3.0];
            w.spawn((Pos::default(), model, own));
        });
        let seen = crate::render::tests::decode(
            crate::render::Camera2Image::new()
                .unwrap()
                .png(&close, 101, 101, &[])
                .unwrap(),
        );
        assert!(seen.chunks(4).any(|p| green([p[0], p[1], p[2]])));

        // The other formats and samples have pipelines of their own.
        for msaa in [false, true] {
            let world = front(|w| {
                (w.sky.exposure, w.sky.msaa) = (1.0, msaa);
                let surface = w.load_surface(GREEN);
                let own = Surfaced {
                    surface,
                    values: [0.5; 4],
                };
                w.spawn((Pos::default(), Shape::Box([1.0; 3]), own));
            });
            let [middle] = look(&world, [[50, 50]]);
            assert!(
                middle[1] > middle[0].saturating_add(40),
                "{msaa}: {middle:?}"
            );
        }

        // The shadow goes where the vertices go.
        let floor = |shift: f32| {
            let world = world(|w| {
                // Under the roof, or it would be in the way.
                (w.camera.eye, w.camera.target) = ([0.0, 3.0, -8.0], [0.0; 3]);
                w.sky.sun = [0.0, 1.0, 0.0];
                let surface = w.load_surface(
                    "fn displace(at: Point) -> vec3f {{ return vec3f(at.values.x, 0.0, 0.0); }}",
                );
                let own = Surfaced {
                    surface,
                    values: [shift, 0.0, 0.0, 0.0],
                };
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                w.spawn((Pos([0.0, 4.0, 0.0]), Shape::Box([2.0, 0.2, 2.0]), own));
            });
            look(&world, [[50, 50]])[0]
        };
        // The roof leaves the middle of the view, and its shadow with it.
        assert!(
            floor(6.0)[1] > floor(0.0)[1].saturating_add(30),
            "{:?} {:?}",
            floor(6.0),
            floor(0.0)
        );
    }

    #[test]
    fn a_surface_is_checked_and_the_error_tells_its_own_line() {
        let good = "fn surface(at: Point, base: Surface) -> Surface {\n    var s = base;\n    \
                    s.color = vec3f(at.uv, at.time);\n    return s;\n}";
        assert_eq!(check(good), Ok(()));
        let moved = "fn displace(at: Point) -> vec3f { return at.normal * at.values.x; }";
        assert_eq!(check(moved), Ok(()));
        assert_eq!(check(&format!("{good}\n{moved}")), Ok(()));
        for (bad, why) in [
            (good.replace("at.uv", "nothing"), "nothing"),
            (good.replace("fn surface", "fn other"), "defines"),
            (format!("{good} override x: f32;"), "`override`"),
            (
                format!("{good} @group(2) @binding(9) var t: texture_2d<f32>;"),
                "`@binding`",
            ),
        ] {
            let error = check(&bad).unwrap_err();
            assert!(error.contains(why), "{bad}: {error}");
        }
        let error = check(&good.replace("at.uv", "nothing")).unwrap_err();
        assert!(error.contains("wgsl:3:"), "{error}");
    }
}
