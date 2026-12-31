#[cfg(not(target_arch = "wasm32"))]
pub mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{
    abi as native_extensions, actions as native_actions, artifact as native_artifact,
    worker as native_extension_worker,
};
pub mod apps;
pub mod arithmetic;
#[cfg(not(target_arch = "wasm32"))]
pub mod background_jobs;
#[cfg(feature = "browser-compiler")]
pub mod browser_compiler;
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod builtins;
#[cfg(not(target_arch = "wasm32"))]
pub mod cache;
#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod core;
#[cfg(not(target_arch = "wasm32"))]
pub mod crud_web_fe;
#[cfg(not(target_arch = "wasm32"))]
pub mod environment;
pub mod equality;
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod execution;
#[cfg(not(target_arch = "wasm32"))]
pub mod lambda_main;
#[cfg(not(target_arch = "wasm32"))]
pub mod lan_invites;
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod memory;
pub mod object_syntax;
#[cfg(not(target_arch = "wasm32"))]
pub mod packages;
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod partitions;
pub mod pixelz;
pub mod rune_ast;
pub mod rune_parser;
#[cfg(not(target_arch = "wasm32"))]
pub mod service_supervisor;
pub mod source_syntax;
#[cfg(not(target_arch = "wasm32"))]
pub mod storage;
pub mod util;
#[cfg(not(all(target_arch = "wasm32", feature = "browser-compiler")))]
pub mod vectrune;
#[cfg(not(feature = "browser-compiler"))]
pub mod wasm;
