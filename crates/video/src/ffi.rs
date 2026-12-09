//! The parts of libmpv's C API this crate calls (`client.h` and `render.h`, client API 2.x),
//! looked up in the library at run time. Types and numbers are copied from those headers.

use std::ffi::{CStr, c_char, c_double, c_int, c_ulong, c_void};
use std::sync::OnceLock;

use crate::os::{self, Library};

/// `mpv_handle`, opaque.
#[repr(C)]
pub struct MpvHandle {
    _opaque: [u8; 0],
}

/// `mpv_render_context`, opaque.
#[repr(C)]
pub struct MpvRenderContext {
    _opaque: [u8; 0],
}

/// `mpv_format` values.
pub const FORMAT_NONE: c_int = 0;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;

/// `mpv_event_id` values.
pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_END_FILE: c_int = 7;
pub const EVENT_FILE_LOADED: c_int = 8;
pub const EVENT_PROPERTY_CHANGE: c_int = 22;

/// `mpv_end_file_reason` values.
pub const END_FILE_EOF: c_int = 0;
pub const END_FILE_ERROR: c_int = 4;
pub const END_FILE_REDIRECT: c_int = 5;

/// `mpv_render_param_type` values.
pub const RENDER_PARAM_INVALID: c_int = 0;
pub const RENDER_PARAM_API_TYPE: c_int = 1;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const RENDER_PARAM_OPENGL_FBO: c_int = 3;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const RENDER_PARAM_FLIP_Y: c_int = 4;
pub const RENDER_PARAM_SW_SIZE: c_int = 17;
pub const RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const RENDER_PARAM_SW_POINTER: c_int = 20;

/// `MPV_RENDER_UPDATE_FRAME`: a new frame should be rendered.
pub const RENDER_UPDATE_FRAME: u64 = 1;

/// The oldest client API this crate speaks (mpv 0.35, `MPV_MAKE_VERSION(2, 0)`).
const MIN_API: c_ulong = 2 << 16;

/// `mpv_event`.
#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

/// `mpv_event_property`.
#[repr(C)]
pub struct MpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

/// `mpv_event_end_file`.
#[repr(C)]
pub struct MpvEventEndFile {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

/// `mpv_render_param`.
#[repr(C)]
pub struct MpvRenderParam {
    pub kind: c_int,
    pub data: *mut c_void,
}

/// `mpv_opengl_init_params`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[repr(C)]
pub struct MpvOpenglInitParams {
    pub get_proc_address: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    pub get_proc_address_ctx: *mut c_void,
}

/// `mpv_opengl_fbo`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[repr(C)]
pub struct MpvOpenglFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

/// `mpv_render_update_fn`.
pub type UpdateFn = unsafe extern "C" fn(*mut c_void);

/// Every libmpv function this crate calls.
pub struct Api {
    _library: Library,
    pub client_api_version: unsafe extern "C" fn() -> c_ulong,
    pub create: unsafe extern "C" fn() -> *mut MpvHandle,
    pub initialize: unsafe extern "C" fn(*mut MpvHandle) -> c_int,
    pub terminate_destroy: unsafe extern "C" fn(*mut MpvHandle),
    pub set_option_string:
        unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int,
    pub set_property_string:
        unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int,
    pub get_property_string: unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub command: unsafe extern "C" fn(*mut MpvHandle, *mut *const c_char) -> c_int,
    pub observe_property: unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int,
    pub wait_event: unsafe extern "C" fn(*mut MpvHandle, c_double) -> *mut MpvEvent,
    pub wakeup: unsafe extern "C" fn(*mut MpvHandle),
    pub error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    pub render_context_create: unsafe extern "C" fn(
        *mut *mut MpvRenderContext,
        *mut MpvHandle,
        *mut MpvRenderParam,
    ) -> c_int,
    pub render_context_set_update_callback:
        unsafe extern "C" fn(*mut MpvRenderContext, Option<UpdateFn>, *mut c_void),
    pub render_context_update: unsafe extern "C" fn(*mut MpvRenderContext) -> u64,
    pub render_context_render:
        unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int,
    pub render_context_free: unsafe extern "C" fn(*mut MpvRenderContext),
}

/// Why libmpv cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// No libmpv in any of the places searched.
    NotFound,
    /// A libmpv was found but cannot be used (too old, or a symbol is missing).
    Unusable(String),
}

impl Api {
    fn from_library(library: Library) -> Result<Self, String> {
        // SAFETY: each field's type is the C declaration of the named function in
        // client.h / render.h (client API 2.x).
        let api = unsafe {
            Self {
                client_api_version: library.symbol(c"mpv_client_api_version")?,
                create: library.symbol(c"mpv_create")?,
                initialize: library.symbol(c"mpv_initialize")?,
                terminate_destroy: library.symbol(c"mpv_terminate_destroy")?,
                set_option_string: library.symbol(c"mpv_set_option_string")?,
                set_property_string: library.symbol(c"mpv_set_property_string")?,
                get_property_string: library.symbol(c"mpv_get_property_string")?,
                free: library.symbol(c"mpv_free")?,
                command: library.symbol(c"mpv_command")?,
                observe_property: library.symbol(c"mpv_observe_property")?,
                wait_event: library.symbol(c"mpv_wait_event")?,
                wakeup: library.symbol(c"mpv_wakeup")?,
                error_string: library.symbol(c"mpv_error_string")?,
                render_context_create: library.symbol(c"mpv_render_context_create")?,
                render_context_set_update_callback: library
                    .symbol(c"mpv_render_context_set_update_callback")?,
                render_context_update: library.symbol(c"mpv_render_context_update")?,
                render_context_render: library.symbol(c"mpv_render_context_render")?,
                render_context_free: library.symbol(c"mpv_render_context_free")?,
                _library: library,
            }
        };
        // SAFETY: takes no arguments and only returns a number.
        let version = unsafe { (api.client_api_version)() };
        if version < MIN_API {
            return Err(format!(
                "libmpv client API {}.{} is too old; 2.0 (mpv 0.35) or newer is needed",
                version >> 16,
                version & 0xffff
            ));
        }
        Ok(api)
    }

    /// mpv's text for an error code.
    pub fn error_text(&self, code: c_int) -> String {
        // SAFETY: returns a static C string for any code (or NULL, checked).
        let text = unsafe { (self.error_string)(code) };
        if text.is_null() {
            return format!("mpv error {code}");
        }
        // SAFETY: not NULL, and mpv's error strings are static.
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    }
}

/// libmpv, loaded on first use and kept for the life of the process.
pub fn api() -> Result<&'static Api, Missing> {
    static API: OnceLock<Result<Api, Missing>> = OnceLock::new();
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

fn load() -> Result<Api, Missing> {
    let mut unusable = None;
    for path in os::candidates() {
        let library = match Library::open(&path) {
            Ok(library) => library,
            Err(reason) => {
                // A file that is there but does not load is worth saying; one that is not
                // there is just the next place to look.
                if std::path::Path::new(&path).exists() && unusable.is_none() {
                    unusable = Some(format!("{}: {reason}", path.to_string_lossy()));
                }
                continue;
            }
        };
        match Api::from_library(library) {
            Ok(api) => return Ok(api),
            // Keep looking: an older copy may sit before a newer one.
            Err(reason) => unusable = Some(format!("{}: {reason}", path.to_string_lossy())),
        }
    }
    Err(unusable.map_or(Missing::NotFound, Missing::Unusable))
}
