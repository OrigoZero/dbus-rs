//! The `dlopen` build loads libdbus on first use and calls through it.
#![cfg(feature = "dlopen")]

use libdbus_sys::*;
use std::ffi::CStr;
use std::ptr;

fn empty_error() -> DBusError {
    DBusError { name: ptr::null(), message: ptr::null(), dummy: 0, padding1: ptr::null() }
}

#[test]
fn a_loaded_library_sets_and_frees_an_error() {
    // The test host has libdbus installed; a host without it answers false
    // here and the calls below would panic.
    assert!(is_available(), "{} is installed on the test host", LIBRARY);
    let mut error = empty_error();
    assert_ne!(unsafe { dbus_threads_init_default() }, 0);
    unsafe { dbus_error_init(&mut error) };
    assert!(error.name.is_null());
    // dbus_set_error is variadic: it takes its fixed arguments here.
    unsafe {
        dbus_set_error(
            &mut error,
            b"org.example.Error\0".as_ptr().cast(),
            b"zero %%\0".as_ptr().cast(),
        )
    };
    assert_eq!(unsafe { CStr::from_ptr(error.name) }.to_str().unwrap(), "org.example.Error");
    assert_eq!(unsafe { CStr::from_ptr(error.message) }.to_str().unwrap(), "zero %");
    unsafe { dbus_error_free(&mut error) };
    assert!(error.name.is_null());
}
