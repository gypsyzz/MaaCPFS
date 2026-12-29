//! Binding to the public C interface of MaaCore (`include/AsstCaller.h` of MaaAssistantArknights), loaded at run time.
//!
//! MaaCore keeps its user folder, its static options and its resources once per process, and a process that has loaded
//! it is not meant to unload it again. So [`Library`] is loaded once, in the worker process only, and never unloaded.

use std::{
    ffi::{CStr, CString, OsStr, c_char, c_void},
    fmt,
    path::Path,
    ptr::NonNull,
    sync::Arc,
};

use libloading::Library as DynLibrary;

/// `ASST_CALL` is `__stdcall` on Windows and the C convention elsewhere; `extern "system"` is exactly that.
type Handle = *mut c_void;
type RawCallback = unsafe extern "system" fn(msg: i32, details_json: *const c_char, custom_arg: *mut c_void);

/// The function our patched MaaCore exports besides the public interface; MaaCore as MAA publishes it has none.
const PATCH_SYMBOL: &[u8] = b"AsstMaaCPFSPatch\0";
/// What our library can do, as a number that never starts again; our libraries for MAA v6.23.5 do not have it.
const LEVEL_SYMBOL: &[u8] = b"AsstMaaCPFSLevel\0";
/// MaaCore's own check of its text recognition, since MAA v6.24.0-beta.1.
const EVAL_OCR_SYMBOL: &[u8] = b"AsstEvalOcr\0";
type EvalOcr = unsafe extern "system" fn(request_json: *const c_char, callback: RawCallback, custom_arg: *mut c_void) -> u8;

