use crate::scene::{Result, error};
use winit::dpi::PhysicalSize;

const MAX_EDGE: u32 = 4096;
const WINDOWED_PIXELS: u32 = 1920 * 1080;
const FULLSCREEN_PIXELS: u32 = 3840 * 2160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Resolution {
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Default for Resolution {
    fn default() -> Self {
        Self {
            width: 768,
            height: 512,
        }
    }
}

impl Resolution {
    pub(crate) fn request(width: Option<u32>, height: Option<u32>) -> Result<Self> {
        match (width, height) {
            (None, None) => Ok(Self::default()),
            (Some(width), Some(height)) if Self::within_budget(width, height, WINDOWED_PIXELS) => {
                Ok(Self { width, height })
            }
            _ => Err(error(
                "invalid_config",
                "Expected both dimensions in 1..=4096 and at most 2073600 pixels",
                "Supply width and height together or omit both",
            )),
        }
    }

    pub(super) fn effective(
        size: PhysicalSize<u32>,
        max_texture_edge: u32,
        fullscreen: bool,
    ) -> Result<Self> {
        let PhysicalSize { width, height } = size;
        let budget = if fullscreen {
            FULLSCREEN_PIXELS
        } else {
            WINDOWED_PIXELS
        };
        if !Self::within_budget(width, height, budget) || width.max(height) > max_texture_edge {
            let mut failure = error(
                "surface_size",
                "Window size is empty or exceeds the render limits",
                "Check the display scale or request a supported size and retry",
            );
            failure["width"] = width.into();
            failure["height"] = height.into();
            failure["max_texture_edge"] = max_texture_edge.into();
            return Err(failure);
        }
        Ok(Self { width, height })
    }

    fn within_budget(width: u32, height: u32, budget: u32) -> bool {
        (1..=MAX_EDGE).contains(&width)
            && (1..=MAX_EDGE).contains(&height)
            && width
                .checked_mul(height)
                .is_some_and(|pixels| pixels <= budget)
    }

    pub(crate) fn physical(self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.width, self.height)
    }

    pub(super) fn aspect(self) -> f32 {
        self.width as f32 / self.height as f32
    }
}
