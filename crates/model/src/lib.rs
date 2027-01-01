#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! NoteCraft model (layer L0): the vocabulary every other crate shares.
//!
//! Node kinds, page formats, the rules for folder and file names, ids, time, and
//! a few small text helpers. No file system access and no dependencies.

pub mod anchors;
pub mod calendar;
pub mod color;
pub mod container;
pub mod format;
pub mod group;
pub mod id;
pub mod justify;
pub mod kind;
pub mod kv;
pub mod linked;
pub mod names;
pub mod paper;
pub mod styles;
pub mod tablecols;
pub mod tag;
pub mod text;
pub mod time;

pub use color::NodeColor;
pub use container::Container;
pub use format::{FormatError, PageFormat};
pub use kind::NodeKind;
pub use styles::{StyleDef, StyleKind, StylePreset, StyleSet};
pub use tag::{CustomTag, Tag};
pub use text::{Dir, direction, direction_in};
