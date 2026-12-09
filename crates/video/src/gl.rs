//! mpv's GPU renderer on macOS: an offscreen OpenGL context of our own, into which mpv
//! draws each frame with its full renderer (HDR tone mapping, good scaling, 10-bit), read
//! back into memory for the app (app decision 012, update of 2026-12-09).
//!
//! GPUI offers no OpenGL context to draw into and its surfaces take only NV12 buffers, so
//! the finished frame goes the same way as a software frame: BGRA bytes. The context lives
//! on the render thread and is current there only.
//!
//! Nothing links against OpenGL: the framework is opened at run time like libmpv, and mpv
//! finds its GL functions through [`get_proc_address`].

use std::ffi::{CStr, OsStr, c_char, c_int, c_uint, c_void};
use std::sync::OnceLock;

use crate::os::Library;

/// macOS' OpenGL framework (it holds CGL too).
const OPENGL: &str = "/System/Library/Frameworks/OpenGL.framework/OpenGL";

type CglError = c_int;
type Enum = c_uint;

// CGL pixel format attributes.
const PFA_ACCELERATED: c_int = 73;
const PFA_ALLOW_OFFLINE_RENDERERS: c_int = 96;
const PFA_OPENGL_PROFILE: c_int = 99;
const OGL_VERSION_3_2_CORE: c_int = 0x3200;

// GL enums.
const TEXTURE_2D: Enum = 0x0DE1;
const RGBA8: Enum = 0x8058;
const BGRA: Enum = 0x80E1;
const UNSIGNED_INT_8_8_8_8_REV: Enum = 0x8367;
const FRAMEBUFFER: Enum = 0x8D40;
const COLOR_ATTACHMENT0: Enum = 0x8CE0;
const FRAMEBUFFER_COMPLETE: Enum = 0x8CD5;
const TEXTURE_MIN_FILTER: Enum = 0x2801;
const TEXTURE_MAG_FILTER: Enum = 0x2800;
const NEAREST: c_int = 0x2600;
const PACK_ALIGNMENT: Enum = 0x0D05;

/// The functions this module calls itself.
struct Fns {
    choose_pixel_format:
        unsafe extern "C" fn(*const c_int, *mut *mut c_void, *mut c_int) -> CglError,
    destroy_pixel_format: unsafe extern "C" fn(*mut c_void) -> CglError,
    create_context: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> CglError,
    destroy_context: unsafe extern "C" fn(*mut c_void) -> CglError,
    set_current_context: unsafe extern "C" fn(*mut c_void) -> CglError,
    gen_framebuffers: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_framebuffers: unsafe extern "C" fn(c_int, *const c_uint),
    bind_framebuffer: unsafe extern "C" fn(Enum, c_uint),
    framebuffer_texture_2d: unsafe extern "C" fn(Enum, Enum, Enum, c_uint, c_int),
    check_framebuffer_status: unsafe extern "C" fn(Enum) -> Enum,
    gen_textures: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_textures: unsafe extern "C" fn(c_int, *const c_uint),
    bind_texture: unsafe extern "C" fn(Enum, c_uint),
    tex_parameter_i: unsafe extern "C" fn(Enum, Enum, c_int),
    tex_image_2d:
        unsafe extern "C" fn(Enum, c_int, c_int, c_int, c_int, c_int, Enum, Enum, *const c_void),
    pixel_store_i: unsafe extern "C" fn(Enum, c_int),
    read_pixels: unsafe extern "C" fn(c_int, c_int, c_int, c_int, Enum, Enum, *mut c_void),
}

/// The framework and its functions, loaded once.
struct Gl {
    library: Library,
    fns: Fns,
}

fn gl() -> Result<&'static Gl, String> {
    static GL: OnceLock<Result<Gl, String>> = OnceLock::new();
    GL.get_or_init(load).as_ref().map_err(Clone::clone)
}

