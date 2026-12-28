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

/// Draws a `Shape`, a `Model` or `Particles` with a shader of the game, which reads
/// `values`. It takes the place of `Pattern::Checker` and `Grid`.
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

/// The functions of the engine's shader that a game's take the place of.
const HOOKS: [&str; 4] = ["surface", "displace", "relight", "particle"];

/// Whether the game's code has a function of this name.
fn defines(code: &str, name: &str) -> bool {
    let mut lines = code.lines().map(|l| l.split("//").next().unwrap_or(l));
    lines.any(|line| {
        let mut after = line.split("fn ").skip(1);
        after.any(|rest| {
            let rest = rest.trim_start().strip_prefix(name);
            rest.is_some_and(|rest| rest.trim_start().starts_with('('))
        })
    })
}

/// What of the engine's shader a surface of the game may use: `Point`, `Surface`
/// and the ready looks. The rest may change at any time.
fn public(engine: &str) -> &str {
    let from = engine.find("// What a surface of the game reads");
    let to = engine.find("// The game's `fn` takes the place");
    &engine[from.expect("start of the public part")..to.expect("its end")]
}

/// The game's code with its functions that have the name of one of the engine's
/// renamed, so that a new one of ours does not break a game.
// shortcut: functions only; a game `struct` or `const` named as one of ours still
// fails to compile. Rename those too if one ever does.
fn apart(own: &str, engine: &str) -> String {
    let ours = engine.lines().filter(|line| !line.ends_with("// hook"));
    let mut own = own.to_owned();
    for name in ours.filter_map(|line| line.split_once("fn ")?.1.split_once('(')) {
        if defines(&own, name.0) {
            own = renamed(&own, name.0);
        }
    }
    own
}

/// `code` with each use of the function `name` as `game_name`.
fn renamed(code: &str, name: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let mut out = String::with_capacity(code.len());
    let mut copied = 0;
    for (at, _) in code.match_indices(name) {
        let after = code[at + name.len()..].trim_start();
        if after.starts_with('(') && !code[..at].ends_with(word) {
            out += &code[copied..at];
            out += "game_";
            copied = at;
        }
    }
    out + &code[copied..]
}

/// The object shader with the game's functions in place of the engine's. The game's
/// part goes first, so that the lines an error tells are the game's own.
pub(crate) fn whole(own: &str, engine: &str) -> String {
    let kept = engine.lines().filter(|line| {
        let hook = line.ends_with("// hook");
        !hook
            || !HOOKS
                .iter()
                .any(|name| line.starts_with(&format!("fn {name}(")) && defines(own, name))
    });
    let kept: Vec<&str> = kept.collect();
    format!("{}\n{}", apart(own, engine), kept.join("\n"))
}

/// Whether the game reads a `time`, its `Point`'s above all. `as_water` does too,
/// but changes nothing that casts a shadow.
fn reads_time(module: &naga::Module, info: &naga::valid::ModuleInfo) -> bool {
    use naga::{Expression, TypeInner};
    let own = module.functions.iter();
    let mut own = own.filter(|(_, f)| f.name.as_deref() != Some("as_water"));
    own.any(|(handle, function)| {
        function.expressions.iter().any(|(_, one)| {
            let Expression::AccessIndex { base, index } = *one else {
                return false;
            };
            let mut of = info[handle][base].ty.inner_with(&module.types);
            if let TypeInner::Pointer { base, .. } = *of {
                of = &module.types[base].inner;
            }
            let TypeInner::Struct { members, .. } = of else {
                return false;
            };
            let member = members.get(index as usize);
            member.is_some_and(|m| m.name.as_deref() == Some("time"))
        })
    })
}

/// Whether it reads the time, or why it does not compile.
fn check(own: &str) -> Result<bool, String> {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    if !HOOKS.iter().any(|name| defines(own, name)) {
        return Err(
            "a surface defines `fn surface`, `fn displace`, `fn relight` or `fn particle`".into(),
        );
    }
    let compiled = |code: &str| {
        let module = naga::front::wgsl::parse_str(code).map_err(|e| e.emit_to_string(code))?;
        let info = Validator::new(ValidationFlags::all(), Capabilities::MULTISAMPLED_SHADING)
            .validate(&module)
            .map_err(|e| e.emit_to_string(code))?;
        Ok::<_, String>((module, info))
    };
    let engine = include_str!("render.wgsl");
    // Alone with the public part first, so that nothing else of ours is in reach.
    // `picture` reads a binding of ours: a stand-in of the same shape.
    let stand = match defines(own, "picture") {
        true => "",
        false => "fn picture(uv: vec2f, level: f32) -> vec4f { return vec4f(uv, level, 1.0); }",
    };
    let (alone, info) = compiled(&format!("{own}\n{}\n{stand}", public(engine)))?;
    let bound = alone
        .global_variables
        .iter()
        .any(|(_, v)| v.binding.is_some());
    if bound || !alone.overrides.is_empty() || !alone.entry_points.is_empty() {
        return Err("a surface cannot have `@binding`, `override` or entry points".into());
    }
    compiled(&whole(own, engine))?;
    Ok(reads_time(&alone, &info))
}

