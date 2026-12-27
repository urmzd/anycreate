//! The film language: a script goes in, a [`Film`] comes out. Nothing here draws.

mod film;
mod library;
mod script;

pub use film::*;
pub use library::{Entry, LIB, LIBRARY, Library, Look, Opt, Options, Ordered, Tool};
pub use script::{Deaf, Ears, Loaded, ScriptError, load, run, run_with};
