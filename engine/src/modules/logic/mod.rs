//! Logic: modules that make one signal of others, by rule or by table.

mod comparator;
mod counter;
mod flip_flop;
mod function;
mod logic;
mod map;
mod math;
mod probability_gate;

pub use comparator::Comparator;
pub use counter::Counter;
pub use flip_flop::FlipFlop;
pub use function::{FUNCTION_PLACES, Function, FunctionRange};
pub use logic::{Logic, LogicOperator};
pub use map::{Lookup, MOST_ENTRIES, Map};
pub use math::{Math, MathOperator};
pub use probability_gate::ProbabilityGate;
