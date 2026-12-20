use crate::backend::data_dir;
use rspotify::Token;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

static LAST_TOKEN: Mutex<Option<String>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn activate() {
    ACTIVE.store(true, Ordering::SeqCst);
}

pub fn save(token: &Token) -> Result<(), String> {
    let mut last = LAST_TOKEN.lock().map_err(|e| e.to_string())?;
    if !ACTIVE.load(Ordering::SeqCst) {
        return Ok(());
    }
    if last.as_deref() == Some(&token.access_token) {
        return Ok(());
    }
    let plain = serde_json::to_vec(token).map_err(|e| e.to_string())?;
    let encrypted = protect(&plain, true)?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(data_dir().join("session.bin"), encrypted).map_err(|e| e.to_string())?;
    *last = Some(token.access_token.clone());
    Ok(())
}

pub fn load() -> Option<Token> {
    let bytes = std::fs::read(data_dir().join("session.bin")).ok()?;
    let plain = protect(&bytes, false).ok()?;
    serde_json::from_slice(&plain).ok()
}

pub fn clear() {
    let mut last = LAST_TOKEN.lock().unwrap();
    ACTIVE.store(false, Ordering::SeqCst);
    *last = None;
    let _ = std::fs::remove_file(data_dir().join("session.bin"));
}

#[cfg(target_os = "windows")]
fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use std::{ffi::c_void, ptr};
    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }
    let size = u32::try_from(bytes.len()).map_err(|_| "Session is too large")?;
    let input = Blob {
        size,
        data: bytes.as_ptr() as *mut u8,
    };
    let mut output = Blob {
        size: 0,
        data: ptr::null_mut(),
    };
    // DPAPI allocates the output. Copy it before releasing it with LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let result = std::slice::from_raw_parts(output.data, output.size as usize).to_vec();
        LocalFree(output.data.cast());
        Ok(result)
    }
}

#[cfg(not(target_os = "windows"))]
fn protect(_: &[u8], _: bool) -> Result<Vec<u8>, String> {
    Err("Secure session storage is available on Windows only.".into())
}
