use crate::texture;
use serde_json::{Value, json};

/// A refusal the author can act on; other malformed input stays anonymous.
fn reject(reason: &str) -> Option<(Value, Vec<u8>)> {
    Some((json!({"rejected":reason}), Vec::new()))
}

/// Features outside the accepted subset, checked before any decoding.
fn unsupported(doc: &Value) -> Option<&'static str> {
    let present = |key: &str| array(doc, key).is_none_or(|a| !a.is_empty());
    if present("cameras") {
        return Some("Cameras are not supported; export without cameras");
    }
    if present("extensionsRequired") || present("extensionsUsed") {
        return Some("glTF extensions are not supported");
    }
    let (images, textures) = (array(doc, "images")?, array(doc, "textures")?);
    if images.len() > texture::MAX_COUNT || textures.len() > texture::MAX_COUNT {
        return Some("At most 8 textures per model are supported");
    }
    for image in images {
        if image.get("uri").is_some() {
            return Some("External texture URIs are not supported; embed the PNG in the GLB");
        }
        if image["mimeType"] != "image/png" {
            return Some("Only PNG textures are supported");
        }
    }
    if array(doc, "samplers")?.iter().any(|s| {
        ["wrapS", "wrapT"]
            .iter()
            .any(|key| wrap_mode(s, key).is_none())
    }) {
        return Some("Texture wrap must be repeat, clamp to edge or mirrored repeat");
    }
    for material in array(doc, "materials")? {
        if material
            .get("alphaMode")
            .is_some_and(|m| m != "OPAQUE" && m != "MASK")
        {
            return Some("Blended transparency (alphaMode BLEND) is not supported");
        }
        if material.get("normalTexture").is_some() {
            return Some("Normal maps are not supported");
        }
        if material.get("occlusionTexture").is_some() {
            return Some("Occlusion maps are not supported");
        }
        if material.get("emissiveTexture").is_some() {
            return Some("Emissive maps are not supported");
        }
        if material["pbrMetallicRoughness"]
            .get("metallicRoughnessTexture")
            .is_some()
        {
            return Some("Metallic-roughness maps are not supported");
        }
    }
    None
}

/// Wrap mode of one axis: 0 repeats, 1 clamps to the edge, 2 mirrors.
fn wrap_mode(sampler: &Value, key: &str) -> Option<u8> {
    match sampler.get(key).map_or(Some(10497), Value::as_u64)? {
        10497 => Some(0),
        33071 => Some(1),
        33648 => Some(2),
        _ => None,
    }
}

/// The image and wrap of every entry of `textures`, sharing one pixel budget.
fn images(doc: &Value, bin: &[u8]) -> Result<Vec<(texture::Image, [u8; 2])>, &'static str> {
    const OUTSIDE: &str = "Texture data lies outside the buffer";
    let mut decoded = Vec::new();
    let mut total = 0;
    for entry in array(doc, "textures").unwrap_or_default() {
        let source = number(&entry["source"])
            .and_then(|i| doc["images"].get(i))
            .ok_or("Texture has no image")?;
        let bytes = number(&source["bufferView"])
            .and_then(|i| doc["bufferViews"].get(i))
            .filter(|view| view["buffer"] == 0)
            .and_then(|view| {
                let start = field(view, "byteOffset", 0)?;
                let length = number(&view["byteLength"])?;
                bin.get(start..start.checked_add(length)?)
            })
            .ok_or(OUTSIDE)?;
        let image = texture::png(bytes)?;
        total += image.rgba.len();
        if total > texture::MAX_BYTES {
            return Err("Textures of a model exceed 4 MiB of pixels, one 1024x1024 image");
        }
        let wrap = match entry.get("sampler") {
            None => [0; 2],
            Some(index) => {
                let sampler = number(index)
                    .and_then(|i| doc["samplers"].get(i))
                    .ok_or("Texture names a missing sampler")?;
                ["wrapS", "wrapT"].map(|key| wrap_mode(sampler, key).unwrap_or(0))
            }
        };
        decoded.push((image, wrap));
    }
    Ok(decoded)
}

