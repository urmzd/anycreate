//! The film language: a script goes in, a [`Film`] comes out. Nothing here draws.

mod film;
mod library;
pub mod packs;
mod script;

pub use film::*;
pub use library::{Entry, LIB, LIBRARY, Library, Look, Opt, Options, Ordered, Tool};
pub use packs::{Pack, Shelf};
pub use script::{Deaf, Ears, Loaded, ScriptError, Setting, load, run, run_with};
