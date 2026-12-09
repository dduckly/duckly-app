//! mpv's GPU renderer through an offscreen OpenGL context of our own (macOS: CGL; Windows:
//! WGL on a hidden window). mpv draws each frame into our framebuffer with its full
//! renderer (HDR tone mapping, good scaling, 10-bit), and the pixels are read back into
//! memory for the app (app decision 012, update of 2026-12-09).
//!
//! GPUI lends no OpenGL context and its surfaces take only NV12 buffers (and are not drawn
//! on Windows), so the finished frame goes the same way as a software frame: BGRA bytes.
//! The context lives on the render thread and is current there only.
//!
//! mpv finds its GL functions through [`get_proc_address`]; on macOS the OpenGL framework
//! is opened at run time like libmpv.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

type Enum = c_uint;

// GL enums.
const TEXTURE_2D: Enum = 0x0DE1;
/// `GL_RGBA8`, as the `int` mpv takes for a framebuffer's internal format.
const RGBA8: c_int = 0x8058;
const BGRA: Enum = 0x80E1;
const UNSIGNED_INT_8_8_8_8_REV: Enum = 0x8367;
const FRAMEBUFFER: Enum = 0x8D40;
const COLOR_ATTACHMENT0: Enum = 0x8CE0;
const FRAMEBUFFER_COMPLETE: Enum = 0x8CD5;
const TEXTURE_MIN_FILTER: Enum = 0x2801;
const TEXTURE_MAG_FILTER: Enum = 0x2800;
const NEAREST: c_int = 0x2600;
const PACK_ALIGNMENT: Enum = 0x0D05;

/// Reads a function pointer from `address`.
///
/// # Safety
///
/// `T` must be the function pointer type of the C function at `address`.
unsafe fn function<T: Copy>(address: *mut c_void, name: &CStr) -> Result<T, String> {
    if address.is_null() {
        return Err(format!("{} is missing", name.to_string_lossy()));
    }
    if size_of::<T>() != size_of::<*mut c_void>() {
        return Err(format!(
            "{} is not read as a pointer",
            name.to_string_lossy()
        ));
    }
    // SAFETY: `T` has the size of a pointer (checked) and, by the caller's promise, is this
    // function's pointer type.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&address) })
}

/// The GL functions this module calls itself (the calling convention of the platform's
/// OpenGL: `system`, which is `C` except on 32-bit Windows).
struct Fns {
    gen_framebuffers: unsafe extern "system" fn(c_int, *mut c_uint),
    delete_framebuffers: unsafe extern "system" fn(c_int, *const c_uint),
    bind_framebuffer: unsafe extern "system" fn(Enum, c_uint),
    framebuffer_texture_2d: unsafe extern "system" fn(Enum, Enum, Enum, c_uint, c_int),
    check_framebuffer_status: unsafe extern "system" fn(Enum) -> Enum,
    gen_textures: unsafe extern "system" fn(c_int, *mut c_uint),
    delete_textures: unsafe extern "system" fn(c_int, *const c_uint),
    bind_texture: unsafe extern "system" fn(Enum, c_uint),
    tex_parameter_i: unsafe extern "system" fn(Enum, Enum, c_int),
    tex_image_2d: unsafe extern "system" fn(
        Enum,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        Enum,
        Enum,
        *const c_void,
    ),
    pixel_store_i: unsafe extern "system" fn(Enum, c_int),
    read_pixels: unsafe extern "system" fn(c_int, c_int, c_int, c_int, Enum, Enum, *mut c_void),
}

impl Fns {
    /// Looks the functions up; a context must be current (WGL needs one).
    fn load() -> Result<Self, String> {
        let get = |name: &CStr| platform::address(name);
        // SAFETY: each type is the C signature of the named OpenGL function.
        unsafe {
            Ok(Self {
                gen_framebuffers: function(get(c"glGenFramebuffers"), c"glGenFramebuffers")?,
                delete_framebuffers: function(
                    get(c"glDeleteFramebuffers"),
                    c"glDeleteFramebuffers",
                )?,
                bind_framebuffer: function(get(c"glBindFramebuffer"), c"glBindFramebuffer")?,
                framebuffer_texture_2d: function(
                    get(c"glFramebufferTexture2D"),
                    c"glFramebufferTexture2D",
                )?,
                check_framebuffer_status: function(
                    get(c"glCheckFramebufferStatus"),
                    c"glCheckFramebufferStatus",
                )?,
                gen_textures: function(get(c"glGenTextures"), c"glGenTextures")?,
                delete_textures: function(get(c"glDeleteTextures"), c"glDeleteTextures")?,
                bind_texture: function(get(c"glBindTexture"), c"glBindTexture")?,
                tex_parameter_i: function(get(c"glTexParameteri"), c"glTexParameteri")?,
                tex_image_2d: function(get(c"glTexImage2D"), c"glTexImage2D")?,
                pixel_store_i: function(get(c"glPixelStorei"), c"glPixelStorei")?,
                read_pixels: function(get(c"glReadPixels"), c"glReadPixels")?,
            })
        }
    }
}

