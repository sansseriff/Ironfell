//! The tests that register real fonts with `iron_text`'s process-wide engine.
//! A binary of their own: in `suite`, registering would change every other
//! test's text measure partway through the run.

mod design;
mod layout;
#[allow(dead_code)]
mod page;
mod table;
mod text;
#[allow(dead_code)]
mod told;
