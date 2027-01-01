//! Mystic Light SDK 1.0.0.08 ABI (MSI C++ sample and Developer Guide).
//! Only the official x64 DLL next to our executable is considered. No PATH or CWD lookup.
use crate::Error;
use std::{
    env, io, mem,
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    slice,
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE, SysAllocStringLen, SysFreeString, SysStringLen},
        System::{
            Com::SAFEARRAY,
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Ole::{
                SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound,
                SafeArrayGetUBound, SafeArrayGetVartype,
            },
            Variant::VT_BSTR,
        },
    },
    core::BSTR,
};

struct Wide(BSTR);
impl Wide {
    fn new(text: &str) -> Result<Self, Error> {
        let data = text.encode_utf16().collect::<Vec<_>>();
        // SAFETY: SysAllocStringLen copies exactly data.len() UTF-16 units.
        let p = unsafe { SysAllocStringLen(data.as_ptr(), data.len() as u32) };
        if p.is_null() {
            return Err(Error::new(
                "SDK 字符串分配失败",
                "Cannot allocate an SDK string.",
            ));
        }
        Ok(Self(p))
    }

    fn string(&self) -> Result<String, Error> {
        if self.0.is_null() {
            return Ok(String::new());
        }
        // SAFETY: all non-null Wide values own Automation BSTRs.
        let len = unsafe { SysStringLen(self.0) } as usize;
        if len > 1024 {
            return Err(Error::new(
                "SDK 返回的名称过长",
                "The SDK returned an excessively long name.",
            ));
        }
        let s = unsafe { slice::from_raw_parts(self.0, len) };
        if s.contains(&0) {
            return Err(Error::new(
                "SDK 返回的名称包含空字符",
                "The SDK returned a name with a null character.",
            ));
        }
        String::from_utf16(s).map_err(|_| {
            Error::new(
                "SDK 返回了无效的 UTF-16 名称",
                "The SDK returned an invalid UTF-16 name.",
            )
        })
    }
}
impl Drop for Wide {
    fn drop(&mut self) {
        // SAFETY: owned BSTR, including null for an empty out parameter.
        unsafe { SysFreeString(self.0) }
    }
}

struct Strings(*mut SAFEARRAY);
impl Strings {
    fn list(&self) -> Result<Vec<String>, Error> {
        let mut kind = 0;
        let (mut low, mut high) = (0, 0);
        // SAFETY: SDK outputs are caller-owned Automation arrays. Validate their
        // shape and BSTR element type before passing BSTR storage to GetElement.
        unsafe {
            if self.0.is_null()
                || SafeArrayGetDim(self.0) != 1
                || SafeArrayGetVartype(self.0, &mut kind) < 0
                || kind != VT_BSTR
                || SafeArrayGetLBound(self.0, 1, &mut low) < 0
                || SafeArrayGetUBound(self.0, 1, &mut high) < 0
                || !(0..=1024).contains(&(i64::from(high) - i64::from(low) + 1))
            {
                return Err(Error::new(
                    "SDK 返回了无效的字符串列表",
                    "The SDK returned an invalid string list.",
                ));
            }
            (low..=high)
                .map(|i| {
                    let mut copy = Wide(null());
                    if SafeArrayGetElement(self.0, &i, (&raw mut copy.0).cast()) < 0 {
                        return Err(Error::new(
                            "无法读取 SDK 返回的列表项",
                            "Cannot read an item in the SDK list.",
                        ));
                    }
                    copy.string()
                })
                .collect()
        }
    }
}
impl Drop for Strings {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: each out parameter is owned by exactly one Strings guard.
            unsafe { SafeArrayDestroy(self.0) };
        }
    }
}

struct Module(HMODULE);
impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: a successful LoadLibraryExW owns one reference.
        unsafe { FreeLibrary(self.0) };
    }
}

