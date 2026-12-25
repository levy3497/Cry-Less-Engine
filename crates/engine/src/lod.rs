//! Coarser versions of a model for when it is small on screen: more index lists
//! over the same vertices, so that posing them is the same.

use crate::model::Vertex;
#[cfg(feature = "models")]
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_with_attributes_and_locks};

/// A model smaller than this many pixels uses the next level, for a
/// `World::detail` of the first.
const SIZES: [f32; 3] = [200.0, 80.0, 30.0];
pub(crate) const LEVELS: usize = SIZES.len() + 1;

/// Level 0 is the whole model, also when the size is not a number.
pub(crate) fn level(pixels: f32, detail: f32) -> usize {
    let scale = detail / SIZES[0];
    SIZES.iter().filter(|size| pixels < **size * scale).count()
}

#[cfg(feature = "models")]
/// The indices of levels 1 and up. What cannot be made simpler stays as it is.
pub(crate) fn coarser(vertices: &[Vertex], indices: &[u32]) -> [Vec<u32>; SIZES.len()] {
    let whole = indices.as_chunks::<3>().0.as_flattened();
    let positions = vertices.iter().flat_map(|v| v.position.to_array());
    let positions: Vec<f32> = positions.collect();
    // Moving across a texture or a painted color is an error too.
    let surface = |v: &Vertex| [v.uv[0], v.uv[1], v.color[0], v.color[1], v.color[2]];
    let surface: Vec<f32> = vertices.iter().flat_map(surface).collect();
    let numbers = positions.iter().chain(&surface).all(|v| v.is_finite());
    let bytes: Vec<u8> = positions.iter().flat_map(|v| v.to_ne_bytes()).collect();
    let adapter = VertexDataAdapter::new(&bytes, 12, 0).ok();
    let adapter = adapter.filter(|_| numbers && !whole.is_empty());
    SIZES.map(|size| {
        let Some(adapter) = &adapter else {
            return whole.to_vec();
        };
        let fewer = simplify_with_attributes_and_locks(
            whole,
            adapter,
            &surface,
            &[1.0; 5],
            5 * size_of::<f32>(),
            &vec![false; vertices.len()],
            0,
            // One pixel at the largest size that uses this level.
            1.0 / size,
            SimplifyOptions::None,
            None,
        );
        if fewer.is_empty() {
            whole.to_vec()
        } else {
            fewer
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    use std::sync::Arc;

    const BEAR: &[u8] = include_bytes!("../../demo/assets/bear.glb");

    fn bear(at: [f32; 3]) -> Game {
        Game::new().setup(crate::lit).setup(move |w| {
            w.camera.eye = [0.0, 1.0, 0.0];
            w.camera.target = [0.0, 1.0, 9.0];
            let model = w.load_model(BEAR);
            w.spawn((Name("bear".into()), Pos(at), model.play("0")));
        })
    }

    fn ask(g: &mut Game, op: &str) -> Value {
        g.handle(&json!({"op": op}))
    }

    /// Triangles sent to the GPU, for the shadow pass at least.
    fn sent(g: &Game) -> usize {
        let scene = render::Scene::new(&g.world, FRAME, &mut Default::default());
        let floats: usize = scene.posed.iter().map(|p| p.vertices().len()).sum();
        floats / render::VERTEX_FLOATS / 3
    }

    #[test]
    fn the_farther_a_model_is_the_fewer_triangles_it_has() {
        let mut last = usize::MAX;
        for (level, z) in [2.0, 9.0, 30.0, 90.0].into_iter().enumerate() {
            let mut g = bear([0.0, 0.0, z]);
            let told = ask(&mut g, "describe")["model_triangles"].take();
            let told: [usize; LEVELS] = serde_json::from_value(told).unwrap();
            let count = told[level];
            assert!(0 < count && count < last, "{z}: {told:?}");
            assert_eq!(told.iter().sum::<usize>(), count);
            assert_eq!(sent(&g), count);
            last = count;

            // Out of view it still casts the same shadow.
            g.world.camera.target = [0.0, 1.0, -9.0];
            let told = ask(&mut g, "describe")["model_triangles"].take();
            assert_eq!((told, sent(&g)), (json!(vec![0; LEVELS]), count));
        }
    }

    #[test]
    fn every_level_uses_the_same_vertices() {
        let asset = model::load(BEAR).unwrap();
        for part in &asset.parts {
            let mut last = part.indices.len();
            for indices in &part.coarser {
                assert!(!indices.is_empty() && indices.len() < last);
                assert!(indices.len().is_multiple_of(3));
                assert!(indices.iter().all(|i| part.indices.contains(i)));
                last = indices.len();
            }
        }
    }

    #[test]
    fn what_cannot_be_simpler_stays_as_it_is() {
        let asset = model::load(BEAR).unwrap();
        let bear = &asset.parts[0];
        let some = |n: usize| bear.vertices[..n].to_vec();
        let moved = |to: glam::Vec3| {
            let mut vertices = some(6);
            vertices.iter_mut().for_each(|v| v.position = to);
            vertices
        };
        for (vertices, indices, whole) in [
            (vec![], vec![], 0),
            (some(3), vec![], 0),
            (some(3), vec![0, 1], 0),
            (some(3), vec![0, 1, 2], 3),
            (some(4), vec![0, 1, 2, 3], 3),
            (moved(glam::Vec3::ZERO), (0..6).collect(), 6),
            (moved(glam::Vec3::NAN), (0..6).collect(), 6),
        ] {
            for level in coarser(&vertices, &indices) {
                assert_eq!(level, indices[..whole], "{indices:?}");
            }
        }
        let mut broken = bear.vertices.clone();
        broken[7].position.x = f32::NAN;
        assert_eq!(coarser(&broken, &bear.indices)[2], bear.indices);
        // A needle so thin that it would collapse into a line.
        let mut needle = some(4);
        for (v, to) in needle.iter_mut().zip([
            [0.0, 0.0, 0.0],
            [0.0, 0.001, 0.0],
            [0.0, 0.0, 0.001],
            [1.0, 0.0, 0.0],
        ]) {
            (v.position, v.uv, v.color) = (to.into(), [0.0; 2], [1.0; 4]);
        }
        let sides = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];
        assert_eq!(coarser(&needle, &sides)[2], sides);
        // A square of two triangles.
        let square = model::sheet(gltf::texture::WrappingMode::Repeat, false, [1.0; 3], None);
        let square = model::load(&square).unwrap();
        assert!(square.parts[0].coarser.iter().all(|l| l.len() == 6));
    }

    #[test]
    fn only_the_drawing_changes_and_it_repeats_exactly() {
        let play = |whole: bool| {
            let mut g = bear([0.0, 0.0, 30.0]).tick(|w| w.camera.eye[2] += 0.5);
            if whole {
                let asset = Arc::get_mut(g.world.parts.models[0].as_mut().unwrap()).unwrap();
                for part in &mut asset.parts {
                    part.coarser = std::array::from_fn(|_| part.indices.clone());
                }
            }
            g.handle(&json!({"op": "step", "n": 7}));
            (ask(&mut g, "query"), ask(&mut g, "describe"))
        };
        let (query, seen) = play(false);
        assert_eq!((&query, &seen), (&play(false).0, &play(false).1));
        let (whole_query, whole_seen) = play(true);
        assert_ne!(seen["model_triangles"], whole_seen["model_triangles"]);
        assert_eq!(query, whole_query);
        assert_eq!(seen["objects"], whole_seen["objects"]);
    }

    #[test]
    fn a_size_that_is_not_a_number_is_the_whole_model() {
        assert_eq!(
            [f32::NAN, f32::INFINITY, 200.0].map(|p| level(p, 200.0)),
            [0; 3]
        );
        assert_eq!([199.0, 79.0, 29.0].map(|p| level(p, 200.0)), [1, 2, 3]);
        assert_eq!(level(1.0, 0.0), 0);
    }
}
