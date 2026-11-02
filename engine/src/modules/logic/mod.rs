//! Logic: modules that make one signal of others, by a rule or a table, each in a file of its own.
//! Of gates (docs/engine/graph.md): the logic gate, the counter, the probability gate, and the
//! flip-flop; of any signal: the comparator, the math module, the function, and the map. Every one
//! follows the voicing of its inputs. The alternator, which counts notes, is with the modulators.

mod code;
mod comparator;
mod counter;
mod flip_flop;
mod function;
mod logic;
mod map;
mod math;
mod probability_gate;

pub use code::{
    CodeModule, CodeReset, CodeSource, CodeUnit, MOST_VARIABLES, Variable, VariableKind, VariableType, library_from,
    library_text,
};
pub use comparator::Comparator;
pub use counter::Counter;
pub use flip_flop::FlipFlop;
pub use function::{FUNCTION_PLACES, Function, FunctionRange};
pub use logic::{Logic, LogicOperator};
pub use map::{Lookup, MOST_ENTRIES, Map};
pub use math::{Math, MathOperator};
pub use probability_gate::ProbabilityGate;
