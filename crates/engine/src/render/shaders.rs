//! The engine's own shaders. In a debug build `files` reads them again from the
//! engine's source, so that a change to one is seen without compiling.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
#[cfg(any(test, debug_assertions))]
use std::path::Path;
#[cfg(any(test, debug_assertions))]
use wgpu::naga;

const BUILT: [(&str, &str); 12] = [
    ("weather.wgsl", include_str!("../weather.wgsl")),
    ("motion.wgsl", include_str!("../motion.wgsl")),
    ("render.wgsl", include_str!("../render.wgsl")),
    ("shape.wgsl", include_str!("../shape.wgsl")),
    ("post.wgsl", include_str!("../post.wgsl")),
    ("panorama.wgsl", include_str!("../panorama.wgsl")),
    ("resolve.wgsl", include_str!("../resolve.wgsl")),
    ("taa.wgsl", include_str!("../taa.wgsl")),
    ("smaa.wgsl", include_str!("../smaa.wgsl")),
    ("probes.wgsl", include_str!("../probes.wgsl")),
    ("skin.wgsl", include_str!("../skin.wgsl")),
    ("cull.wgsl", include_str!("../cull.wgsl")),
];

// Of each thread: a game is served by one, and tests do not see each other's.
thread_local! {
    static READ: RefCell<HashMap<&'static str, String>> = Default::default();
    static CHANGES: Cell<u64> = Default::default();
}

/// The shader of that file name, as last read.
pub(super) fn source(name: &str) -> String {
    let read = READ.with_borrow(|read| read.get(name).cloned());
    read.unwrap_or_else(|| built(name).to_owned())
}

fn built(name: &str) -> &'static str {
    let found = BUILT.iter().find(|(file, _)| *file == name);
    found.expect("a shader of the engine").1
}

/// Grows with each change: a renderer made before it has old shaders.
pub(super) fn changes() -> u64 {
    CHANGES.get()
}

/// Takes the shaders of `folder` that differ from those in use, and adds their
/// names to `reloaded`. One that is wrong goes to `failed` and the old one stays.
// shortcut: this checks the shader alone; a change to what it binds, which the
// Rust code fills, still needs compiling and stops the game if only read here.
#[cfg(any(test, debug_assertions))]
pub(crate) fn reload(folder: &Path, reloaded: &mut Vec<String>, failed: &mut Vec<String>) {
    for (name, _) in BUILT {
        let Ok(code) = std::fs::read_to_string(folder.join(name)) else {
            continue;
        };
        if code == source(name) {
            continue;
        }
        match check(&code) {
            Ok(()) => {
                READ.with_borrow_mut(|read| read.insert(name, code));
                CHANGES.set(changes() + 1);
                reloaded.push(format!("engine/{name}"));
            }
            Err(error) => failed.push(format!("engine/{name}: {error}")),
        }
    }
}

#[cfg(any(test, debug_assertions))]
fn check(code: &str) -> Result<(), String> {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let module = naga::front::wgsl::parse_str(code).map_err(|e| e.emit_to_string(code))?;
    // Every GPU that draws has it; `mist_add_many` runs once for each sample.
    Validator::new(ValidationFlags::all(), Capabilities::MULTISAMPLED_SHADING)
        .validate(&module)
        .map_err(|e| e.emit_to_string(code))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Camera2Image;
    use crate::render::tests::{EDGE, decode, world};

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_changed_shader_is_drawn_without_compiling_and_a_wrong_one_is_told() {
        let folder = std::env::temp_dir().join(format!("cle-shaders-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |code: &str| std::fs::write(folder.join("render.wgsl"), code).unwrap();
        let read = || {
            let (mut reloaded, mut failed) = (vec![], vec![]);
            reload(&folder, &mut reloaded, &mut failed);
            (reloaded, failed)
        };
        let world = world(|w| {
            w.spawn((crate::Pos::default(), crate::Shape::Box([9.0; 3])));
        });
        // Kept between images, as a game keeps it.
        let mut kept = None;
        let mut middle = || {
            let camera = Camera2Image::of(&mut kept).unwrap();
            let png = camera.png(&world, EDGE, EDGE, &[]);
            let i = (50 * EDGE as usize + 50) * 4;
            decode(png.unwrap())[i..i + 3].to_vec()
        };
        let original = built("render.wgsl");
        write(original);
        assert_eq!(read(), (vec![], vec![]));
        assert_ne!(middle(), [0, 255, 0]);
        let green = original.replace(
            "return vec4f(color, alpha);",
            "return vec4f(0.0, 1.0, 0.0, 1.0);",
        );
        assert_ne!(green, original);
        write(&green);
        assert_eq!(read().0, ["engine/render.wgsl"]);
        assert_eq!(middle(), [0, 255, 0]);
        write(&green.replace("vec4f(0.0, 1.0", "nothing(0.0, 1.0"));
        let (reloaded, failed) = read();
        assert!(
            reloaded.is_empty() && failed[0].contains("nothing"),
            "{failed:?}"
        );
        assert_eq!(middle(), [0, 255, 0], "the one before stays");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
