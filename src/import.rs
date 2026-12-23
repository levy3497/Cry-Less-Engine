use crate::scene::{Result, error};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};

const MODULE: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/wasm32-unknown-unknown/release/cryless_importer.wasm"
));
const INPUT: usize = 16 << 20;
const JSON: usize = 4 << 20;
/// One 1024x1024 RGBA8 texture, after a zero byte.
const PIXELS: usize = 4 << 20;
const OUTPUT: usize = JSON + 1 + PIXELS;

fn decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, MODULE).ok()?;
    if module.imports().next().is_some() {
        return None;
    }
    let limits = StoreLimitsBuilder::new()
        .memory_size(96 << 20)
        .memories(1)
        .instances(1)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|limits| limits);
    store.set_fuel(700_000_000).ok()?;
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .ok()?;
    let memory = instance.get_memory(&store, "memory")?;
    let allocate = instance
        .get_typed_func::<u32, u32>(&store, "allocate")
        .ok()?;
    let offset = allocate.call(&mut store, input.len() as u32).ok()?;
    memory.write(&mut store, offset as usize, input).ok()?;
    let decode = instance.get_typed_func::<(), u64>(&store, "decode").ok()?;
    let result = decode.call(&mut store, ()).ok()?;
    let len = result as u32 as usize;
    if !(1..=OUTPUT).contains(&len) {
        return None;
    }
    let mut bytes = vec![0; len];
    memory
        .read(&store, (result >> 32) as usize, &mut bytes)
        .ok()?;
    Some(bytes)
}

pub fn worker() -> ExitCode {
    // Windows executable entry stacks can be smaller than Rust test threads.
    thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(run_worker)
        .ok()
        .and_then(|worker| worker.join().ok())
        .unwrap_or(ExitCode::FAILURE)
}

fn run_worker() -> ExitCode {
    let mut bytes = Vec::new();
    if io::stdin()
        .take(INPUT as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > INPUT
    {
        return ExitCode::FAILURE;
    }
    match decode(&bytes) {
        Some(output) if io::stdout().write_all(&output).is_ok() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

fn isolated(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > INPUT {
        return None;
    }
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg("--import-worker")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(bytes));
        let reader = scope.spawn(move || {
            let mut output = Vec::new();
            stdout
                .take(OUTPUT as u64 + 1)
                .read_to_end(&mut output)
                .ok()?;
            (output.len() <= OUTPUT).then_some(output)
        });
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return None,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        writer.join().ok()?.ok()?;
        reader.join().ok()?
    })
}

/// What the worker described, plus the texture pixels of a textured model.
pub struct Decoded {
    pub output: Value,
    pub pixels: Vec<u8>,
}

impl From<Value> for Decoded {
    fn from(output: Value) -> Self {
        Self {
            output,
            pixels: Vec::new(),
        }
    }
}

fn split(mut bytes: Vec<u8>) -> Option<Decoded> {
    // JSON text never contains a zero byte.
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let pixels = bytes.split_off((end + 1).min(bytes.len()));
    bytes.truncate(end);
    if bytes.len() > JSON || pixels.len() > PIXELS {
        return None;
    }
    Some(Decoded {
        output: serde_json::from_slice(&bytes).ok()?,
        pixels,
    })
}

pub fn inspect(bytes: &[u8]) -> Result<Decoded> {
    let failure = |cause: &str| error("invalid_asset", cause, "Check format, size and integrity");
    let decoded = isolated(bytes)
        .and_then(split)
        .ok_or_else(|| failure("Isolated decoder rejected the asset"))?;
    match decoded.output["rejected"].as_str() {
        Some(reason) => Err(failure(reason)),
        None => Ok(decoded),
    }
}

#[cfg(test)]
pub(crate) fn decode_fixture(bytes: &[u8]) -> Decoded {
    split(decode(bytes).unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn security_rejects_oversized_worker_input() {
        assert!(isolated(&vec![0; INPUT + 1]).is_none());
    }

    #[test]
    fn security_guest_handles_full_json_budget_without_native_recursion() {
        let mut bytes = b"glTF".to_vec();
        let size = 128 * 1024u32;
        for value in [2, size + 28, size, 0x4e4f534a] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.resize(20 + size as usize, b' ');
        bytes[20..22].copy_from_slice(b"{}");
        bytes.extend([0; 8]);
        bytes[24 + size as usize..].copy_from_slice(&0x004e4942_u32.to_le_bytes());
        assert!(decode(&bytes).is_none());
    }

    #[test]
    fn security_guest_has_no_imports() {
        let engine = Engine::default();
        let module = Module::new(&engine, MODULE).unwrap();
        assert_eq!(module.imports().count(), 0);
        assert!(decode(b"not an image").is_none());
        assert!(decode(b"P6\n1 1\n255\nabc").is_some());
    }
}
