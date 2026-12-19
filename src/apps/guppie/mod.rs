//! Experimental native Guppie compiler components.
pub mod native_logic;
pub mod native_models;
pub mod native_scene;
pub mod native_sidemaps;
pub mod native_3d;
pub mod native_ui;
pub mod native_bindings;
#[path = "../../../runtime/guppie/voxel.rs"]
pub mod voxel;
#[path = "../../../runtime/guppie/sidemap.rs"]
pub mod sidemap;
#[path = "../../../runtime/guppie/point_lights.rs"]
pub mod point_lights;
#[cfg(not(target_arch = "wasm32"))]
pub mod interpreter;
#[cfg(all(not(target_arch = "wasm32"), feature = "guppie-preview"))]
pub mod preview;
