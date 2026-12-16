//! Image Scaling pure logic (port of the web page's `ImageScaling` utilities and inline math).
//!
//! No egui, windowing, file dialogs or image decoding live here. The UI layer drives state and
//! rendering from these types and functions.

pub mod compute;
pub mod export;
pub mod geometry;
pub mod model;
pub mod undo;
pub mod units;

pub use compute::*;
pub use export::*;
pub use geometry::*;
pub use model::*;
pub use undo::*;
pub use units::*;
