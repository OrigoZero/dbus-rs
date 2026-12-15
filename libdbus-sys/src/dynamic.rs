//! Run-time loading of libdbus, the `dlopen` feature.
//!
//! The crate links no library: the first call to [`is_available`] or to any
//! libdbus function opens `libdbus-1.so.3` with `dlopen`, and each function looks
//! its symbol up with `dlsym` on its first call. A program built this way
//! starts on a system without libdbus, asks [`is_available`] before it uses D-Bus,
//! and runs without D-Bus where the answer is no.

use std::os::raw::c_void;
use std::sync::atomic::{AtomicPtr, AtomicU8, Ordering};

const LIBRARY_C: &[u8] = b"libdbus-1.so.3\0";

const UNTRIED: u8 = 0;
const LOADED: u8 = 1;
const MISSING: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNTRIED);
static HANDLE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// The library handle, opening the library on the first call. The answer of
/// that first attempt holds for the life of the process.
fn handle() -> Option<*mut c_void> {
    match STATE.load(Ordering::Acquire) {
        LOADED => Some(HANDLE.load(Ordering::Acquire)),
        MISSING => None,
        _ => {
            // SAFETY: the name is a NUL-terminated string.
            let handle = unsafe {
                libc::dlopen(LIBRARY_C.as_ptr().cast(), libc::RTLD_NOW | libc::RTLD_GLOBAL)
            };
            if handle.is_null() {
                STATE.store(MISSING, Ordering::Release);
                None
            } else {
                HANDLE.store(handle, Ordering::Release);
                STATE.store(LOADED, Ordering::Release);
                Some(handle)
            }
        }
    }
}

/// Whether libdbus is loaded: `true` once the library opened, `false` on a
/// system that does not have it. Every libdbus function panics where this is
/// `false`, so a caller asks it before the first libdbus call.
pub fn is_available() -> bool {
    handle().is_some()
}

/// The address of one libdbus function, looked up on its first use.
#[doc(hidden)]
pub struct Symbol {
    /// The function's name, NUL-terminated.
    name: &'static str,
    address: AtomicPtr<c_void>,
}

impl Symbol {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self { name, address: AtomicPtr::new(std::ptr::null_mut()) }
    }

    /// The function's address. Panics when libdbus is not loaded or does
    /// not export the function.
    #[doc(hidden)]
    pub fn address(&self) -> *mut c_void {
        let address = self.address.load(Ordering::Acquire);
        if !address.is_null() {
            return address;
        }
        let name = self.name.trim_end_matches('\0');
        let Some(handle) = handle() else {
            panic!(
                "{} is not loaded, so `{}` cannot be called: ask libdbus_sys::is_available() before using D-Bus",
                crate::LIBRARY,
                name
            );
        };
        // SAFETY: the handle came from dlopen and the name is NUL-terminated.
        let address = unsafe { libc::dlsym(handle, self.name.as_ptr().cast()) };
        if address.is_null() {
            panic!("{} has no function `{}`", crate::LIBRARY, name);
        }
        self.address.store(address, Ordering::Release);
        address
    }
}

/// One libdbus function, as a Rust function of the same name and signature that
/// calls the library's function through its looked-up address. A variadic
/// function takes its fixed arguments.
macro_rules! dynamic_function {
    (pub fn $name:ident($($arg:ident : $ty:ty),+ , ...) $(-> $ret:ty)?;) => {
        #[inline]
        pub unsafe fn $name($($arg: $ty),+) $(-> $ret)? {
            static SYMBOL: $crate::dynamic::Symbol =
                $crate::dynamic::Symbol::new(concat!(stringify!($name), "\0"));
            // SAFETY: the symbol is the C function this signature declares.
            let function: unsafe extern "C" fn($($ty),+ , ...) $(-> $ret)? =
                unsafe { std::mem::transmute(SYMBOL.address()) };
            unsafe { function($($arg),+) }
        }
    };
    (pub fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;) => {
        #[inline]
        pub unsafe fn $name($($arg: $ty),*) $(-> $ret)? {
            static SYMBOL: $crate::dynamic::Symbol =
                $crate::dynamic::Symbol::new(concat!(stringify!($name), "\0"));
            // SAFETY: the symbol is the C function this signature declares.
            let function: unsafe extern "C" fn($($ty),*) $(-> $ret)? =
                unsafe { std::mem::transmute(SYMBOL.address()) };
            unsafe { function($($arg),*) }
        }
    };
}

/// The libdbus function declarations, each loaded at run time.
macro_rules! functions {
    (pub fn $name:ident($($arg:ident : $ty:ty),+ , ...) $(-> $ret:ty)?;) => {
        dynamic_function! { pub fn $name($($arg: $ty),+ , ...) $(-> $ret)?; }
    };
    ($(pub fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
        $(dynamic_function! { pub fn $name($($arg: $ty),*) $(-> $ret)?; })*
    };
}
