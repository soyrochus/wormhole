#![feature(proc_macro_hygiene)]
use vstd::prelude::*;

#[path = "../src/office/isolation.rs"]
mod isolation;
#[path = "../src/office/ownership.rs"]
mod ownership;
#[path = "../src/segment/pieces.rs"]
mod pieces;
#[path = "../src/routing.rs"]
mod routing;
#[path = "../src/office/splice.rs"]
mod splice;
