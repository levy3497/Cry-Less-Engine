use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;

mod glb;
mod texture;
mod wav;

/// Description of the asset and, for a textured model, its RGBA8 pixels.
pub fn decode(bytes: &[u8]) -> Option<(Value, Vec<u8>)> {
    if bytes.starts_with(b"glTF") {
        return glb::parse(bytes);
    }
    describe(bytes).map(|value| (value, Vec::new()))
}

pub fn inspect(bytes: &[u8]) -> Option<Value> {
    decode(bytes).map(|(value, _)| value)
}

fn describe(bytes: &[u8]) -> Option<Value> {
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
        // JSON, then a zero byte and the pixels when there is a texture.
        BUFFER.with_borrow_mut(|bytes| {
            let Some((value, pixels)) = super::decode(bytes) else {
                return 0;
            };
            *bytes = serde_json::to_vec(&value).unwrap();
            if !pixels.is_empty() {
                bytes.push(0);
                bytes.extend(pixels);
            }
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

#[cfg(test)]
mod texture_tests {
    use super::*;

    fn png(width: u32, height: u32, depth: png::BitDepth) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(depth);
        let mut writer = encoder.write_header().unwrap();
        let samples = width as usize * height as usize * 3;
        let per_sample = if depth == png::BitDepth::Sixteen {
            2
        } else {
            1
        };
        writer
            .write_image_data(&vec![200; samples * per_sample])
            .unwrap();
        writer.finish().unwrap();
        out
    }

    /// One triangle whose material samples `image`; `edit` breaks the document.
    fn glb(image: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut bin = Vec::new();
        for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 1.] {
            bin.extend(f.to_le_bytes());
        }
        bin.extend(image);
        let length = bin.len();
        bin.resize(length.next_multiple_of(4), 0);
        let mut doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
            "nodes":[{"mesh":0}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}],
            "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
            "textures":[{"source":0}],"images":[{"bufferView":2,"mimeType":"image/png"}],
            "buffers":[{"byteLength":length}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24},
                {"buffer":0,"byteOffset":60,"byteLength":image.len()}],
            "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3},
                {"bufferView":1,"componentType":5126,"type":"VEC2","count":3}]});
        edit(&mut doc);
        let mut text = doc.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut out = Vec::new();
        for n in [
            0x46546c67u32,
            2,
            (28 + text.len() + bin.len()) as u32,
            text.len() as u32,
            0x4e4f534a,
        ] {
            out.extend(n.to_le_bytes());
        }
        out.extend(text);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004e4942u32.to_le_bytes());
        out.extend(bin);
        out
    }

    #[test]
    fn embedded_png_becomes_rgba_pixels() {
        let image = png(2, 1, png::BitDepth::Eight);
        let (model, pixels) = decode(&glb(&image, |_| ())).unwrap();
        assert_eq!(
            model["textures"],
            json!([{"width":2,"height":1,"wrap":[0,0]}])
        );
        assert_eq!(model["primitives"][0]["texture"], 0);
        assert_eq!(pixels, [200, 200, 200, 255, 200, 200, 200, 255]);
    }

    #[test]
    fn several_textures_keep_their_order_and_share_one_budget() {
        let image = png(2, 1, png::BitDepth::Eight);
        let second = |d: &mut Value| {
            d["textures"] = json!([{"source":0},{"source":0}]);
            d["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"] = json!(1);
        };
        let (model, pixels) = decode(&glb(&image, second)).unwrap();
        assert_eq!(model["textures"].as_array().unwrap().len(), 2);
        assert_eq!(model["primitives"][0]["texture"], 1);
        assert_eq!(pixels.len(), 2 * 8);

        let large = png(1024, 1024, png::BitDepth::Eight);
        let (model, pixels) = decode(&glb(&large, second)).unwrap();
        let reason = model["rejected"].as_str().unwrap();
        assert!(reason.contains("4 MiB") && pixels.is_empty(), "{model}");
        let nine = |d: &mut Value| d["textures"] = json!(vec![json!({"source":0}); 9]);
        let (model, _) = decode(&glb(&image, nine)).unwrap();
        assert!(model["rejected"].as_str().unwrap().contains("At most 8"));
    }

    #[test]
    fn each_texture_keeps_its_wrap_modes() {
        let image = png(2, 1, png::BitDepth::Eight);
        let (model, _) = decode(&glb(&image, |d| {
            d["samplers"] = json!([{"wrapS":33071,"wrapT":33648}]);
            d["textures"] = json!([{"source":0,"sampler":0},{"source":0}]);
        }))
        .unwrap();
        assert_eq!(model["textures"][0]["wrap"], json!([1, 2]));
        assert_eq!(model["textures"][1]["wrap"], json!([0, 0]));
    }

    #[test]
    fn cutout_materials_carry_their_threshold() {
        let image = png(2, 1, png::BitDepth::Eight);
        let mask = |cutoff: Value| {
            glb(&image, move |d| {
                d["materials"][0]["alphaMode"] = json!("MASK");
                if !cutoff.is_null() {
                    d["materials"][0]["alphaCutoff"] = cutoff;
                }
            })
        };
        for (cutoff, byte) in [(Value::Null, 128), (json!(0), 0), (json!(1), 255)] {
            let (model, _) = decode(&mask(cutoff)).unwrap();
            assert_eq!(model["primitives"][0]["cutoff"], byte, "{model}");
        }
        let (opaque, _) = decode(&glb(&image, |_| ())).unwrap();
        assert!(opaque["primitives"][0].get("cutoff").is_none());
        let (model, _) = decode(&mask(json!(1.5))).unwrap();
        assert!(model["rejected"].as_str().unwrap().contains("alphaCutoff"));
        for edit in [
            (|d: &mut Value| d["materials"][0] = json!({"alphaMode":"MASK"})) as fn(&mut Value),
            |d| {
                d["materials"][0]["alphaMode"] = json!("MASK");
                d["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"] =
                    json!([1, 1, 1, 0.5]);
            },
        ] {
            let (model, _) = decode(&glb(&image, edit)).unwrap();
            assert!(model["rejected"].as_str().unwrap().contains("Cutout"));
        }
    }

    #[test]
    fn unsupported_textures_say_why_and_yield_no_model() {
        let image = png(2, 2, png::BitDepth::Eight);
        let refused = |bytes: Vec<u8>, expected: &str| {
            let (model, pixels) = decode(&bytes).unwrap();
            let reason = model["rejected"].as_str().unwrap_or_default();
            assert!(reason.contains(expected), "{expected}: {model}");
            assert!(model.get("primitives").is_none() && pixels.is_empty());
        };
        let plain = |edit: fn(&mut Value)| glb(&image, edit);
        refused(glb(&image[..image.len() - 20], |_| ()), "Truncated");
        refused(
            glb(&png(1025, 1, png::BitDepth::Eight), |_| ()),
            "1024x1024",
        );
        refused(
            glb(&png(1, 1025, png::BitDepth::Eight), |_| ()),
            "1024x1024",
        );
        refused(glb(&png(2, 2, png::BitDepth::Sixteen), |_| ()), "16-bit");
        refused(glb(b"\xff\xd8\xff\xe0 jpeg", |_| ()), "not a PNG");
        refused(
            plain(|d| d["images"][0]["mimeType"] = json!("image/jpeg")),
            "Only PNG",
        );
        refused(
            plain(|d| d["bufferViews"][2]["byteLength"] = json!(1 << 20)),
            "outside",
        );
        refused(
            plain(|d| d["images"][0] = json!({"uri":"skin.png"})),
            "External",
        );
        refused(plain(|d| d["samplers"] = json!([{"wrapS":1}])), "wrap");
        refused(plain(|d| d["textures"][0]["sampler"] = json!(0)), "sampler");
        refused(plain(|d| d["cameras"] = json!([{}])), "Cameras");
        refused(
            plain(|d| d["materials"][0]["alphaMode"] = json!("BLEND")),
            "alphaMode",
        );
        refused(
            plain(|d| d["materials"][0]["normalTexture"] = json!({"index":0})),
            "Normal",
        );
        refused(
            plain(|d| {
                d["materials"][0]["pbrMetallicRoughness"]["metallicRoughnessTexture"] =
                    json!({"index":0})
            }),
            "Metallic",
        );
        refused(
            plain(|d| d["meshes"][0]["primitives"][0]["attributes"] = json!({"POSITION":0})),
            "TEXCOORD_0",
        );
    }
}
