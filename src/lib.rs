pub mod refsync;
pub mod fileio;
pub mod core;
pub mod csexport;
pub mod mwscript;
pub mod mwscript_data;
pub mod scriptenv;

pub mod pgrid;

static RU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// язык интерфейса (для текстов, которые формирует библиотека): true - русский
pub fn is_ru() -> bool { RU.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_ru(on: bool) { RU.store(on, std::sync::atomic::Ordering::Relaxed); }