type Init = unsafe extern "C" fn() -> i32;
type Devices = unsafe extern "C" fn(*mut *mut SAFEARRAY, *mut *mut SAFEARRAY) -> i32;
type Info = unsafe extern "C" fn(BSTR, u32, *mut BSTR, *mut *mut SAFEARRAY) -> i32;
type GetStyle = unsafe extern "C" fn(BSTR, u32, *mut BSTR) -> i32;
type GetColor = unsafe extern "C" fn(BSTR, u32, *mut u32, *mut u32, *mut u32) -> i32;
type GetLevel = unsafe extern "C" fn(BSTR, u32, *mut u32) -> i32;
type SetStyle = unsafe extern "C" fn(BSTR, u32, BSTR) -> i32;
type SetColor = unsafe extern "C" fn(BSTR, u32, u32, u32, u32) -> i32;
type SetLevel = unsafe extern "C" fn(BSTR, u32, u32) -> i32;

pub(super) struct Api {
    _module: Module,
    release: Init,
    initialized: bool,
    devices: Devices,
    info: Info,
    get_style: GetStyle,
    get_color: GetColor,
    max_bright: GetLevel,
    max_speed: GetLevel,
    get_bright: GetLevel,
    get_speed: GetLevel,
    set_style: SetStyle,
    set_color: SetColor,
    set_bright: SetLevel,
    set_speed: SetLevel,
}

const UNSUPPORTED: i32 = -103;
fn check(rc: i32, (zh, en): (&str, &str)) -> Result<(), Error> {
    let (reason, detail) = match rc {
        0 => return Ok(()),
        -2 => (
            "超时，请确认 Mystic Light 正常运行",
            "Timed out. Check that Mystic Light is running.",
        ),
        -3 => (
            "需要安装支持此 SDK 的 MSI Center 和 Mystic Light",
            "Install compatible versions of MSI Center and Mystic Light.",
        ),
        -4 => ("初始化失败", "Initialization failed."),
        -101 => ("参数无效", "Invalid parameter."),
        -102 => ("设备已断开", "Device disconnected."),
        UNSUPPORTED => (
            "该接口不支持此功能",
            "This header does not support the operation.",
        ),
        _ => ("调用失败", "Call failed."),
    };
    Err(Error::new(
        format!("SDK {zh}{reason}（{rc}）"),
        format!("SDK {en} ({rc}) — {detail}"),
    ))
}

impl Api {
    pub(super) fn open() -> Result<Self, Error> {
        if !cfg!(target_arch = "x86_64") {
            return Err(Error::new(
                "微星 SDK 仅适用于 x64 版 MSI-ARGB。此版本仅支持原生 HID 控制。",
                "The MSI SDK requires the x64 build of MSI-ARGB. This build supports native HID only.",
            ));
        }
        let path = env::current_exe()
            .map_err(|e| Error::windows("查找程序目录", "Finding the application folder", e))?
            .with_file_name("MysticLight_SDK_x64.dll");
        if !path.is_file() {
            return Err(Error::new(
                "缺少 MysticLight_SDK_x64.dll，请运行目录下的 install-sdk.ps1",
                "MysticLight_SDK_x64.dll is missing. Run install-sdk.ps1 in the app folder.",
            ));
        }
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: absolute, NUL-terminated path. Dependency lookup stays in System32.
        let raw =
            unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if raw.is_null() {
            return Err(Error::windows(
                "加载微星 x64 SDK",
                "Loading the MSI x64 SDK",
                io::Error::last_os_error(),
            ));
        }
        let module = Module(raw);
        macro_rules! load {
            ($name:literal, $signature:ty) => {{
                let symbol = concat!("MLAPI_", $name, "\0");
                // SAFETY: MLAPI exports have the C ABI and signatures in MSI's
                // MysticLight_Test(C++).cpp. The Module guard outlives every call.
                let proc =
                    unsafe { GetProcAddress(module.0, symbol.as_ptr()) }.ok_or_else(|| {
                        Error::new(
                            format!("微星 SDK 缺少 MLAPI_{}", $name),
                            format!("The MSI SDK is missing MLAPI_{}.", $name),
                        )
                    })?;
                unsafe { mem::transmute::<unsafe extern "system" fn() -> isize, $signature>(proc) }
            }};
        }
        let init = load!("Initialize", Init);
        let mut api = Self {
            release: load!("Release", Init),
            initialized: false,
            devices: load!("GetDeviceInfo", Devices),
            info: load!("GetLedInfo", Info),
            get_style: load!("GetLedStyle", GetStyle),
            get_color: load!("GetLedColor", GetColor),
            max_bright: load!("GetLedMaxBright", GetLevel),
            max_speed: load!("GetLedMaxSpeed", GetLevel),
            get_bright: load!("GetLedBright", GetLevel),
            get_speed: load!("GetLedSpeed", GetLevel),
            set_style: load!("SetLedStyle", SetStyle),
            set_color: load!("SetLedColor", SetColor),
            set_bright: load!("SetLedBright", SetLevel),
            set_speed: load!("SetLedSpeed", SetLevel),
            _module: module,
        };
        // SAFETY: all exports have been checked; no other MLAPI call precedes init.
        check(unsafe { init() }, ("初始化", "initialization"))?;
        api.initialized = true;
        Ok(api)
    }