/// mpv's `get_proc_address`: the GL functions mpv uses, from the platform's OpenGL.
///
/// # Safety
///
/// `name` is NULL or a C string (mpv passes one); `_ctx` is unused.
pub unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: not NULL, and mpv passes a C string.
    platform::address(unsafe { CStr::from_ptr(name) })
}

/// An offscreen OpenGL context, current on the thread that made it, with a framebuffer
/// that follows the frame's size. Made, used and dropped on the render thread only.
pub struct Target {
    fns: Fns,
    framebuffer: c_uint,
    texture: c_uint,
    size: (u32, u32),
    /// Dropped last (fields drop in order), after the GL objects are deleted.
    context: platform::Context,
}

impl Target {
    /// A new context, made current on this thread. The error says why, for the log.
    pub fn new() -> Result<Self, String> {
        let context = platform::Context::new()?;
        let fns = Fns::load()?;
        let mut framebuffer: c_uint = 0;
        let mut texture: c_uint = 0;
        // SAFETY: the context is current; each call writes one name.
        unsafe {
            (fns.gen_framebuffers)(1, &raw mut framebuffer);
            (fns.gen_textures)(1, &raw mut texture);
        }
        Ok(Self {
            fns,
            framebuffer,
            texture,
            size: (0, 0),
            context,
        })
    }

    /// Lets the platform run its housekeeping between frames (Windows: the hidden
    /// window's messages).
    pub fn pump(&self) {
        self.context.pump();
    }

