#![recursion_limit = "512"]
//! Tuck for Windows. `core` is plain maths and state with no Windows calls, `sys` talks to Windows, `data` keeps the
//! user's things. All of them reach the island through `bus`.
pub mod bus;
pub mod core;
pub mod data;
pub mod install;
pub mod keep;
pub mod sys;
pub mod ui;
pub mod widgets;