fn word(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn number(v: &Value) -> Option<usize> {
    v.as_u64()?.try_into().ok()
}
fn field(v: &Value, key: &str, default: usize) -> Option<usize> {
    match v.get(key) {
        None => Some(default),
        Some(n) => number(n),
    }
}
fn array<'a>(v: &'a Value, key: &str) -> Option<&'a [Value]> {
    match v.get(key) {
        None => Some(&[]),
        Some(a) => Some(a.as_array()?),
    }
}
struct Data<'a> {
    doc: &'a Value,
    bin: &'a [u8],
}
struct Access<'a> {
    data: &'a [u8],
    count: usize,
    stride: usize,
    size: usize,
}
impl Access<'_> {
    fn get(&self, i: usize) -> Option<&[u8]> {
        if i >= self.count {
            return None;
        }
        let start = i.checked_mul(self.stride)?;
        self.data.get(start..start.checked_add(self.size)?)
    }
    fn floats<const N: usize>(&self, i: usize) -> Option<[f32; N]> {
        let data = self.get(i)?;
        let mut result = [0.; N];
        for (n, v) in result.iter_mut().enumerate() {
            *v = f32::from_bits(word(data, n * 4)?);
            if !v.is_finite() {
                return None;
            }
        }
        Some(result)
    }
}
impl Data<'_> {
    fn access(&self, id: &Value, kind: &str) -> Option<Access<'_>> {
        let a = self.doc["accessors"].as_array()?.get(number(id)?)?;
        let (kind, component) = match kind {
            "TIME" => ("SCALAR", Some(5126)),
            "JOINTS" => ("VEC4", Some(5121)),
            "SCALAR" => ("SCALAR", None),
            other => (other, Some(5126)),
        };
        if component.map_or(a["componentType"] == 5126, |c| a["componentType"] != c)
            || a["type"] != kind
            || a.get("sparse").is_some()
            || a.get("normalized").is_some_and(|v| v != false)
        {
            return None;
        }
        let view = self.doc["bufferViews"]
            .as_array()?
            .get(number(&a["bufferView"])?)?;
        if view["buffer"] != 0 {
            return None;
        }
        let width = match (kind, number(&a["componentType"])?) {
            ("SCALAR", 5121) => 1,
            ("SCALAR", 5123) => 2,
            ("SCALAR", 5125) => 4,
            ("VEC4", 5121) => 1,
            ("MAT4" | "SCALAR" | "VEC4" | "VEC3" | "VEC2", 5126) => 4,
            _ => return None,
        };
        let size = width
            * match kind {
                "MAT4" => 16,
                "VEC4" => 4,
                "VEC3" => 3,
                "VEC2" => 2,
                _ => 1,
            };
        let stride = field(view, "byteStride", size)?;
        let start = field(view, "byteOffset", 0)?;
        let offset = field(a, "byteOffset", 0)?;
        let len = number(&view["byteLength"])?;
        let count = number(&a["count"])?;
        if stride < size
            || stride > 252
            || stride % width != 0
            || start % width != 0
            || offset % width != 0
            || (kind == "SCALAR" && view.get("byteStride").is_some())
            || !(1..=98304).contains(&count)
        {
            return None;
        }
        let data = self
            .bin
            .get(start..start.checked_add(len)?)?
            .get(offset..)?;
        let access = Access {
            data,
            count,
            stride,
            size,
        };
        access.get(count - 1)?;
        Some(access)
    }
}

