#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(not(windows))]
fn main() { eprintln!("MFRCS: окно доступно только в Windows"); }
#[cfg(windows)]
mod app;
#[cfg(windows)]
fn main() { app::run(); }
