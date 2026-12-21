use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;

mod glb;
mod wav;

pub fn inspect(bytes: &[u8]) -> Option<Value> {
    if bytes.starts_with(b"glTF") {
        return glb::parse(bytes);
    }
    if bytes.starts_with(b"RIFF") {
        return wav::parse(bytes);
    }
    let mut lines = bytes.splitn(4, |&b| b == b'\n');
    if lines.next()? != b"P6" {
        return None;
    }
    let (width, height) = std::str::from_utf8(lines.next()?).ok()?.split_once(' ')?;
    let width = width.parse::<u32>().ok()?;
    let height = height.parse::<u32>().ok()?;
    if width == 0
        || height == 0
        || lines.next()? != b"255"
        || width.checked_mul(height)?.checked_mul(3)? as usize != lines.next()?.len()
    {
        return None;
    }
    Some(json!({"format":"ppm","width":width,"height":height}))
}

// The host creates a fresh instance per input. No WASI imports or raw pointer dereferences.
#[cfg(target_arch = "wasm32")]
mod abi {
    use super::*;
    thread_local! {static BUFFER:RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };}

    #[unsafe(no_mangle)]
    pub extern "C" fn allocate(length: u32) -> u32 {
        BUFFER.with_borrow_mut(|bytes| {
            bytes.resize(length as usize, 0);
            bytes.as_mut_ptr() as u32
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn decode() -> u64 {
        BUFFER.with_borrow_mut(|bytes| {
            let Some(value) = inspect(bytes) else {
                return 0;
            };
            *bytes = serde_json::to_vec(&value).unwrap();
            ((bytes.as_ptr() as u64) << 32) | bytes.len() as u64
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_truncated_and_overflowing_images() {
        assert!(super::inspect(b"P6\n1 1\n255\nabc").is_some());
        assert!(super::inspect(b"P6\n1 1\n255\n").is_none());
        assert!(super::inspect(b"P6\n4294967295 2\n255\n").is_none());
    }
}

#[cfg(test)]
mod static_tests {
    use super::*;
    fn sample(index: u8) -> Vec<u8> {
        let doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
            "nodes":[{"translation":[2,0,0],"children":[1,2]},{"mesh":0},{"mesh":0,"translation":[1,0,0]}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1},{"attributes":{"POSITION":0},"indices":1}]}],
            "buffers":[{"byteLength":39}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":3}],
            "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3},
            {"bufferView":1,"componentType":5121,"type":"SCALAR","count":3}]});
        let mut json = doc.to_string().into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut glb = Vec::new();
        for n in [
            0x46546c67u32,
            2,
            68 + json.len() as u32,
            json.len() as u32,
            0x4e4f534a,
        ] {
            glb.extend(n.to_le_bytes());
        }
        glb.extend(json);
        glb.extend(40u32.to_le_bytes());
        glb.extend(0x004e4942u32.to_le_bytes());
        for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
            glb.extend(f.to_le_bytes());
        }
        glb.extend([0, 1, index, 0]);
        glb
    }
    #[test]
    fn static_primitives_and_index_bounds() {
        let out = inspect(&sample(2)).unwrap();
        assert_eq!(out["primitives"].as_array().unwrap().len(), 2);
        assert_eq!(out["nodes"].as_array().unwrap().len(), 3);
        assert!(inspect(&sample(3)).is_none());
        let mut short = sample(2);
        short.pop();
        assert!(inspect(&short).is_none());
    }
}
