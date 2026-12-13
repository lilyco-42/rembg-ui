#![no_std]

extern crate alloc;

mod compose;
mod cutout;
mod types;

pub use compose::{process_rgba, process_with_mask};
pub use types::{
    default_presets, parse_hex_rgb, CutoutMode, CutoutOpts, CutoutStats, GrayMask, PresetInfo,
    ProductOpts, RembgError, RgbaImage,
};
