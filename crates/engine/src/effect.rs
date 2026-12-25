//! The game's screen effect, `World::effect`, checked without a GPU: the answer is the
//! same on every computer.

use wgpu::naga;

/// What `effect.wgsl` binds.
const BINDINGS: usize = 3;

/// The shader around the effect. The game's part goes first, so that the lines an error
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
                format!("{good} @group(0) @binding(3) var t: texture_2d<f32>;"),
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
