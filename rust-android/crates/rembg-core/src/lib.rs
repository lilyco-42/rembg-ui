#![no_std]

extern crate alloc;

mod compose;
mod cutout;
mod types;

pub use compose::process_rgba;
pub use types::{
    default_presets, parse_hex_rgb, CutoutMode, CutoutOpts, CutoutStats, PresetInfo, ProductOpts,
    RembgError, RgbaImage,
};
