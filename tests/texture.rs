//! Textured models through the real isolated worker.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

/// The example quad with its image replaced; it is the last part of the buffer.
fn glb(image: &[u8]) -> Vec<u8> {
    let base = include_bytes!("../examples/projects/textured/assets/quad.glb");
    let json_end = 20 + u32::from_le_bytes(base[12..16].try_into().unwrap()) as usize;
    let mut doc: Value = serde_json::from_slice(&base[20..json_end]).unwrap();
    let start = doc["bufferViews"][4]["byteOffset"].as_u64().unwrap() as usize;
    let mut bin = base[json_end + 8..json_end + 8 + start].to_vec();
    bin.extend(image);
    doc["bufferViews"][4]["byteLength"] = json!(image.len());
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    bin.resize(bin.len().next_multiple_of(4), 0);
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

fn png(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_filter(png::Filter::Paeth);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<_> = (0..size)
        .flat_map(|y| (0..size).map(move |x| [(x ^ y) as u8, x as u8, y as u8, 255]))
        .flatten()
        .collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    out
}

#[test]
fn largest_texture_is_accepted_and_refusals_give_the_reason() {
    let root = std::env::temp_dir().join(format!("cryless-texture-{}", std::process::id()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let image = png(1024);
    std::fs::write(root.join("assets/large.glb"), glb(&image)).unwrap();
    std::fs::write(root.join("assets/cut.glb"), glb(&image[..image.len() / 2])).unwrap();
    let manifest = json!({"schema":2,"id":"texture","assets":[
        {"id":"large","version":1,"path":"assets/large.glb"},
        {"id":"cut","version":1,"path":"assets/cut.glb"}]});
    std::fs::write(root.join("cryless.json"), manifest.to_string()).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_cryless"))
        .args(["session", "--project"])
        .arg(&root)
        .args(["--captures"])
        .arg(root.join("shots"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let inspect = |id: &str| json!({"schema":1,"request_id":id,"op":"asset.inspect","project_id":"texture","asset_id":id});
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"schema":1,"request_id":"open","op":"project.open"}),
        inspect("large"),
        inspect("cut"),
        json!({"schema":1,"request_id":"import","op":"scene.import","project_id":"texture","asset_id":"cut"}),
        json!({"schema":1,"request_id":"next","op":"scene.import","project_id":"texture","asset_id":"large"}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        replies[1]["data"]["texture"],
        json!([1024, 1024]),
        "{}",
        replies[1]
    );
    for reply in &replies[2..4] {
        assert_eq!(reply["error"]["code"], "invalid_asset", "{reply}");
        assert_eq!(reply["error"]["cause"], "Truncated or corrupt PNG texture");
    }
    // A partial scene from the refused import would make this one fail.
    assert_eq!(replies[4]["ok"], true, "{}", replies[4]["error"]);
    std::fs::remove_dir_all(root).unwrap();
}
