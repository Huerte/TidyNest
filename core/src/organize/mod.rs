//! Tidying a folder: decide what each thing is, show a preview, move, undo.

mod classify;
mod moves;
mod plan;

pub use moves::{apply, can_undo, undo, Report};
pub use plan::{build, Item, Plan, Status};

pub(crate) use classify::{category_of_ext, extension, stem};
