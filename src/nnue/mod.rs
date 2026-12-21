pub mod accumulator;
pub mod constants;
pub mod network;
pub mod scalar;
pub mod simd;

pub use accumulator::EvaluatorState;
pub use network::{Network, NetworkData};
pub use scalar::{evaluate_scalar, evaluate_scalar_detailed, DetailedEval};
pub use simd::active_backend_name;
