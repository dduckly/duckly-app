//! Keeps the computer awake while a video plays: no display sleep, no system sleep, no
//! screen lock for being idle. mpv does this itself only for windows of its own, and
//! Duckly draws mpv's frames in its own window, so the player asks the system here.
//!
//! [`KeepAwake`] is a guard: the request stands while it lives and is withdrawn when it
//! is dropped. Where the system offers no way (or refuses), [`KeepAwake::new`] gives
//! `None` and nothing else changes.

/// While this lives, the system does not sleep or lock for being idle.
pub struct KeepAwake {
    /// Withdrawn when dropped.
    _request: platform::Request,
}

impl KeepAwake {
    /// Asks the system to stay awake; `reason` is what it may show (macOS's
    /// `pmset -g assertions`, Windows' `powercfg /requests`).
    pub fn new(reason: &str) -> Option<Self> {
        platform::Request::new(reason).map(|request| Self { _request: request })
    }
}

impl std::fmt::Debug for KeepAwake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeepAwake").finish_non_exhaustive()
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CString, OsStr, c_char, c_void};
    use std::sync::OnceLock;

    use crate::os::Library;

    const IOKIT: &str = "/System/Library/Frameworks/IOKit.framework/IOKit";
    const CORE_FOUNDATION: &str =
        "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    /// `kCFStringEncodingUTF8`.
    const UTF8: u32 = 0x0800_0100;
    /// `kIOPMAssertionLevelOn`.
    const LEVEL_ON: u32 = 255;

    type CreateString = unsafe extern "C" fn(*const c_void, *const c_char, u32) -> *const c_void;
    type Release = unsafe extern "C" fn(*const c_void);
    type CreateAssertion = unsafe extern "C" fn(*const c_void, u32, *const c_void, *mut u32) -> i32;
    type ReleaseAssertion = unsafe extern "C" fn(u32) -> i32;

    struct Api {
        create_string: CreateString,
        release: Release,
        create_assertion: CreateAssertion,
        release_assertion: ReleaseAssertion,
        // The libraries stay open for as long as the functions are used (forever).
        _iokit: Library,
        _core_foundation: Library,
    }

    fn api() -> Option<&'static Api> {
        static API: OnceLock<Option<Api>> = OnceLock::new();
        API.get_or_init(|| {
            let iokit = Library::open(OsStr::new(IOKIT)).ok()?;
            let core_foundation = Library::open(OsStr::new(CORE_FOUNDATION)).ok()?;
            // SAFETY: each type is the C signature of the named function.
            unsafe {
                Some(Api {
                    create_string: core_foundation.symbol(c"CFStringCreateWithCString").ok()?,
                    release: core_foundation.symbol(c"CFRelease").ok()?,
                    create_assertion: iokit.symbol(c"IOPMAssertionCreateWithName").ok()?,
                    release_assertion: iokit.symbol(c"IOPMAssertionRelease").ok()?,
                    _iokit: iokit,
                    _core_foundation: core_foundation,
                })
            }
        })
        .as_ref()
    }

    /// An IOKit power assertion that keeps the display (and so the system) awake.
    pub struct Request {
        id: u32,
    }

    impl Request {
        pub fn new(reason: &str) -> Option<Self> {
            let api = api()?;
            let kind = CString::new("PreventUserIdleDisplaySleep").ok()?;
            let name = CString::new(reason).ok()?;
            // SAFETY: both are C strings; a NULL allocator is the default one.
            let (kind, name) = unsafe {
                (
                    (api.create_string)(std::ptr::null(), kind.as_ptr(), UTF8),
                    (api.create_string)(std::ptr::null(), name.as_ptr(), UTF8),
                )
            };
            if kind.is_null() || name.is_null() {
                // SAFETY: each is released once, only when it was made.
                unsafe {
                    if !kind.is_null() {
                        (api.release)(kind);
                    }
                    if !name.is_null() {
                        (api.release)(name);
                    }
                }
                return None;
            }
            let mut id: u32 = 0;
            // SAFETY: the strings are alive CFStrings; `id` is written on success.
            let code = unsafe { (api.create_assertion)(kind, LEVEL_ON, name, &raw mut id) };
            // SAFETY: the assertion keeps what it needs; each string is released once.
            unsafe {
                (api.release)(kind);
                (api.release)(name);
            }
            (code == 0).then_some(Self { id })
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            if let Some(api) = api() {
                // SAFETY: an assertion this guard made, released once.
                unsafe {
                    (api.release_assertion)(self.id);
                }
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    /// `REASON_CONTEXT` with a simple reason string; the union's largest member (a
    /// module, an id, a count and a pointer) sets its size.
    #[repr(C)]
    struct ReasonContext {
        version: u32,
        flags: u32,
        reason: *mut u16,
        _rest: [usize; 2],
    }

    /// `POWER_REQUEST_CONTEXT_VERSION`, `POWER_REQUEST_CONTEXT_SIMPLE_STRING`.
    const CONTEXT_VERSION: u32 = 0;
    const SIMPLE_STRING: u32 = 0x1;
    /// `PowerRequestDisplayRequired`, `PowerRequestSystemRequired`.
    const DISPLAY: i32 = 0;
    const SYSTEM: i32 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PowerCreateRequest(context: *const ReasonContext) -> *mut c_void;
        fn PowerSetRequest(request: *mut c_void, kind: i32) -> i32;
        fn PowerClearRequest(request: *mut c_void, kind: i32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    /// A Windows power request for the display and the system.
    pub struct Request {
        handle: *mut c_void,
        /// The reason string, which the request may point at while it lives.
        _reason: Vec<u16>,
    }

    // SAFETY: the handle is a kernel object usable from any thread; the reason is
    // never touched after the request is made.
    unsafe impl Send for Request {}
    // SAFETY: as above; nothing is changed through a shared reference.
    unsafe impl Sync for Request {}

    impl Request {
        pub fn new(reason: &str) -> Option<Self> {
            let mut text: Vec<u16> = reason.encode_utf16().chain(std::iter::once(0)).collect();
            let context = ReasonContext {
                version: CONTEXT_VERSION,
                flags: SIMPLE_STRING,
                reason: text.as_mut_ptr(),
                _rest: [0; 2],
            };
            // SAFETY: the context is filled in; its string lives in `text`, kept below.
            let handle = unsafe { PowerCreateRequest(&raw const context) };
            // INVALID_HANDLE_VALUE is -1.
            if handle.is_null() || handle as isize == -1 {
                return None;
            }
            // SAFETY: a request just made.
            let set = unsafe {
                PowerSetRequest(handle, DISPLAY) != 0 && PowerSetRequest(handle, SYSTEM) != 0
            };
            let request = Self {
                handle,
                _reason: text,
            };
            set.then_some(request)
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            // SAFETY: the request this guard made; cleared and closed once.
            unsafe {
                PowerClearRequest(self.handle, DISPLAY);
                PowerClearRequest(self.handle, SYSTEM);
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    /// Nothing to ask on this platform yet.
    #[allow(dead_code)]
    pub struct Request;

    impl Request {
        pub fn new(_reason: &str) -> Option<Self> {
            None
        }
    }
}