    /// The framebuffer to draw a `width` × `height` frame into: its name, after giving its
    /// texture that size when it changed. `None` when the driver refuses it.
    pub fn framebuffer(&mut self, width: u32, height: u32) -> Option<c_int> {
        let fns = &self.fns;
        if self.size != (width, height) {
            let w = c_int::try_from(width).ok()?;
            let h = c_int::try_from(height).ok()?;
            // SAFETY: the context is current on this thread (made in `new`, used only
            // here); the names are ours; no pixels are passed (NULL).
            let status = unsafe {
                (fns.bind_texture)(TEXTURE_2D, self.texture);
                (fns.tex_parameter_i)(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
                (fns.tex_parameter_i)(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
                (fns.tex_image_2d)(
                    TEXTURE_2D,
                    0,
                    Self::internal_format(),
                    w,
                    h,
                    0,
                    BGRA,
                    UNSIGNED_INT_8_8_8_8_REV,
                    std::ptr::null(),
                );
                (fns.bind_texture)(TEXTURE_2D, 0);
                (fns.bind_framebuffer)(FRAMEBUFFER, self.framebuffer);
                (fns.framebuffer_texture_2d)(
                    FRAMEBUFFER,
                    COLOR_ATTACHMENT0,
                    TEXTURE_2D,
                    self.texture,
                    0,
                );
                let status = (fns.check_framebuffer_status)(FRAMEBUFFER);
                (fns.bind_framebuffer)(FRAMEBUFFER, 0);
                status
            };
            if status != FRAMEBUFFER_COMPLETE {
                self.size = (0, 0);
                return None;
            }
            self.size = (width, height);
        }
        c_int::try_from(self.framebuffer).ok()
    }

    /// The internal format mpv is told the framebuffer has.
    pub fn internal_format() -> c_int {
        RGBA8
    }

    /// Reads the drawn frame: blue, green, red, alpha per pixel, rows from the top (mpv
    /// draws into a framebuffer row 0 first, unflipped, so the rows come out top-down).
    pub fn read(&self) -> Option<Vec<u8>> {
        let (width, height) = self.size;
        let w = c_int::try_from(width).ok()?;
        let h = c_int::try_from(height).ok()?;
        let len = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        let mut pixels = vec![0_u8; len];
        let fns = &self.fns;
        // SAFETY: the context is current on this thread; the framebuffer has `w` × `h`
        // pixels of 4 bytes, rows packed (alignment 4), which `pixels` holds exactly.
        unsafe {
            (fns.bind_framebuffer)(FRAMEBUFFER, self.framebuffer);
            (fns.pixel_store_i)(PACK_ALIGNMENT, 4);
            (fns.read_pixels)(
                0,
                0,
                w,
                h,
                BGRA,
                UNSIGNED_INT_8_8_8_8_REV,
                pixels.as_mut_ptr().cast::<c_void>(),
            );
            (fns.bind_framebuffer)(FRAMEBUFFER, 0);
        }
        Some(pixels)
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let fns = &self.fns;
        // SAFETY: dropped on the thread the context is current on (the render thread),
        // before the context itself (field order); the names are ours, deleted once.
        unsafe {
            (fns.delete_framebuffers)(1, &raw const self.framebuffer);
            (fns.delete_textures)(1, &raw const self.texture);
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CStr, OsStr, c_int, c_void};
    use std::sync::OnceLock;

    use crate::os::Library;

    /// macOS' OpenGL framework (it holds CGL too).
    const OPENGL: &str = "/System/Library/Frameworks/OpenGL.framework/OpenGL";

    type CglError = c_int;

    // CGL pixel format attributes.
    const PFA_ACCELERATED: c_int = 73;
    const PFA_ALLOW_OFFLINE_RENDERERS: c_int = 96;
    const PFA_OPENGL_PROFILE: c_int = 99;
    const OGL_VERSION_3_2_CORE: c_int = 0x3200;

    struct Cgl {
        library: Library,
        choose_pixel_format:
            unsafe extern "C" fn(*const c_int, *mut *mut c_void, *mut c_int) -> CglError,
        destroy_pixel_format: unsafe extern "C" fn(*mut c_void) -> CglError,
        create_context:
            unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> CglError,
        destroy_context: unsafe extern "C" fn(*mut c_void) -> CglError,
        set_current_context: unsafe extern "C" fn(*mut c_void) -> CglError,
    }

    fn cgl() -> Result<&'static Cgl, String> {
        static CGL: OnceLock<Result<Cgl, String>> = OnceLock::new();
        CGL.get_or_init(load).as_ref().map_err(Clone::clone)
    }

    fn load() -> Result<Cgl, String> {
        let library = Library::open(OsStr::new(OPENGL))?;
        // SAFETY: each type is the C signature of the named CGL function.
        unsafe {
            Ok(Cgl {
                choose_pixel_format: library.symbol(c"CGLChoosePixelFormat")?,
                destroy_pixel_format: library.symbol(c"CGLDestroyPixelFormat")?,
                create_context: library.symbol(c"CGLCreateContext")?,
                destroy_context: library.symbol(c"CGLDestroyContext")?,
                set_current_context: library.symbol(c"CGLSetCurrentContext")?,
                library,
            })
        }
    }

    /// A GL function of the framework; NULL when it has none.
    pub fn address(name: &CStr) -> *mut c_void {
        cgl().map_or(std::ptr::null_mut(), |cgl| cgl.library.address(name))
    }

    /// A CGL context, current on the thread that made it.
    pub struct Context {
        cgl: &'static Cgl,
        handle: *mut c_void,
    }

    impl Context {
        pub fn new() -> Result<Self, String> {
            let cgl = cgl()?;
            let attributes = [
                PFA_OPENGL_PROFILE,
                OGL_VERSION_3_2_CORE,
                PFA_ACCELERATED,
                PFA_ALLOW_OFFLINE_RENDERERS,
                0,
            ];
            let mut format: *mut c_void = std::ptr::null_mut();
            let mut count: c_int = 0;
            // SAFETY: `attributes` ends with 0; the out pointers are valid.
            let code = unsafe {
                (cgl.choose_pixel_format)(attributes.as_ptr(), &raw mut format, &raw mut count)
            };
            if code != 0 || format.is_null() {
                return Err(format!("no OpenGL 3.2 pixel format (CGL error {code})"));
            }
            let mut context: *mut c_void = std::ptr::null_mut();
            // SAFETY: `format` came from CGLChoosePixelFormat; no context is shared.
            let code =
                unsafe { (cgl.create_context)(format, std::ptr::null_mut(), &raw mut context) };
            // SAFETY: the context keeps what it needs of the format; freed once.
            unsafe { (cgl.destroy_pixel_format)(format) };
            if code != 0 || context.is_null() {
                return Err(format!("no OpenGL context (CGL error {code})"));
            }
            // SAFETY: a context just made; made current on this thread.
            let code = unsafe { (cgl.set_current_context)(context) };
            if code != 0 {
                // SAFETY: made above, never current; destroyed once.
                unsafe { (cgl.destroy_context)(context) };
                return Err(format!(
                    "the OpenGL context cannot be used (CGL error {code})"
                ));
            }
            Ok(Self {
                cgl,
                handle: context,
            })
        }

        /// Nothing to do on macOS.
        pub fn pump(&self) {}
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: dropped on the thread it is current on; released, then destroyed
            // once.
            unsafe {
                (self.cgl.set_current_context)(std::ptr::null_mut());
                (self.cgl.destroy_context)(self.handle);
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::sync::OnceLock;

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hglrc = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    #[repr(C)]
    struct WndClassExW {
        size: u32,
        style: u32,
        window_proc: Option<WndProc>,
        class_extra: c_int,
        window_extra: c_int,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_small: *mut c_void,
    }

    #[repr(C)]
    struct PixelFormatDescriptor {
        size: u16,
        version: u16,
        flags: u32,
        pixel_type: u8,
        color_bits: u8,
        red_bits: u8,
        red_shift: u8,
        green_bits: u8,
        green_shift: u8,
        blue_bits: u8,
        blue_shift: u8,
        alpha_bits: u8,
        alpha_shift: u8,
        accum_bits: u8,
        accum_red_bits: u8,
        accum_green_bits: u8,
        accum_blue_bits: u8,
        accum_alpha_bits: u8,
        depth_bits: u8,
        stencil_bits: u8,
        aux_buffers: u8,
        layer_type: u8,
        reserved: u8,
        layer_mask: u32,
        visible_mask: u32,
        damage_mask: u32,
    }

    #[repr(C)]
    struct Msg {
        window: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        point: [i32; 2],
        private: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(class: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: c_int,
            y: c_int,
            width: c_int,
            height: c_int,
            parent: Hwnd,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> Hwnd;
        fn DestroyWindow(window: Hwnd) -> c_int;
        fn DefWindowProcW(window: Hwnd, message: u32, w_param: usize, l_param: isize) -> isize;
        fn GetDC(window: Hwnd) -> Hdc;
        fn ReleaseDC(window: Hwnd, dc: Hdc) -> c_int;
        fn PeekMessageW(msg: *mut Msg, window: Hwnd, min: u32, max: u32, remove: u32) -> c_int;
        fn TranslateMessage(msg: *const Msg) -> c_int;
        fn DispatchMessageW(msg: *const Msg) -> isize;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn ChoosePixelFormat(dc: Hdc, descriptor: *const PixelFormatDescriptor) -> c_int;
        fn SetPixelFormat(
            dc: Hdc,
            format: c_int,
            descriptor: *const PixelFormatDescriptor,
        ) -> c_int;
    }

    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglCreateContext(dc: Hdc) -> Hglrc;
        fn wglDeleteContext(context: Hglrc) -> c_int;
        fn wglMakeCurrent(dc: Hdc, context: Hglrc) -> c_int;
        fn wglGetProcAddress(name: *const c_char) -> *mut c_void;
    }

    const PFD_DRAW_TO_WINDOW: u32 = 0x0004;
    const PFD_SUPPORT_OPENGL: u32 = 0x0020;
    const PFD_DOUBLEBUFFER: u32 = 0x0001;
    const PFD_TYPE_RGBA: u8 = 0;
    const PM_REMOVE: u32 = 0x0001;
    /// Not shown, not in the taskbar.
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_POPUP: u32 = 0x8000_0000;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// opengl32.dll, for the OpenGL 1.1 functions `wglGetProcAddress` does not return.
    fn opengl32() -> *mut c_void {
        let name = wide("opengl32.dll");
        // SAFETY: `name` is a NUL-terminated UTF-16 string; opengl32 is linked, so loaded.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if module.is_null() {
            // SAFETY: as above; loads the system's OpenGL if it was not loaded yet.
            unsafe { LoadLibraryW(name.as_ptr()) }
        } else {
            module
        }
    }

    /// A GL function of the current context; NULL when there is none. `wglGetProcAddress`
    /// returns small values instead of NULL on some drivers, and nothing for OpenGL 1.1.
    pub fn address(name: &CStr) -> *mut c_void {
        // SAFETY: `name` is a C string; a context is current on this thread (callers).
        let found = unsafe { wglGetProcAddress(name.as_ptr()) };
        if !matches!(found.addr(), 1..=3 | usize::MAX) && !found.is_null() {
            return found;
        }
        // SAFETY: the module is opengl32 (never freed); `name` is a C string.
        unsafe { GetProcAddress(opengl32(), name.as_ptr()) }
    }

    unsafe extern "system" fn window_proc(
        window: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        // SAFETY: forwards Windows' own arguments to the default handler.
        unsafe { DefWindowProcW(window, message, w_param, l_param) }
    }

    /// The window class of the hidden windows, registered once. 0 when refused.
    fn class() -> u16 {
        static CLASS: OnceLock<u16> = OnceLock::new();
        *CLASS.get_or_init(|| {
            let name = wide("DucklyVideoGl");
            let class = WndClassExW {
                size: u32::try_from(size_of::<WndClassExW>()).unwrap_or(0),
                style: 0x0020, // CS_OWNDC: the window keeps its device context.
                window_proc: Some(window_proc),
                class_extra: 0,
                window_extra: 0,
                // SAFETY: NULL asks for the module of this process.
                instance: unsafe { GetModuleHandleW(std::ptr::null()) },
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: name.as_ptr(),
                icon_small: std::ptr::null_mut(),
            };
            // SAFETY: `class` is filled in; Windows copies the name during the call.
            unsafe { RegisterClassExW(&raw const class) }
        })
    }

    /// A WGL context on a hidden 1 × 1 window, current on the thread that made it.
    pub struct Context {
        window: Hwnd,
        dc: Hdc,
        handle: Hglrc,
    }

    impl Context {
        pub fn new() -> Result<Self, String> {
            let class = class();
            if class == 0 {
                return Err("the window class was refused".to_owned());
            }
            let title = wide("Duckly video");
            // SAFETY: the class is registered (passed by its atom, as Windows allows); no
            // parent, menu or creation data.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    std::ptr::without_provenance::<u16>(usize::from(class)),
                    title.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null_mut(),
                )
            };
            if window.is_null() {
                return Err("no hidden window for OpenGL".to_owned());
            }
            // From here on, `Drop` cleans up whatever was made.
            let mut made = Self {
                window,
                dc: std::ptr::null_mut(),
                handle: std::ptr::null_mut(),
            };
            // SAFETY: the window was just made on this thread.
            made.dc = unsafe { GetDC(window) };
            if made.dc.is_null() {
                return Err("no device context for OpenGL".to_owned());
            }
            let descriptor = PixelFormatDescriptor {
                size: u16::try_from(size_of::<PixelFormatDescriptor>()).unwrap_or(40),
                version: 1,
                flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
                pixel_type: PFD_TYPE_RGBA,
                color_bits: 32,
                red_bits: 0,
                red_shift: 0,
                green_bits: 0,
                green_shift: 0,
                blue_bits: 0,
                blue_shift: 0,
                alpha_bits: 8,
                alpha_shift: 0,
                accum_bits: 0,
                accum_red_bits: 0,
                accum_green_bits: 0,
                accum_blue_bits: 0,
                accum_alpha_bits: 0,
                depth_bits: 0,
                stencil_bits: 0,
                aux_buffers: 0,
                layer_type: 0,
                reserved: 0,
                layer_mask: 0,
                visible_mask: 0,
                damage_mask: 0,
            };
            // SAFETY: the device context is the window's; the descriptor is filled in.
            let format = unsafe { ChoosePixelFormat(made.dc, &raw const descriptor) };
            // SAFETY: as above, with a format Windows chose for it.
            if format == 0 || unsafe { SetPixelFormat(made.dc, format, &raw const descriptor) } == 0
            {
                return Err("no OpenGL pixel format".to_owned());
            }
            // SAFETY: the device context has an OpenGL pixel format now.
            made.handle = unsafe { wglCreateContext(made.dc) };
            if made.handle.is_null() {
                return Err("no OpenGL context (the graphics driver has no OpenGL)".to_owned());
            }
            // SAFETY: both belong to this thread's window; made current here.
            if unsafe { wglMakeCurrent(made.dc, made.handle) } == 0 {
                return Err("the OpenGL context cannot be used".to_owned());
            }
            Ok(made)
        }

        /// Handles the hidden window's messages, so it never looks hung to Windows.
        pub fn pump(&self) {
            let mut msg = Msg {
                window: std::ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                point: [0, 0],
                private: 0,
            };
            // SAFETY: the window is this thread's; `msg` is a valid MSG to fill.
            while unsafe { PeekMessageW(&raw mut msg, self.window, 0, 0, PM_REMOVE) } != 0 {
                // SAFETY: a message just taken from this thread's queue.
                unsafe {
                    TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
            }
        }
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: on the thread that made them; each is released or destroyed once,
            // only when it was made.
            unsafe {
                if !self.handle.is_null() {
                    wglMakeCurrent(std::ptr::null_mut(), std::ptr::null_mut());
                    wglDeleteContext(self.handle);
                }
                if !self.dc.is_null() {
                    ReleaseDC(self.window, self.dc);
                }
                DestroyWindow(self.window);
            }
        }
    }
}
