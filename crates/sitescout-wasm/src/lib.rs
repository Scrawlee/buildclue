//! The detection as WebAssembly, for the npm package and the Go module.
//!
//! The caller writes its input at the address `alloc` returns; the other
//! functions take it over and return the address and length of their answer,
//! packed in one integer, to be given back to `free`.

// Elsewhere, its `free` would replace the one of the system.
#![cfg(target_arch = "wasm32")]

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` and `len` are those of an answer, or come from `alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller gives back a boxed slice of this length, once.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn detect(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::detect) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn detect_all(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::detect_all) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn files_to_read(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::files_to_read) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::check) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn files_to_check(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::files_to_check) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn explain(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::explain) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn needs(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::needs) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn diagnose(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: passed on from the caller.
    unsafe { answer(ptr, len, sitescout_json::diagnose) }
}

/// # Safety
/// `ptr` and `len` come from `alloc`, and are not used again.
unsafe fn answer(ptr: *mut u8, len: usize, run: fn(&[u8]) -> String) -> u64 {
    // SAFETY: `alloc` made this boxed slice, and the caller gives it up.
    let input = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    let out = run(&input).into_bytes().into_boxed_slice();
    let len = out.len() as u64;
    let address = Box::into_raw(out).cast::<u8>() as u64;
    address << 32 | len
}
