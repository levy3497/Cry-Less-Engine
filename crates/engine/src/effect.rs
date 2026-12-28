//! The game's screen passes, `World::passes`, checked without a GPU: the answer is
//! the same on every computer.

use serde::{Deserialize, Serialize};
use wgpu::naga;

/// One step of the game's own over the whole image, in WGSL. Each reads what the one
/// before it drew. `code` defines `fn effect(uv: vec2f) -> vec3f`, where `uv` goes
/// from 0 to 1 from the top left, and may call:
///
/// - `color(uv)`: the image so far.
/// - `depth(uv)`: meters from the camera to the solid thing seen there.
/// - `place(uv)`: where that is in the world, and `normal(uv)` the face there.
/// - `motion(uv)`: how far it moved on screen since the frame before, in `uv`.
/// - `previous(uv)`: what this same pass wrote in the frame drawn before; black in the
///   first one and after the window changes size.
/// - `time()`: seconds of game time; `size()`: pixels of the image; `value()`:
///   `values`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenPass {
    /// Empty runs nothing, and so does code that does not compile, which `describe`
    /// warns about.
    pub code: String,
    /// Before the film curve and the glow: with `Sky::exposure`, `color` is light,
    /// which passes 1. After it, the default, it is the finished color.
    pub before_tone: bool,
    /// Numbers that change from frame to frame without compiling again.
    pub values: [f32; 4],
}

impl ScreenPass {
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            ..Self::default()
        }
    }
}

/// What `effect.wgsl` binds.
const BINDINGS: usize = 6;

/// The shader around a pass. The game's part goes first, so that the lines an error
/// tells are the game's own.
pub(crate) fn whole(source: &str) -> String {
    format!("{source}\n{}", include_str!("effect.wgsl"))
}

/// What is wrong with an effect, and where. An empty one is none, and right.
pub(crate) fn check(source: &str) -> Result<(), String> {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    if source.is_empty() {
        return Ok(());
    }
    let code = whole(source);
    let module = naga::front::wgsl::parse_str(&code).map_err(|e| e.emit_to_string(&code))?;
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .map_err(|e| e.emit_to_string(&code))?;
    let bound = module.global_variables.iter();
    let bound = bound.filter(|(_, v)| v.binding.is_some()).count();
    if bound > BINDINGS || !module.overrides.is_empty() {
        return Err("an effect cannot have `@binding` or `override`: nothing fills them".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn an_effect_is_checked_and_the_error_tells_its_own_line() {
        let good = "fn effect(uv: vec2f) -> vec3f {\n    return color(uv) * time() / size().x;\n}";
        assert_eq!(check(good), Ok(()));
        assert_eq!(check(""), Ok(()));
        for (bad, why) in [
            (good.replace("time()", "nothing"), "nothing"),
            // It reads well and only the types are wrong.
            (good.replace("color(uv) * time()", "uv"), "error"),
            (good.replace("effect", "other"), "effect"),
            (format!("{good} override x: f32;"), "`override`"),
            (
                format!("{good} @group(0) @binding(9) var t: texture_2d<f32>;"),
                "`@binding`",
            ),
        ] {
            let error = check(&bad).unwrap_err();
            assert!(error.contains(why), "{bad}: {error}");
        }
        let error = check(&good.replace("time()", "nothing")).unwrap_err();
        assert!(error.contains("wgsl:2:"), "{error}");
    }
}
