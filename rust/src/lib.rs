//! A Rust port of bruce, the graph optimizer behind the `flo.recommendation` word. Modules
//! follow the Python files, and types and functions keep the Python names.

pub mod graph_optimizer;
pub mod numerics;
pub mod py;
#[rustfmt::skip]
pub mod sema;
pub mod service;
pub mod source_hash;