impl World {
    /// A surface of the game's own, in WGSL, for `Surfaced`. It defines any of
    /// `fn surface(at: Point, base: Surface) -> Surface`, run for each pixel before the
    /// light; `fn displace(at: Point) -> vec3f`, which moves each vertex, in metres of
    /// the world; and `fn relight(at: Point, s: Surface, light: vec3f) -> vec3f`, which
    /// says what shows of the light that fell on the pixel; `fn particle(p: Speck) ->
    /// Speck`, run for each of the `Particles`, moves, sizes and colors it. One that
    /// does not compile is not used, and `describe` warns.
    pub fn load_surface(&mut self, wgsl: &str) -> Surface {
        let checked = check(wgsl);
        self.surfaces.push(Arc::new(Loaded {
            timed: checked == Ok(true),
            code: wgsl.to_owned(),
            error: checked.err(),
            moves: defines(wgsl, "displace"),
        }));
        Surface(self.surfaces.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Surfaced, check};
    use crate::render::tests::{FRONT, look, world};
    use crate::{Color, Game, Opacity, Particles, Pos, Shape, World};
    use serde_json::json;

    const GREEN: &str = "fn surface(at: Point, base: Surface) -> Surface {
        var s = base;
        s.color = vec3f(0.0);
        s.glow = vec3f(0.0, at.values.x, 0.0);
        return s;
    }";

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_game_flies_and_colors_each_particle() {
        // Green, `values.x` metres to the side of where it left.
        let code = "fn particle(p: Speck) -> Speck {
            var s = p;
            s.at = p.origin + vec3f(p.values.x, 0.0, 0.0);
            s.color = vec4f(0.0, 1.0, 0.0, 1.0);
            return s;
        }";
        let drawn = |own: bool| {
            let world = front(|w| {
                w.sky.background = [0.0; 3];
                let surface = w.load_surface(code);
                let sparks = Particles {
                    burst: 1,
                    life: 1.0,
                    size: 0.3,
                    color: [1.0, 0.0, 0.0],
                    ..Default::default()
                };
                let id = w.spawn((Pos::default(), sparks));
                if own {
                    let values = [1.0, 0.0, 0.0, 0.0];
                    w.set(id, Surfaced { surface, values });
                }
            });
            look(&world, [[50, 50], [72, 50]])
        };
        let [middle, aside] = drawn(false);
        assert!(middle[0] > 200 && aside[0] < 30, "{middle:?} {aside:?}");
        let [middle, aside] = drawn(true);
        assert!(
            middle[1] < 30 && aside[1] > 200 && aside[0] < 30,
            "{middle:?} {aside:?}"
        );
    }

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
        // The picture of an object without one is white, in both stages.
        let own = "fn surface(at: Point, base: Surface) -> Surface {
                var s = base;
                s.color = vec3f(0.0);
                s.glow = picture(at.uv, 0.0).rgb * vec3f(0.0, 1.0, 0.0);
                return s;
            }
            fn displace(at: Point) -> vec3f { return picture(at.uv, 0.0).rgb * 0.0; }";
        assert!(green(drawn(own, None, false)[0]));
        // Its own light: green however the light falls.
        let flat = "fn relight(at: Point, s: Surface, light: vec3f) -> vec3f {
                return vec3f(0.0, 1.0, 0.0);
            }";
        assert!(green(drawn(flat, None, false)[0]));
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
    fn a_surface_is_timed_only_when_it_reads_the_time() {
        let timed = |body: &str| {
            let code = format!(
                "fn clock(p: Point) -> f32 {{ return p.time; }}
                fn surface(at: Point, base: Surface) -> Surface {{ {body} }}"
            );
            // Without the helper, which by itself reads the time.
            let code = if body.contains("clock(") {
                code
            } else {
                code.lines().skip(1).collect()
            };
            let mut world = World::default();
            let surface = world.load_surface(&code);
            assert_eq!(world.surfaces[surface.0].error, None, "{code}");
            world.surfaces[surface.0].timed
        };
        assert!(!timed("let lifetime = at.uv.x; return base;"));
        assert!(!timed("/* time */ return as_water(at, base);"));
        for reads in [
            "var s = base; s.alpha = at.time; return s;",
            "var p = at; var s = base; s.alpha = p.time; return s;",
            "var s = base; s.alpha = clock(at); return s;",
        ] {
            assert!(timed(reads), "{reads}");
        }
    }

    #[test]
    fn a_surface_sees_only_the_public_part_of_the_engine() {
        for inside in [
            "f32(arrayLength(&lamps))",
            "lit(base.color).x",
            "scatter(1u)",
        ] {
            let code = format!(
                "fn surface(at: Point, base: Surface) -> Surface {{
                    var s = base;
                    s.alpha = {inside};
                    return s;
                }}"
            );
            assert!(check(&code).is_err(), "{inside}");
        }
        let reads = "fn surface(at: Point, base: Surface) -> Surface {
                var s = base;
                s.color = picture(at.uv * 2.0, 0.0).rgb;
                return s;
            }";
        assert_eq!(check(reads), Ok(false));
        let flat = "fn relight(at: Point, s: Surface, light: vec3f) -> vec3f { return s.color; }";
        assert_eq!(check(flat), Ok(false));
        // Names that the engine also has, one of them of an entry point.
        let own = "fn lit(x: f32) -> f32 { return x; }
            fn shadow (x: f32) -> f32 { return lit(x); }
            fn surface(at: Point, base: Surface) -> Surface {
                var s = as_leaf(at, base);
                s.alpha = shadow(1.0);
                return s;
            }";
        assert_eq!(check(own), Ok(false));
    }

    #[test]
    fn a_surface_is_checked_and_the_error_tells_its_own_line() {
        let good = "fn surface(at: Point, base: Surface) -> Surface {\n    var s = base;\n    \
                    s.color = vec3f(at.uv, at.time);\n    return s;\n}";
        assert_eq!(check(good), Ok(true));
        let moved = "fn displace(at: Point) -> vec3f { return at.normal * at.values.x; }";
        assert_eq!(check(moved), Ok(false));
        assert_eq!(check(&format!("{good}\n{moved}")), Ok(true));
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