fn load() -> Result<Gl, String> {
    let library = Library::open(OsStr::new(OPENGL))?;
    // SAFETY: each type below is the C signature of the named CGL / OpenGL function.
    let fns = unsafe {
        Fns {
            choose_pixel_format: library.symbol(c"CGLChoosePixelFormat")?,
            destroy_pixel_format: library.symbol(c"CGLDestroyPixelFormat")?,
            create_context: library.symbol(c"CGLCreateContext")?,
            destroy_context: library.symbol(c"CGLDestroyContext")?,
            set_current_context: library.symbol(c"CGLSetCurrentContext")?,
            gen_framebuffers: library.symbol(c"glGenFramebuffers")?,
            delete_framebuffers: library.symbol(c"glDeleteFramebuffers")?,
            bind_framebuffer: library.symbol(c"glBindFramebuffer")?,
            framebuffer_texture_2d: library.symbol(c"glFramebufferTexture2D")?,
            check_framebuffer_status: library.symbol(c"glCheckFramebufferStatus")?,
            gen_textures: library.symbol(c"glGenTextures")?,
            delete_textures: library.symbol(c"glDeleteTextures")?,
            bind_texture: library.symbol(c"glBindTexture")?,
            tex_parameter_i: library.symbol(c"glTexParameteri")?,
            tex_image_2d: library.symbol(c"glTexImage2D")?,
            pixel_store_i: library.symbol(c"glPixelStorei")?,
            read_pixels: library.symbol(c"glReadPixels")?,
        }
    };
    Ok(Gl { library, fns })
}

/// mpv's `get_proc_address`: the GL functions mpv uses, from the same framework.
///
/// # Safety
///
/// `name` is a C string (mpv passes one); `_ctx` is unused.
pub unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let Ok(gl) = gl() else {
        return std::ptr::null_mut();
    };
    if name.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: not NULL, and mpv passes a C string.
    let name = unsafe { CStr::from_ptr(name) };
    gl.library.address(name)
}

/// An offscreen OpenGL context, current on the thread that made it, with a framebuffer
/// that grows with the frame. Made, used and dropped on the render thread only.
pub struct Target {
    gl: &'static Gl,
    context: *mut c_void,
    framebuffer: c_uint,
    texture: c_uint,
    size: (u32, u32),
}

impl Target {
    /// A new context, made current on this thread. The error says why, for the log.
    pub fn new() -> Result<Self, String> {
        let gl = gl()?;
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
            (gl.fns.choose_pixel_format)(attributes.as_ptr(), &raw mut format, &raw mut count)
        };
        if code != 0 || format.is_null() {
            return Err(format!("no OpenGL 3.2 pixel format (CGL error {code})"));
        }
        let mut context: *mut c_void = std::ptr::null_mut();
        // SAFETY: `format` came from CGLChoosePixelFormat; no context is shared.
        let code =
            unsafe { (gl.fns.create_context)(format, std::ptr::null_mut(), &raw mut context) };
        // SAFETY: the context keeps what it needs of the format; freed once.
        unsafe { (gl.fns.destroy_pixel_format)(format) };
        if code != 0 || context.is_null() {
            return Err(format!("no OpenGL context (CGL error {code})"));
        }
        // SAFETY: a context just made; made current on this thread.
        let code = unsafe { (gl.fns.set_current_context)(context) };
        if code != 0 {
            // SAFETY: made above, never current; destroyed once.
            unsafe { (gl.fns.destroy_context)(context) };
            return Err(format!(
                "the OpenGL context cannot be used (CGL error {code})"
            ));
        }
        let mut framebuffer: c_uint = 0;
        let mut texture: c_uint = 0;
        // SAFETY: the context is current; each call writes one name.
        unsafe {
            (gl.fns.gen_framebuffers)(1, &raw mut framebuffer);
            (gl.fns.gen_textures)(1, &raw mut texture);
        }
        Ok(Self {
            gl,
            context,
            framebuffer,
            texture,
            size: (0, 0),
        })
    }

    /// The framebuffer to draw a `width` × `height` frame into: its name, after giving its
    /// texture that size when it changed. `None` when the driver refuses it.
    pub fn framebuffer(&mut self, width: u32, height: u32) -> Option<c_int> {
        let fns = &self.gl.fns;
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
                    RGBA8 as c_int,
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
        RGBA8 as c_int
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
        let fns = &self.gl.fns;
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
        let fns = &self.gl.fns;
        // SAFETY: dropped on the thread the context is current on (the render thread);
        // the names are ours and deleted once; then the context is released and destroyed.
        unsafe {
            (fns.delete_framebuffers)(1, &raw const self.framebuffer);
            (fns.delete_textures)(1, &raw const self.texture);
            (fns.set_current_context)(std::ptr::null_mut());
            (fns.destroy_context)(self.context);
        }
    }
}