    pub(super) fn devices(&self) -> Result<(Vec<String>, Vec<String>), Error> {
        let (mut types, mut counts) = (Strings(null_mut()), Strings(null_mut()));
        // SAFETY: fresh writable SAFEARRAY* out parameters, one per output.
        check(
            unsafe { (self.devices)(&mut types.0, &mut counts.0) },
            ("枚举设备", "device discovery"),
        )?;
        Ok((types.list()?, counts.list()?))
    }

    pub(super) fn board(&self, name: &str) -> Result<Board<'_>, Error> {
        Ok(Board {
            api: self,
            name: Wide::new(name)?,
        })
    }
}
impl Drop for Api {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: this runs exactly once, before _module is dropped.
            unsafe { (self.release)() };
        }
    }
}

pub(super) struct Board<'a> {
    api: &'a Api,
    name: Wide,
}
impl Board<'_> {
    pub(super) fn info(&self, index: u32) -> Result<(String, Vec<String>), Error> {
        let (mut name, mut styles) = (Wide(null()), Strings(null_mut()));
        // SAFETY: live BSTR and writable out parameters, owned by the guards.
        check(
            unsafe { (self.api.info)(self.name.0, index, &mut name.0, &mut styles.0) },
            ("枚举灯区", "zone discovery"),
        )?;
        let offered = if styles.0.is_null() {
            vec![]
        } else {
            styles.list()?
        };
        Ok((name.string()?, offered))
    }

    pub(super) fn style(&self, index: u32) -> Result<Option<String>, Error> {
        let mut style = Wide(null());
        // SAFETY: per the C++ sample and Developer Guide, style is an out BSTR*.
        let rc = unsafe { (self.api.get_style)(self.name.0, index, &mut style.0) };
        if rc == UNSUPPORTED {
            return Ok(None);
        }
        check(rc, ("读取灯效", "effect query"))?;
        style.string().map(Some)
    }

    pub(super) fn color(&self, index: u32) -> Result<Option<[u8; 3]>, Error> {
        let (mut r, mut g, mut b) = (0, 0, 0);
        // SAFETY: each channel is a distinct writable DWORD.
        let rc = unsafe { (self.api.get_color)(self.name.0, index, &mut r, &mut g, &mut b) };
        if rc == UNSUPPORTED {
            return Ok(None);
        }
        check(rc, ("读取颜色", "color query"))?;
        if r.max(g).max(b) > 255 {
            return Err(Error::new(
                "SDK 返回了无效的颜色",
                "The SDK returned an invalid color.",
            ));
        }
        Ok(Some([r as u8, g as u8, b as u8]))
    }

    pub(super) fn level(&self, index: u32, speed: bool) -> Result<Option<(u32, u32)>, Error> {
        let (max, current) = if speed {
            (self.api.max_speed, self.api.get_speed)
        } else {
            (self.api.max_bright, self.api.get_bright)
        };
        let query = |get: GetLevel| -> Result<Option<u32>, Error> {
            let mut value = 0;
            // SAFETY: SDK takes a live BSTR and writes one DWORD.
            let rc = unsafe { get(self.name.0, index, &mut value) };
            if rc == UNSUPPORTED {
                return Ok(None);
            }
            check(rc, ("读取档位", "level query"))?;
            Ok(Some(value))
        };
        let Some(limit) = query(max)?.filter(|n| *n > 0) else {
            return Ok(None);
        };
        let Some(level) = query(current)? else {
            return Ok(None);
        };
        if level > limit {
            return Err(Error::new(
                "SDK 返回了无效的档位",
                "The SDK returned an invalid level.",
            ));
        }
        Ok(Some((level, limit)))
    }

    pub(super) fn set_style(&self, index: u32, style: &str) -> Result<(), Error> {
        let style = Wide::new(style)?;
        // SAFETY: both BSTRs are owned throughout this synchronous call.
        check(
            unsafe { (self.api.set_style)(self.name.0, index, style.0) },
            ("设置灯效", "effect update"),
        )
    }

    pub(super) fn set_color(&self, index: u32, [r, g, b]: [u8; 3]) -> Result<(), Error> {
        // SAFETY: live device BSTR; channel inputs are DWORD values, not pointers.
        check(
            unsafe { (self.api.set_color)(self.name.0, index, r.into(), g.into(), b.into()) },
            ("设置颜色", "color update"),
        )
    }

    pub(super) fn set_level(&self, index: u32, speed: bool, level: u32) -> Result<(), Error> {
        let set = if speed {
            self.api.set_speed
        } else {
            self.api.set_bright
        };
        // SAFETY: live device BSTR; index and level are passed by value.
        check(
            unsafe { set(self.name.0, index, level) },
            ("设置档位", "level update"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::{
        Ole::{SafeArrayCreateVector, SafeArrayPutElement},
        Variant::VT_UI4,
    };

    #[cfg(not(target_arch = "x86_64"))]
    #[test]
    fn other_architectures_never_load_the_x64_sdk() {
        let Err(error) = Api::open() else {
            panic!("unexpected x64 SDK on a non-x64 target");
        };
        for language in [crate::Language::English, crate::Language::Chinese] {
            let message = error.text(language);
            assert!(message.contains("x64") && message.contains("HID"));
        }
    }

    #[test]
    fn automation_arrays_are_copied_with_their_actual_lower_bound() {
        let values = Strings(unsafe { SafeArrayCreateVector(VT_BSTR, -3, 2) });
        assert!(!values.0.is_null());
        for (i, name) in [(-3, "MSI_MB"), (-2, "彩虹波")] {
            let s = Wide::new(name).unwrap();
            assert_eq!(unsafe { SafeArrayPutElement(values.0, &i, s.0.cast()) }, 0);
        }
        assert_eq!(values.list().unwrap(), ["MSI_MB", "彩虹波"]);
        assert!(
            Strings(unsafe { SafeArrayCreateVector(VT_UI4, 0, 1) })
                .list()
                .is_err()
        );
        assert!(Strings(null_mut()).list().is_err());
    }

    #[test]
    fn mock_sdk_changes_only_the_named_header_and_verifies_the_returned_color() {
        use crate::{Effect, Setting, Target, Zone, sdk::Sdk};
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static RGB: AtomicU32 = AtomicU32::new(0);

        fn bstr(s: &str) -> BSTR {
            let data: Vec<_> = s.encode_utf16().collect();
            unsafe { SysAllocStringLen(data.as_ptr(), data.len() as u32) }
        }
        fn array(items: &[&str]) -> *mut SAFEARRAY {
            let a = unsafe { SafeArrayCreateVector(VT_BSTR, 0, items.len() as u32) };
            for (i, item) in items.iter().enumerate() {
                let text = Wide(bstr(item));
                unsafe {
                    SafeArrayPutElement(a, &(i as i32), text.0.cast());
                }
            }
            a
        }
        unsafe extern "C" fn devices(
            types: *mut *mut SAFEARRAY,
            counts: *mut *mut SAFEARRAY,
        ) -> i32 {
            unsafe {
                *types = array(&["MSI_GPU", "MSI_MB"]);
                *counts = array(&["1", "4"]);
            }
            0
        }
        unsafe extern "C" fn info(
            name: BSTR,
            i: u32,
            out: *mut BSTR,
            styles: *mut *mut SAFEARRAY,
        ) -> i32 {
            let board = unsafe { slice::from_raw_parts(name, SysStringLen(name) as usize) };
            if !board.iter().copied().eq("MSI_MB".encode_utf16()) || !(1..4).contains(&i) {
                return -101;
            }
            unsafe {
                *out = bstr(["JRGB1", "Onboard LED", "JARGB_V2_1"][i as usize - 1]);
                *styles = array(&["Steady", "Off"]);
            }
            0
        }
        unsafe extern "C" fn style(_: BSTR, _: u32, out: *mut BSTR) -> i32 {
            unsafe {
                *out = bstr("Steady");
            }
            0
        }
        unsafe extern "C" fn color(_: BSTR, i: u32, r: *mut u32, g: *mut u32, b: *mut u32) -> i32 {
            let [_, x, y, z] = if i == 3 {
                RGB.load(Relaxed).to_be_bytes()
            } else {
                [0, 55, 66, 77]
            };
            unsafe {
                *r = x.into();
                *g = y.into();
                *b = z.into();
            }
            0
        }
        unsafe extern "C" fn set_color(_: BSTR, i: u32, r: u32, g: u32, b: u32) -> i32 {
            if i != 3 {
                return -101;
            }
            RGB.store(r << 16 | g << 8 | b, Relaxed);
            0
        }
        unsafe extern "C" fn set_style(_: BSTR, i: u32, _: BSTR) -> i32 {
            if i == 3 { 0 } else { -101 }
        }
        unsafe extern "C" fn level(_: BSTR, _: u32, _: *mut u32) -> i32 {
            UNSUPPORTED
        }
        unsafe extern "C" fn set_level(_: BSTR, _: u32, _: u32) -> i32 {
            -101
        }
        unsafe extern "C" fn release() -> i32 {
            0
        }
        // Give the loader guard a real system DLL reference. Every MLAPI function
        // points to a local mock, so this test never loads the MSI SDK.
        let module = unsafe {
            LoadLibraryExW(
                windows_sys::core::w!("oleaut32.dll"),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        assert!(!module.is_null());
        let sdk = Sdk(Api {
            _module: Module(module),
            release,
            initialized: true,
            devices,
            info,
            get_style: style,
            get_color: color,
            max_bright: level,
            max_speed: level,
            get_bright: level,
            get_speed: level,
            set_style,
            set_color,
            set_bright: set_level,
            set_speed: set_level,
        });
        let ports = sdk.read().unwrap();
        assert_eq!(ports.len(), 2);
        assert!(!ports[1].brightness && !ports[1].speed);
        let target = Target::One(Zone::JargbV2_1);
        let setting = Setting {
            effect: Effect::Static,
            color: [18, 52, 86],
            brightness: 5,
            speed: 0,
        };
        let result = sdk.apply(target, setting).unwrap();
        assert_eq!(result[0].setting.unwrap().color, [55, 66, 77]);
        assert_eq!(result[1].setting.unwrap().color, setting.color);
    }
}
