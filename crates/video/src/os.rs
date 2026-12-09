//! Opening a shared library at run time: `dlopen` on Unix, `LoadLibraryExW` on Windows.
//! No crate is needed for these few calls.

use std::ffi::{CStr, OsStr, OsString, c_void};
use std::path::{Path, PathBuf};

/// A shared library that stays loaded for the life of the process. It is never closed:
/// libmpv starts threads of its own, and unloading code they may still run would be unsound.
pub struct Library {
    handle: *mut c_void,
}

// SAFETY: the handle is only passed to `dlsym` / `GetProcAddress`, which are thread-safe,
// and it is never closed.
unsafe impl Send for Library {}
// SAFETY: as above; `&Library` allows nothing but symbol lookups.
unsafe impl Sync for Library {}

impl Library {
    /// Opens the library at `path`. The error says why, for the log.
    pub fn open(path: &OsStr) -> Result<Self, String> {
        let handle = sys::open(path)?;
        Ok(Self { handle })
    }

    /// The raw address of `name`; NULL when the library has none.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn address(&self, name: &CStr) -> *mut c_void {
        sys::symbol(self.handle, name.as_ptr())
    }

    /// The address of `name`, read as `T`.
    ///
    /// # Safety
    ///
    /// `T` must be a function pointer type whose signature and calling convention match the
    /// symbol's C declaration.
    pub unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T, String> {
        if size_of::<T>() != size_of::<*mut c_void>() {
            return Err(format!(
                "{} is not read as a pointer",
                name.to_string_lossy()
            ));
        }
        let pointer = sys::symbol(self.handle, name.as_ptr());
        if pointer.is_null() {
            return Err(format!("{} is missing", name.to_string_lossy()));
        }
        // SAFETY: `T` has the size of a pointer (checked above) and, by the caller's
        // promise, is the function pointer type of this symbol.
        Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&pointer) })
    }
}

/// File names of libmpv, newest ABI first.
#[cfg(target_os = "macos")]
const NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];
#[cfg(windows)]
const NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"];
#[cfg(all(unix, not(target_os = "macos")))]
const NAMES: &[&str] = &["libmpv.so.2", "libmpv.so"];

/// Folders where package managers put libmpv. Only absolute paths are tried, so a library
/// in the current folder is never picked up by accident.
#[cfg(target_os = "macos")]
const SYSTEM_DIRS: &[&str] = &["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"];
#[cfg(windows)]
const SYSTEM_DIRS: &[&str] = &[];
#[cfg(all(unix, not(target_os = "macos")))]
const SYSTEM_DIRS: &[&str] = &[
    "/usr/lib",
    "/usr/lib64",
    "/usr/local/lib",
    "/usr/lib/x86_64-linux-gnu",
    "/usr/lib/aarch64-linux-gnu",
];

/// Where to look for libmpv, in order: `DUCKLY_LIBMPV` (a full path, for development),
/// next to the executable (and in `../Frameworks` of a macOS app bundle), then the
/// package managers' folders.
pub fn candidates() -> Vec<OsString> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    paths(std::env::var_os("DUCKLY_LIBMPV"), exe_dir.as_deref())
}

fn paths(chosen: Option<OsString>, exe_dir: Option<&Path>) -> Vec<OsString> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe_dir {
        dirs.push(dir.to_path_buf());
        if cfg!(target_os = "macos") {
            dirs.push(dir.join("../Frameworks"));
        }
    }
    dirs.extend(SYSTEM_DIRS.iter().map(PathBuf::from));
    chosen
        .into_iter()
        .chain(dirs.iter().flat_map(|dir| {
            NAMES
                .iter()
                .map(move |name| dir.join(name).into_os_string())
        }))
        .collect()
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    /// Resolve every symbol at once, so a broken library fails here and not mid-playback.
    const RTLD_NOW: c_int = 2;

    pub fn open(path: &OsStr) -> Result<*mut c_void, String> {
        let name = CString::new(path.as_bytes()).map_err(|_| "a path with a NUL byte")?;
        // SAFETY: `name` is a valid C string for the duration of the call.
        let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
        if handle.is_null() {
            // SAFETY: `dlerror` returns NULL or a C string valid until the next dl call on
            // this thread; it is copied at once.
            let reason = unsafe { dlerror() };
            let reason = if reason.is_null() {
                "unknown reason".to_owned()
            } else {
                // SAFETY: not NULL, so a valid C string (see above).
                unsafe { CStr::from_ptr(reason) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(reason);
        }
        Ok(handle)
    }

    pub fn symbol(handle: *mut c_void, name: *const c_char) -> *mut c_void {
        // SAFETY: `handle` came from `dlopen` and is never closed; `name` is a C string.
        unsafe { dlsym(handle, name) }
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::{OsStr, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    /// Look for the DLLs libmpv needs in libmpv's own folder.
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

    pub fn open(path: &OsStr) -> Result<*mut c_void, String> {
        let wide: Vec<u16> = path.encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 string for the duration of the call.
        let handle = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        if handle.is_null() {
            // SAFETY: no arguments; reads this thread's last error code.
            let code = unsafe { GetLastError() };
            return Err(format!("Windows error {code}"));
        }
        Ok(handle)
    }

    pub fn symbol(handle: *mut c_void, name: *const c_char) -> *mut c_void {
        // SAFETY: `handle` came from `LoadLibraryExW` and is never freed; `name` is a C
        // string.
        unsafe { GetProcAddress(handle, name) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_library_comes_first_then_the_app_folder() {
        let list = paths(
            Some(OsString::from("/x/libmpv.dylib")),
            Some(Path::new("/app")),
        );
        assert_eq!(list.first(), Some(&OsString::from("/x/libmpv.dylib")));
        let second = list.get(1).map(PathBuf::from).unwrap();
        assert!(second.starts_with("/app"));
        assert!(list.len() > NAMES.len());
    }

    #[test]
    #[cfg(unix)]
    fn only_absolute_paths_are_tried() {
        for path in paths(None, Some(Path::new("/app"))) {
            assert!(Path::new(&path).is_absolute(), "{path:?}");
        }
    }

    #[test]
    fn a_missing_library_is_an_error_not_a_crash() {
        assert!(Library::open(OsStr::new("/nonexistent/libmpv-test.so")).is_err());
    }
}
