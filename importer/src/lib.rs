use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;

pub fn inspect(bytes: &[u8]) -> Option<Value> {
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