pub fn parse(bytes: &[u8]) -> Option<(Value, Vec<u8>)> {
    if word(bytes, 0)? != 0x46546c67
        || word(bytes, 4)? != 2
        || word(bytes, 8)? as usize != bytes.len()
        || word(bytes, 16)? != 0x4e4f534a
    {
        return None;
    }
    let json_len = word(bytes, 12)? as usize;
    if json_len > 1024 * 1024 || !json_len.is_multiple_of(4) {
        return None;
    }
    let end = 20 + json_len;
    let doc: Value = serde_json::from_slice(bytes.get(20..end)?).ok()?;
    if word(bytes, end + 4)? != 0x004e4942 {
        return None;
    }
    let bin = bytes.get(end + 8..)?;
    let [buffer] = array(&doc, "buffers")? else {
        return None;
    };
    let length = number(&buffer["byteLength"])?;
    if word(bytes, end)? as usize != bin.len()
        || length.checked_next_multiple_of(4)? != bin.len()
        || buffer.get("uri").is_some()
        || doc["asset"]["version"] != "2.0"
    {
        return None;
    }
    if let Some(reason) = unsupported(&doc) {
        return reject(reason);
    }
    let data = Data {
        doc: &doc,
        bin: bin.get(..length)?,
    };
    let rig = match (array(&doc, "skins")?, array(&doc, "animations")?) {
        ([], []) => Value::Null,
        ([skin], clips) if (1..=16).contains(&clips.len()) => {
            let bind = data.access(&skin["inverseBindMatrices"], "MAT4")?;
            if bind.count > 128 || array(&doc, "nodes")?.len() > 256 {
                return None;
            }
            let matrices = (0..bind.count)
                .map(|i| bind.floats::<16>(i))
                .collect::<Option<Vec<_>>>()?;
            let mut remaining = 8192usize;
            let mut decoded = Vec::new();
            for clip in clips {
                let channels = array(clip, "channels")?;
                let samplers = array(clip, "samplers")?;
                if !(1..=64).contains(&channels.len()) || !(1..=64).contains(&samplers.len()) {
                    return None;
                }
                let mut tracks = Vec::new();
                let mut used = std::collections::BTreeSet::new();
                for channel in channels {
                    let sampler_id = number(&channel["sampler"])?;
                    let sampler = samplers.get(sampler_id)?;
                    used.insert(sampler_id);
                    if sampler.get("interpolation").is_some_and(|v| v != "LINEAR") {
                        return None;
                    }
                    let target = number(&channel["target"]["node"])?;
                    let path = channel["target"]["path"].as_str()?;
                    let time = data.access(&sampler["input"], "TIME")?;
                    let values = match path {
                        "rotation" => data.access(&sampler["output"], "VEC4")?,
                        "translation" => data.access(&sampler["output"], "VEC3")?,
                        _ => return None,
                    };
                    if !(1..=4096).contains(&time.count) || time.count != values.count {
                        return None;
                    }
                    remaining = remaining.checked_sub(time.count)?;
                    let times = (0..time.count)
                        .map(|i| Some(time.floats::<1>(i)?[0]))
                        .collect::<Option<Vec<_>>>()?;
                    let values = match path {
                        "rotation" => json!(
                            (0..values.count)
                                .map(|i| values.floats::<4>(i))
                                .collect::<Option<Vec<_>>>()?
                        ),
                        _ => json!(
                            (0..values.count)
                                .map(|i| values.floats::<3>(i))
                                .collect::<Option<Vec<_>>>()?
                        ),
                    };
                    tracks.push(json!({"target":target,"path":path,"times":times,"values":values}));
                }
                if used.len() != samplers.len() {
                    return None;
                }
                if let Some(name) = clip.get("name")
                    && !(1..=64).contains(&name.as_str()?.len())
                {
                    return None;
                }
                decoded.push(json!({"name":clip["name"],"tracks":tracks}));
            }
            json!({"joints":skin["joints"],"bind":matrices,"clips":decoded})
        }
        _ => return None,
    };
    let images = match images(&doc, data.bin) {
        Ok(images) => images,
        Err(reason) => return reject(reason),
    };
    let nodes = array(&doc, "nodes")?;
    if nodes.iter().any(|n| {
        ["camera", "weights", "extensions"]
            .iter()
            .any(|key| n.get(key).is_some())
    }) {
        return None;
    }
    let scene = array(&doc, "scenes")?.get(field(&doc, "scene", 0)?)?;
    let roots = scene["nodes"].as_array()?;
    if roots.is_empty() || roots.len() > nodes.len() {
        return None;
    }
    let materials = array(&doc, "materials")?;
    let meshes = array(&doc, "meshes")?;
    let mut primitives = Vec::new();
    let mut vertex_budget = 32768usize;
    let mut index_budget = 98304usize;
    for (mesh, m) in meshes.iter().enumerate() {
        let parts = m["primitives"].as_array()?;
        if parts.is_empty() {
            return None;
        }
        for p in parts {
            if field(p, "mode", 4)? != 4
                || p.get("targets").is_some()
                || p.get("extensions").is_some()
            {
                return None;
            }
            let attrs = &p["attributes"];
            if attrs.as_object()?.keys().any(|s| {
                !matches!(
                    s.as_str(),
                    "COLOR_0" | "POSITION" | "NORMAL" | "TEXCOORD_0" | "JOINTS_0" | "WEIGHTS_0"
                )
            }) {
                return None;
            }
            let pos = data.access(&attrs["POSITION"], "VEC3")?;
            vertex_budget = vertex_budget.checked_sub(pos.count)?;
            let mut indices = Vec::new();
            if let Some(id) = p.get("indices") {
                let a = data.access(id, "SCALAR")?;
                index_budget = index_budget.checked_sub(a.count)?;
                for i in 0..a.count {
                    let mut raw = [0u8; 4];
                    raw[..a.size].copy_from_slice(a.get(i)?);
                    let value = u32::from_le_bytes(raw);
                    if value as usize >= pos.count {
                        return None;
                    }
                    indices.push(value);
                }
            } else {
                index_budget = index_budget.checked_sub(pos.count)?;
                indices.extend(0..pos.count as u32);
            }
            if !indices.len().is_multiple_of(3) {
                return None;
            }
            let normal = match attrs.get("NORMAL") {
                Some(id) => Some(data.access(id, "VEC3")?),
                None => None,
            };
            let uv = match attrs.get("TEXCOORD_0") {
                Some(id) => Some(data.access(id, "VEC2")?),
                None => None,
            };
            if normal.as_ref().is_some_and(|a| a.count != pos.count)
                || uv.as_ref().is_some_and(|a| a.count != pos.count)
            {
                return None;
            }
            let mut vertices = Vec::with_capacity(pos.count);
            for i in 0..pos.count {
                let [x, y, z] = pos.floats(i)?;
                let [nx, ny, nz] = match &normal {
                    Some(a) => a.floats(i)?,
                    None => [0.; 3],
                };
                let [u, v] = match &uv {
                    Some(a) => a.floats(i)?,
                    None => [0.; 2],
                };
                vertices.push([x, y, z, u, nx, ny, nz, v]);
            }
            let mut color = json!([1, 1, 1, 1]);
            let (mut texture, mut double_sided, mut cutoff) = (None, false, None);
            if let Some(id) = p.get("material") {
                let material = materials.get(number(id)?)?;
                if !material.is_object() {
                    return None;
                }
                double_sided = match material.get("doubleSided") {
                    Some(value) => value.as_bool()?,
                    None => false,
                };
                let pbr = &material["pbrMetallicRoughness"];
                if let Some(info) = pbr.get("baseColorTexture") {
                    let index = field(info, "index", usize::MAX)?;
                    if index >= images.len() {
                        return None;
                    }
                    if field(info, "texCoord", 0)? != 0 || uv.is_none() {
                        return reject("Textured primitives need TEXCOORD_0");
                    }
                    texture = Some(index);
                }
                if let Some(c) = pbr.get("baseColorFactor") {
                    color = c.clone();
                }
                if material.get("alphaMode").is_some_and(|m| m == "MASK") {
                    let value = match material.get("alphaCutoff") {
                        Some(value) => value.as_f64()?,
                        None => 0.5,
                    };
                    if !(0.0..=1.0).contains(&value) {
                        return reject("alphaCutoff must lie between 0 and 1");
                    }
                    if texture.is_none() || color[3].as_f64()? != 1.0 {
                        return reject(
                            "Cutout materials need a base color texture and an opaque factor",
                        );
                    }
                    // The smallest texel alpha that is drawn; 0 draws them all.
                    cutoff = Some((value * 255.0).ceil() as u8);
                }
            }
            let mut influences = Vec::new();
            if !rig.is_null() {
                let j = data.access(&attrs["JOINTS_0"], "JOINTS")?;
                let w = data.access(&attrs["WEIGHTS_0"], "VEC4")?;
                if normal.is_none() || j.count != pos.count || w.count != pos.count {
                    return None;
                }
                for i in 0..pos.count {
                    influences.push((j.get(i)?.to_vec(), w.floats::<4>(i)?));
                }
            } else if attrs.get("JOINTS_0").is_some() || attrs.get("WEIGHTS_0").is_some() {
                return None;
            }
            let mut colors = Vec::new();
            if let Some(id) = attrs.get("COLOR_0") {
                let a = data.access(id, "VEC4")?;
                if normal.is_none() || a.count != pos.count {
                    return None;
                }
                for i in 0..a.count {
                    colors.push(a.floats::<4>(i)?);
                }
            }
            if cutoff.is_some() && colors.iter().any(|c| c[3] != 1.0) {
                return reject("Cutout materials need opaque vertex colors");
            }
            let mut primitive = json!({"colors":colors,"influences":influences,"mesh":mesh,"vertices":vertices,"indices":indices,"color":color,"flat":normal.is_none()});
            if let Some(index) = texture {
                primitive["texture"] = json!(index);
            }
            if double_sided {
                primitive["double_sided"] = json!(true);
            }
            if let Some(cutoff) = cutoff {
                primitive["cutoff"] = json!(cutoff);
            }
            primitives.push(primitive);
        }
    }
    let mut model = json!({"rig":rig,"format":"glb","nodes":nodes,"roots":roots,"primitives":primitives,
        "meshes":meshes.len(),"materials":materials.len()});
    let mut pixels = Vec::new();
    if !images.is_empty() {
        model["textures"] = images
            .iter()
            .map(|(i, wrap)| json!({"width":i.width,"height":i.height,"wrap":wrap}))
            .collect();
        for (image, _) in images {
            pixels.extend(image.rgba);
        }
    }
    Some((model, pixels))
}