#[derive(Debug)]
pub enum Error {
    /// The library file cannot be loaded, or lacks a function of the public interface.
    Load(String),
    /// A text or path with a NUL byte, or a path that is not Unicode.
    Text(String),
    /// MaaCore answered a call with failure; the reason is in its log, `debug/asst.log` of the user folder.
    Refused(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(why) => write!(f, "MaaCore cannot be loaded: {why}"),
            Self::Text(what) => write!(f, "not usable as a text for MaaCore: {what}"),
            Self::Refused(call) => write!(f, "MaaCore refused {call}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// `StaticOptionKey` of MaaCore: set before the resources are loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StaticOption {
    CpuOcr = 1,
    GpuOcr = 2,
}

/// `InstanceOptionKey` of MaaCore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum InstanceOption {
    TouchMode = 2,
    DeploymentWithPause = 3,
    AdbLiteEnabled = 4,
    KillAdbOnExit = 5,
    ClientType = 6,
}

macro_rules! functions {
    ($($(#[$meta:meta])* $field:ident = $name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Functions {
            $($(#[$meta])* $field: unsafe extern "system" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Functions {
            /// # Safety
            /// `library` must be MaaCore: the signatures are not checked.
            unsafe fn find(library: &DynLibrary) -> Result<Self> {
                Ok(Self {
                    $($(#[$meta])* $field: *unsafe { library.get(concat!(stringify!($name), "\0").as_bytes()) }.map_err(|error| Error::Load(format!("{}: {error}", stringify!($name))))?,)*
                })
            }
        }
    };
}

functions! {
    set_user_dir = AsstSetUserDir(*const c_char) -> u8;
    load_resource = AsstLoadResource(*const c_char) -> u8;
    set_static_option = AsstSetStaticOption(i32, *const c_char) -> u8;
    set_connection_extras = AsstSetConnectionExtras(*const c_char, *const c_char);
    get_version = AsstGetVersion() -> *const c_char;
    get_null_size = AsstGetNullSize() -> u64;
    create_ex = AsstCreateEx(RawCallback, *mut c_void) -> Handle;
    destroy = AsstDestroy(Handle);
    set_instance_option = AsstSetInstanceOption(Handle, i32, *const c_char) -> u8;
    append_task = AsstAppendTask(Handle, *const c_char, *const c_char) -> i32;
    set_task_params = AsstSetTaskParams(Handle, i32, *const c_char) -> u8;
    start = AsstStart(Handle) -> u8;
    stop = AsstStop(Handle) -> u8;
    running = AsstRunning(Handle) -> u8;
    connected = AsstConnected(Handle) -> u8;
    async_connect = AsstAsyncConnect(Handle, *const c_char, *const c_char, *const c_char, u8) -> i32;
    async_click = AsstAsyncClick(Handle, i32, i32, u8) -> i32;
    async_screencap = AsstAsyncScreencap(Handle, u8) -> i32;
    get_image = AsstGetImage(Handle, *mut c_void, u64) -> u64;
    get_uuid = AsstGetUUID(Handle, *mut c_char, u64) -> u64;
    back_to_home = AsstBackToHome(Handle) -> u8;
    #[cfg(windows)]
    async_attach_window = AsstAsyncAttachWindow(Handle, *mut c_void, u64, u64, u64, u8) -> i32;
}

fn text(value: &str) -> Result<CString> {
    CString::new(value).map_err(|_| Error::Text(format!("{value:?}")))
}

fn path_text(path: &Path) -> Result<CString> {
    text(path.to_str().ok_or_else(|| Error::Text(path.display().to_string()))?)
}

fn refused<T>(what: impl Into<String>) -> Result<T> {
    Err(Error::Refused(what.into()))
}

fn done(ok: u8, what: impl Into<String>) -> Result<()> {
    if ok == 0 { refused(what) } else { Ok(()) }
}

/// MaaCore, loaded into this process.
pub struct Library {
    functions: Functions,
    patch: u32,
    level: u32,
    eval_ocr: Option<EvalOcr>,
}

impl Library {
    /// Load MaaCore from `file`. Its own libraries are looked for beside it.
    ///
    /// # Safety
    /// `file` must be a MaaCore library: loading it runs its code, and the signatures of its functions are not checked.
    pub unsafe fn load(file: impl AsRef<OsStr>) -> Result<Self> {
        let file = file.as_ref();
        #[cfg(windows)]
        let library: DynLibrary = {
            use libloading::os::windows;
            // The folder of the library instead of the folder of this program, for the libraries MaaCore needs.
            unsafe { windows::Library::load_with_flags(file, windows::LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|error| Error::Load(error.to_string()))?.into()
        };
        // MaaCore's libraries first look among themselves for what they call. The app's window brings the system's libjpeg
        // into this program, and MaaCore's OpenCV, which has its own of another version, would call into that one: every
        // battle ended with a crash when MaaCore saved the picture of its map (seen 2026-12-23).
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        let library: DynLibrary = {
            use libloading::os::unix;
            const RTLD_DEEPBIND: std::ffi::c_int = 8;
            // SAFETY: as below.
            unsafe { unix::Library::open(Some(file), unix::RTLD_NOW | unix::RTLD_LOCAL | RTLD_DEEPBIND) }.map_err(|error| Error::Load(error.to_string()))?.into()
        };
        #[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
        let library = unsafe { DynLibrary::new(file) }.map_err(|error| Error::Load(error.to_string()))?;

        let functions = unsafe { Functions::find(&library) }?;
        let patch = match unsafe { library.get::<unsafe extern "system" fn() -> u32>(PATCH_SYMBOL) } {
            Ok(function) => unsafe { function() },
            Err(_) => 0,
        };
        // Our libraries for MAA v6.23.5 have no level of their own: their patch number, 1 to 5, is it.
        let level = match unsafe { library.get::<unsafe extern "system" fn() -> u32>(LEVEL_SYMBOL) } {
            Ok(function) => unsafe { function() },
            Err(_) => patch,
        };
        let eval_ocr = unsafe { library.get::<EvalOcr>(EVAL_OCR_SYMBOL) }.ok().map(|function| *function);
        // Never unloaded: MaaCore's threads and statics do not survive it.
        std::mem::forget(library);
        Ok(Self { functions, patch, level, eval_ocr })
    }

    pub fn version(&self) -> String {
        let version = unsafe { (self.functions.get_version)() };
        if version.is_null() { String::new() } else { unsafe { CStr::from_ptr(version) }.to_string_lossy().into_owned() }
    }

    /// The number of our patch in this library; 0 for MaaCore as MAA publishes it.
    pub fn patch(&self) -> u32 {
        self.patch
    }

    /// What our patch in this library can do (`core-patch/files/MaaCPFS.h`): a number that only grows, also when the
    /// patch number starts again at 1 for a new MAA release. 0 for MaaCore as MAA publishes it.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// Where MaaCore keeps its log (`debug/asst.log`) and caches. First of all calls.
    pub fn set_user_dir(&self, folder: &Path) -> Result<()> {
        done(unsafe { (self.functions.set_user_dir)(path_text(folder)?.as_ptr()) }, format!("the user folder {}", folder.display()))
    }

    /// Before the resources: MaaCore does not switch afterwards.
    pub fn set_static_option(&self, option: StaticOption, value: &str) -> Result<()> {
        done(unsafe { (self.functions.set_static_option)(option as i32, text(value)?.as_ptr()) }, format!("the static option {option:?} = {value}"))
    }

    /// `folder` is the parent of a folder named `resource`.
    pub fn load_resource(&self, folder: &Path) -> Result<()> {
        done(unsafe { (self.functions.load_resource)(path_text(folder)?.as_ptr()) }, format!("the resource in {}", folder.display()))
    }

    pub fn set_connection_extras(&self, name: &str, extras_json: &str) -> Result<()> {
        unsafe { (self.functions.set_connection_extras)(text(name)?.as_ptr(), text(extras_json)?.as_ptr()) };
        Ok(())
    }

    /// MaaCore's own check of its text recognition (`AsstEvalOcr`): it reads the pictures the request names with the
    /// models of the request's resource folder and says through `callback` what it read in each and on what it
    /// computed. It returns when all are read; the answer is MaaCore's own. `None`: this MaaCore is from before the
    /// check. MAA asks to call it in a process of its own: a graphics card or its driver may hang or crash here.
    pub fn eval_ocr(&self, request_json: &str, callback: impl Fn(i32, &str) + Send + Sync + 'static) -> Option<Result<bool>> {
        let function = self.eval_ocr?;
        let request = match text(request_json) {
            Ok(request) => request,
            Err(error) => return Some(Err(error)),
        };
        let callback: Box<Box<Callback>> = Box::new(Box::new(callback));
        let argument = std::ptr::from_ref::<Box<Callback>>(&callback).cast_mut().cast::<c_void>();
        // `callback` lives until the call has returned, and MaaCore calls it during the call only.
        let ok = unsafe { function(request.as_ptr(), trampoline, argument) };
        drop(callback);
        Some(Ok(ok != 0))
    }
}

type Callback = dyn Fn(i32, &str) + Send + Sync;

unsafe extern "system" fn trampoline(msg: i32, details: *const c_char, custom_arg: *mut c_void) {
    // Unwinding into MaaCore is undefined, so a panic ends the worker, which the server reports as such.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let callback = unsafe { &*custom_arg.cast::<Box<Callback>>() };
        let details = if details.is_null() { "".into() } else { unsafe { CStr::from_ptr(details) }.to_string_lossy() };
        callback(msg, &details);
    }));
    if result.is_err() {
        std::process::abort();
    }
}

/// One MaaCore instance. Its methods may be called from any thread: MaaCore guards its instances itself.
pub struct Assistant {
    library: Arc<Library>,
    handle: NonNull<c_void>,
    /// Called from MaaCore's own threads until `AsstDestroy` returns.
    callback: *mut Box<Callback>,
}

unsafe impl Send for Assistant {}
unsafe impl Sync for Assistant {}

impl Assistant {
    /// `callback` gets every message: its number and its JSON text, from a thread of MaaCore.
    pub fn new(library: Arc<Library>, callback: impl Fn(i32, &str) + Send + Sync + 'static) -> Result<Self> {
        let callback: *mut Box<Callback> = Box::into_raw(Box::new(Box::new(callback)));
        let handle = unsafe { (library.functions.create_ex)(trampoline, callback.cast()) };
        match NonNull::new(handle) {
            Some(handle) => Ok(Self { library, handle, callback }),
            None => {
                drop(unsafe { Box::from_raw(callback) });
                refused("a new instance (are the resources loaded?)")
            }
        }
    }

    fn raw(&self) -> Handle {
        self.handle.as_ptr()
    }

    pub fn set_option(&self, option: InstanceOption, value: &str) -> Result<()> {
        done(unsafe { (self.library.functions.set_instance_option)(self.raw(), option as i32, text(value)?.as_ptr()) }, format!("the option {option:?} = {value}"))
    }

    /// Connect over adb (or MaaTools) and wait for the result.
    pub fn connect(&self, adb: &str, address: &str, config: &str) -> Result<()> {
        unsafe { (self.library.functions.async_connect)(self.raw(), text(adb)?.as_ptr(), text(address)?.as_ptr(), text(config)?.as_ptr(), 1) };
        if self.connected() { Ok(()) } else { refused("the connection") }
    }

    /// Attach to a window of this desktop session and wait for the result.
    ///
    /// # Safety
    /// `window` must be a window handle or null.
    #[cfg(windows)]
    pub unsafe fn attach_window(&self, window: *mut c_void, screencap: u64, mouse: u64, keyboard: u64) -> Result<()> {
        unsafe { (self.library.functions.async_attach_window)(self.raw(), window, screencap, mouse, keyboard, 1) };
        if self.connected() { Ok(()) } else { refused("the window") }
    }

    pub fn connected(&self) -> bool {
        unsafe { (self.library.functions.connected)(self.raw()) != 0 }
    }

    pub fn uuid(&self) -> Option<String> {
        let mut buffer = vec![0u8; 256];
        let size = unsafe { (self.library.functions.get_uuid)(self.raw(), buffer.as_mut_ptr().cast(), buffer.len() as u64) };
        if size == self.null_size() || size == 0 || size as usize > buffer.len() {
            return None;
        }
        buffer.truncate(size as usize);
        String::from_utf8(buffer).ok().map(|uuid| uuid.trim_end_matches('\0').to_owned())
    }

    /// MaaCore's number for the task. It refuses a type it does not know and params it cannot use.
    pub fn append_task(&self, task_type: &str, params_json: &str) -> Result<i32> {
        let id = unsafe { (self.library.functions.append_task)(self.raw(), text(task_type)?.as_ptr(), text(params_json)?.as_ptr()) };
        if id == 0 { refused(format!("the task {task_type}")) } else { Ok(id) }
    }

    pub fn set_task_params(&self, id: i32, params_json: &str) -> Result<()> {
        done(unsafe { (self.library.functions.set_task_params)(self.raw(), id, text(params_json)?.as_ptr()) }, "the task's params")
    }

    pub fn start(&self) -> Result<()> {
        done(unsafe { (self.library.functions.start)(self.raw()) }, "the start")
    }

    pub fn stop(&self) -> Result<()> {
        done(unsafe { (self.library.functions.stop)(self.raw()) }, "the stop")
    }

    /// The device's home screen (the game goes on in the background).
    pub fn back_to_home(&self) -> Result<()> {
        done(unsafe { (self.library.functions.back_to_home)(self.raw()) }, "the way back to the home screen")
    }

    pub fn running(&self) -> bool {
        unsafe { (self.library.functions.running)(self.raw()) != 0 }
    }

    pub fn click(&self, x: i32, y: i32) {
        unsafe { (self.library.functions.async_click)(self.raw(), x, y, 1) };
    }

    /// A new picture of the device, as PNG.
    pub fn screencap(&self) -> Option<Vec<u8>> {
        unsafe { (self.library.functions.async_screencap)(self.raw(), 1) };
        self.last_image()
    }

    /// The latest picture MaaCore has taken, as PNG; `None` before the first.
    pub fn last_image(&self) -> Option<Vec<u8>> {
        // A PNG of 1280x720 is below 3 MB; MaaCore answers with the null size when the buffer is too small.
        for megabytes in [4usize, 16, 64] {
            let mut buffer = vec![0u8; megabytes << 20];
            let size = unsafe { (self.library.functions.get_image)(self.raw(), buffer.as_mut_ptr().cast(), buffer.len() as u64) };
            if size != self.null_size() {
                buffer.truncate(size as usize);
                return (!buffer.is_empty()).then_some(buffer);
            }
        }
        None
    }

    fn null_size(&self) -> u64 {
        unsafe { (self.library.functions.get_null_size)() }
    }
}

impl Drop for Assistant {
    fn drop(&mut self) {
        unsafe {
            (self.library.functions.destroy)(self.raw());
            drop(Box::from_raw(self.callback));
        }
    }
}

/// The file name of MaaCore on this system.
pub const LIBRARY_FILE: &str = if cfg!(windows) {
    "MaaCore.dll"
} else if cfg!(target_os = "macos") {
    "libMaaCore.dylib"
} else {
    "libMaaCore.so"
};
