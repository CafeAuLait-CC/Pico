//! Pico 的图像核心，所有输入和输出均使用未预乘的 sRGB RGBA8。
extern crate self as pico;
#[macro_use]
extern crate pico_i18n;
pub mod alpha;
pub mod animation;
#[cfg(target_os = "macos")]
mod apple;
pub mod batch;
mod blur;
pub mod cleanup;
pub mod collage;
pub mod colors;
pub mod document;
pub mod edit;
pub mod files;
pub mod filters;
pub mod frame;
pub mod i18n;
pub mod markup;
pub mod mask;
mod sample;

pub mod backdrop;
pub mod compare;
mod composite;
pub mod compress;
mod feather;
pub mod geometry;
pub mod grade;
pub mod indexed;
pub mod ocr;
pub mod outline;
mod pixel_svg;
#[cfg(target_os = "macos")]
pub mod privacy;
pub mod refine;
pub mod remap;
pub mod scan;
pub mod sizing;
pub mod slices;
pub mod stamp;
#[cfg(target_os = "macos")]
pub mod subject;
pub mod tone;
pub mod transfer;
pub mod trim;
pub mod vector;

pub mod brush;
pub mod crop;
pub mod frames;
pub mod metadata;
pub mod pdf;
#[cfg(target_os = "macos")]
pub mod pdf_input;
pub mod poster;
pub mod qr;
pub mod repair;
pub mod stitch;
pub mod variants;
