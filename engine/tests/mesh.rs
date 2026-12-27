// The engine library only compiles for wasm. Run the renderer's unit tests natively.
#![allow(dead_code, unexpected_cfgs)]
type ImageRef = u64;
use glam::UVec2;
#[path = "../../core/render/recording.rs"]
mod display_list;
#[path = "../../core/render/mesh.rs"]
mod mesh;
#[path = "../../core/render/target.rs"]
mod target;
#[path = "../../core/render/pool.rs"]
mod pool;
#[path = "../../core/render/retained_buffer.rs"]
mod retained_buffer;
