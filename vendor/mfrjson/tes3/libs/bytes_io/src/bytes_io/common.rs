#[doc(hidden)]
pub unsafe trait AsRepr
where
    Self: Copy + Sized + TryFrom<Self::Repr>,
    Self::Repr: Copy + Sized,
{
    type Repr;

    fn as_repr_array<const N: usize>(array: &[Self; N]) -> &[Self::Repr; N] {
        unsafe { &*array.as_ptr().cast() }
    }

    fn from_repr_array<const N: usize>(array: [Self::Repr; N]) -> Result<[Self; N], &'static str> {
        for value in &array {
            if Self::try_from(*value).is_err() {
                return Err("invalid enum variant");
            }
        }
        Ok(unsafe { *array.as_ptr().cast() })
    }
}

pub static BAD_ENUMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[doc(hidden)]
pub fn note_bad_enum(name: &str, value: i64) {
    BAD_ENUMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if QUIET.load(std::sync::atomic::Ordering::Relaxed) { return; }
    eprintln!("warning: invalid {name} value {value}, replaced with default");
}

pub static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
