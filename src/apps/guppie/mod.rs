//! Experimental native Guppie compiler components.
pub mod game_models;
#[cfg(not(target_arch = "wasm32"))]
pub mod interpreter;
pub mod native_3d;
pub mod native_bindings;
pub mod native_logic;
pub(crate) mod native_persistence;
pub mod native_models;
pub mod native_scene;
pub mod native_sidemaps;
pub mod native_ui;
#[path = "../../../runtime/guppie/point_lights.rs"]
pub mod point_lights;
#[cfg(all(not(target_arch = "wasm32"), feature = "guppie-preview"))]
pub mod preview;
#[path = "../../../runtime/guppie/shared_record.rs"]
pub mod shared_record;
#[path = "../../../runtime/guppie/sidemap.rs"]
pub mod sidemap;
#[path = "../../../runtime/guppie/voxel.rs"]
pub mod voxel;

pub(crate) mod dynamic_scene;
