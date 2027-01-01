mod power;

use crate::{
    Channel, Error, Frame, REPORT_ID, REPORT_SIZE, Report, Setting, Snapshot, Target, Transport,
    legacy, profiles, sdk,
};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::FILE_FLAG_OVERLAPPED,
        System::{
            Diagnostics::ToolHelp::*, IO::DeviceIoControl, Registry::*, Threading::CreateEventW,
        },
    },
    core::{GUID, w},
};

// hidclass.h: HID_OUT_CTL_CODE(100), METHOD_OUT_DIRECT.
const IOCTL_HID_GET_FEATURE: u32 = 0x000B_0192;

fn last_error(zh: &str, en: &str) -> Error {
    Error::windows(zh, en, io::Error::last_os_error())
}

// Keep one named handle alive across the read/write/readback sequence. The GUI
// and CLI must not interleave two full-report edits, even for different zones.
fn begin_transaction() -> Result<OwnedHandle, Error> {
    // SAFETY: static UTF-16 name. The successful handle is owned exactly once.
    unsafe {
        let raw = CreateEventW(null(), 1, 0, w!("Local\\MSI-ARGB-1462-7C94"));
        if raw.is_null() {
            return Err(last_error(
                "创建灯控操作锁",
                "Creating the lighting control lock",
            ));
        }
        let busy = GetLastError() == ERROR_ALREADY_EXISTS;
        let guard = OwnedHandle::from_raw_handle(raw);
        if busy {
            return Err(Error::new(
                "另一个 MSI-ARGB 实例正在操作设备，请稍后重试",
                "Another MSI-ARGB instance is using the device. Try again shortly.",
            ));
        }
        Ok(guard)
    }
}

fn wide_string(data: &[u16]) -> String {
    let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    String::from_utf16_lossy(&data[..end])
}

fn bios_value(key: *const u16) -> Result<String, Error> {
    let mut buf = [0u16; 256];
    let mut bytes = size_of_val(&buf) as u32;
    // SAFETY: buf is writable for bytes, both input strings are NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            key,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(Error::new(
            format!("无法读取主板型号，Windows 错误 {status}"),
            format!("Cannot read the motherboard identity. Windows error {status}."),
        ));
    }
    Ok(wide_string(&buf).trim().to_owned())
}
pub fn board_name() -> Result<String, Error> {
    bios_value(w!("BaseBoardProduct"))
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Dual(profiles::Profile, u16),
    Standard(profiles::Profile),
    Modern(profiles::Profile),
    Legacy(legacy::LegacyProfile),
}
impl Kind {
    fn identify(model: &str) -> Option<Self> {
        profiles::lookup(model)
            .map(Self::Standard)
            .or_else(|| crate::dual::lookup(model).map(|(p, aux)| Self::Dual(p, aux)))
            .or_else(|| crate::modern_models::lookup(model).map(Self::Modern))
            .or_else(|| legacy::lookup(model).map(Self::Legacy))
    }
    fn id(self) -> u16 {
        match self {
            Self::Dual(p, _) | Self::Standard(p) | Self::Modern(p) => p.id,
            Self::Legacy(p) => p.id,
        }
    }
    fn length(self) -> usize {
        match self {
            Self::Modern(_) => 290,
            Self::Dual(..) | Self::Standard(_) => REPORT_SIZE,
            Self::Legacy(p) => p.len,
        }
    }
    fn report_id(self) -> u8 {
        if matches!(self, Self::Modern(_)) {
            0x50
        } else {
            REPORT_ID
        }
    }
    fn power(self) -> bool {
        matches!(self, Self::Standard(_) | Self::Modern(_))
    }
    fn allows(self, vid: u16, pid: u16) -> bool {
        (vid == 0x1462 && pid == self.id() && !matches!(self, Self::Modern(_)))
            || ((vid, pid) == (0x0db0, 0x0076)
                && matches!(self,Self::Standard(p)|Self::Modern(p) if p.common))
    }
    fn decode(self, raw: &[u8], second: Option<&[u8]>) -> Result<Frame, Error> {
        match self {
            Self::Dual(p, _) => crate::dual::Dual::decode(
                raw,
                second.ok_or(Error::new(
                    "缺少副控制器的回读报文",
                    "Missing the secondary controller report.",
                ))?,
                p,
            )
            .map(Box::new)
            .map(Frame::Dual),
            Self::Standard(p) => Report::for_board(raw, p).map(Frame::Standard),
            Self::Modern(p) => crate::modern::Modern::decode(raw, p).map(Frame::Modern),
            Self::Legacy(p) => legacy::Legacy::decode(raw, p).map(Frame::Legacy),
        }
    }
}

// A composite device can append MI and collection numbers to the path.
// They are not sufficient for a match. The HID usage and actual IDs are
// checked again against the open handle.
fn identity(path: &str) -> Option<(u16, u16)> {
    let p = path.strip_prefix(r"\\?\hid#vid_")?.split_once('#')?.0;
    let (v, p) = p.split_once("&pid_")?;
    let p = p.split('&').next()?;
    if v.len() != 4 || p.len() != 4 || !v.bytes().chain(p.bytes()).all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        u16::from_str_radix(v, 16).ok()?,
        u16::from_str_radix(p, 16).ok()?,
    ))
}
fn hid_path(kind: Kind, aux: Option<u16>) -> Result<OsString, Error> {
    let mut guid = GUID::from_u128(0);
    // SAFETY: all CM list sizes are counts of UTF-16 units including terminators.
    unsafe { HidD_GetHidGuid(&mut guid) };
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    for _ in 0..3 {
        let mut n = 0;
        let rc = unsafe { CM_Get_Device_Interface_List_SizeW(&mut n, &guid, null(), flags) };
        if rc != CR_SUCCESS {
            return Err(Error::new(
                format!("无法查询 HID 列表，CM 错误 {rc}"),
                format!("Cannot query the HID list. CM error {rc}."),
            ));
        }
        let mut buf = vec![0u16; n as usize];
        let rc =
            unsafe { CM_Get_Device_Interface_ListW(&guid, null(), buf.as_mut_ptr(), n, flags) };
        if rc == CR_BUFFER_SMALL {
            continue; // another device was just connected
        }
        if rc != CR_SUCCESS {
            return Err(Error::new(
                format!("无法列举 HID 接口，CM 错误 {rc}"),
                format!("Cannot enumerate HID interfaces. CM error {rc}."),
            ));
        }
        let mut matches = buf.split(|c| *c == 0).filter(|x| {
            let path = String::from_utf16_lossy(x).to_ascii_lowercase();
            let Some((vid, pid)) = identity(&path) else {
                return false;
            };
            match aux {
                Some(id) => (vid, pid) == (0x0db0, id),
                None => kind.allows(vid, pid),
            }
        });
        let path = matches.next().ok_or_else(|| {
            Error::new(
                format!("找不到 MS-{:04X} 对应的 Mystic Light HID 设备", kind.id()),
                format!("No Mystic Light HID device found for MS-{:04X}.", kind.id()),
            )
        })?;
        if matches.next().is_some() {
            return Err(Error::new(
                "匹配多个灯控设备，已停止操作",
                "Multiple lighting devices matched. Operation stopped.",
            ));
        }
        return Ok(OsString::from_wide(path));
    }
    Err(Error::new(
        "设备列表持续变化，请稍后重试",
        "The device list keeps changing. Try again shortly.",
    ))
}

// The path is only a filter. Check the actual device and HID collection on each open.
fn checked_open(
    kind: Kind,
    aux: Option<u16>,
    path: &OsString,
    write: bool,
    overlapped: bool,
) -> Result<(File, usize), Error> {
    let flags = if overlapped { FILE_FLAG_OVERLAPPED } else { 0 };
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(flags)
        .open(path)
        .map_err(|e| Error::windows("打开 Mystic Light", "Opening Mystic Light", e))?;
    let handle = file.as_raw_handle();
    let mut attrs = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    // SAFETY: file owns a live handle. Preparsed data belongs to HID
    // and is freed immediately after HidP_GetCaps, on both success and failure.
    unsafe {
        if !HidD_GetAttributes(handle, &mut attrs) {
            return Err(last_error("读取 HID 标识", "Reading the HID identity"));
        }
        let correct = match (kind, aux) {
            (Kind::Dual(_, id), Some(pid)) if pid == id => {
                (attrs.VendorID, attrs.ProductID) == (0x0db0, pid)
            }
            (_, Some(_)) => false,
            (_, None) => kind.allows(attrs.VendorID, attrs.ProductID),
        };
        if !correct {
            return Err(Error::new(
                "设备标识不匹配，已停止操作",
                "Device ID mismatch. Operation stopped.",
            ));
        }
        if attrs.VendorID == 0x0db0 && aux.is_none() {
            let mut serial = [0u16; 128];
            if !HidD_GetSerialNumberString(
                handle,
                serial.as_mut_ptr().cast(),
                size_of_val(&serial) as u32,
            ) || !wide_string(&serial)
                .to_ascii_uppercase()
                .starts_with(&format!("{:04X}", kind.id()))
            {
                return Err(Error::new(
                    "通用 HID 设备的序列号与主板不匹配",
                    "The generic HID serial number does not match this motherboard.",
                ));
            }
        }
        let mut data = 0;
        if !HidD_GetPreparsedData(handle, &mut data) {
            return Err(last_error("获取 HID 描述符", "Getting the HID descriptor"));
        }
        let mut caps = HIDP_CAPS::default();
        let status = HidP_GetCaps(data, &mut caps);
        HidD_FreePreparsedData(data);
        if status != HIDP_STATUS_SUCCESS || (caps.UsagePage, caps.Usage) != (1, 0) {
            return Err(Error::new(
                "不兼容的 HID 接口，预期 Usage Page 1、Usage 0",
                "Incompatible HID interface. Expected usage page 1, usage 0.",
            ));
        }
        let length = caps.FeatureReportByteLength as usize;
        if length < kind.length() {
            return Err(Error::new(
                format!("HID Feature 缓冲区只有 {length} 字节"),
                format!("HID feature buffer too small ({length} bytes)."),
            ));
        }
        if overlapped && (caps.InputReportByteLength, caps.OutputReportByteLength) != (64, 64) {
            return Err(Error::new(
                format!(
                    "不兼容的 HID 总开关报告长度 {}/{}",
                    caps.InputReportByteLength, caps.OutputReportByteLength
                ),
                format!(
                    "Incompatible HID master switch report lengths ({}/{}).",
                    caps.InputReportByteLength, caps.OutputReportByteLength
                ),
            ));
        }
        Ok((file, length))
    }
}

struct Native {
    kind: Kind,
    model: String,
    path: OsString,
    second: Option<(OsString, u16)>,
}
struct Endpoint {
    file: File,
    capacity: usize,
}
impl Native {
    fn open(model: &str, kind: Kind) -> Result<Self, Error> {
        let path = hid_path(kind, None)?;
        let second = if let Kind::Dual(_, pid) = kind {
            Some((hid_path(kind, Some(pid))?, pid))
        } else {
            None
        };
        Ok(Self {
            kind,
            model: model.into(),
            path,
            second,
        })
    }
    fn connect(&self, write: bool) -> Result<Connection<'_>, Error> {
        let open = |path: &OsString, pid: Option<u16>| {
            let (file, capacity) = checked_open(self.kind, pid, path, write, false)?;
            Ok::<_, Error>(Endpoint { file, capacity })
        };
        // Open and validate both endpoints before any report can be written.
        let primary = open(&self.path, None)?;
        let secondary = self
            .second
            .as_ref()
            .map(|(path, id)| open(path, Some(*id)))
            .transpose()?;
        Ok(Connection {
            native: self,
            primary,
            secondary,
        })
    }
    fn read(&self) -> Result<Snapshot, Error> {
        self.connect(false)?.read()
    }
    fn apply(&self, target: Target, setting: Setting) -> Result<Snapshot, Error> {
        let _guard = begin_transaction()?;
        crate::apply(&mut self.connect(true)?, target, setting)
    }
}
enum Backend {
    Native(Native),
    Sdk(String, sdk::Sdk),
}
pub struct Device(Backend);
fn sdk_snapshot(model: &str, ports: Vec<sdk::SdkZone>) -> Result<Snapshot, Error> {
    Snapshot::from_channels(
        model,
        ports
            .into_iter()
            .map(|v| Channel {
                zone: v.zone,
                setting: v.setting,
                linked: false,
                auto_color: false,
                effects: v.effects,
                brightness: v.brightness,
                speed: v.speed,
            })
            .collect(),
    )
}
impl Device {
    pub fn open() -> Result<Self, Error> {
        Self::open_with_sdk(false)
    }
    pub fn open_with_sdk(force_sdk: bool) -> Result<Self, Error> {
        let model = board_name()?;
        let brand = bios_value(w!("BaseBoardManufacturer"))?.to_ascii_uppercase();
        if !(brand.starts_with("MICRO-STAR") || brand == "MSI" || brand.starts_with("MICRO STAR")) {
            return Err(Error::new(
                format!("未检测到微星主板，当前为 {model}"),
                format!("No MSI motherboard detected. Current board: {model}."),
            ));
        }
        if !force_sdk && let Some(kind) = Kind::identify(&model) {
            return Ok(Self(Backend::Native(Native::open(&model, kind)?)));
        }
        let api = sdk::Sdk::open().map_err(|e| {
            if force_sdk {
                e
            } else {
                e.context(
                    &format!("{model} 暂无原生配置。"),
                    &format!("No native profile for {model}."),
                )
            }
        })?;
        Ok(Self(Backend::Sdk(model, api)))
    }
    pub fn read(&self) -> Result<Snapshot, Error> {
        match &self.0 {
            Backend::Native(n) => n.read(),
            Backend::Sdk(m, api) => sdk_snapshot(m, api.read()?),
        }
    }
    pub fn apply(&self, t: Target, s: Setting) -> Result<Snapshot, Error> {
        match &self.0 {
            Backend::Native(n) => n.apply(t, s),
            Backend::Sdk(m, api) => {
                let _guard = begin_transaction()?;
                self.read()?.preview(t, s)?;
                sdk_snapshot(m, api.apply(t, s)?)
            }
        }
    }
    fn with_power(&self) -> Result<&Native, Error> {
        match &self.0 {
            Backend::Native(n) if n.kind.power() => Ok(n),
            _ => Err(Error::new(
                "当前控制器的 LED 总开关协议尚未验证，可按接口选择关闭灯效",
                "Master LED control is unverified on this controller. Select headers and apply Off instead.",
            )),
        }
    }
    pub fn power(&self, change: Option<bool>) -> Result<bool, Error> {
        self.with_power()?.power(change)
    }
    pub fn cycle_power(&self) -> Result<Snapshot, Error> {
        self.with_power()?.cycle_power()
    }
}

fn read_feature(endpoint: &Endpoint, kind: Kind) -> Result<Vec<u8>, Error> {
    let Endpoint { file, capacity } = endpoint;
    let capacity = *capacity;
    // Unlike HidD_GetFeature, DeviceIoControl reports the actual transfer size.
    // The collection may also contain larger reports with other IDs.
    let mut buf = vec![0u8; capacity];
    buf[0] = kind.report_id();
    let mut count = 0;
    let data = buf.as_mut_ptr().cast();
    // SAFETY: synchronous handle, the buffer remains live and writable for this call.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            IOCTL_HID_GET_FEATURE,
            data,
            capacity as u32,
            data,
            capacity as u32,
            &mut count,
            null_mut(),
        )
    };
    if ok == 0 {
        return Err(last_error("读取 HID 灯效", "Reading HID lighting settings"));
    }
    if count as usize != kind.length() {
        return Err(Error::new(
            format!("HID 报文长度不符，实际 {count}，预期 {}", kind.length()),
            format!(
                "HID report size mismatch. Received {count} bytes, expected {}.",
                kind.length()
            ),
        ));
    }
    buf.truncate(count as usize);
    Ok(buf)
}

struct Connection<'a> {
    native: &'a Native,
    primary: Endpoint,
    secondary: Option<Endpoint>,
}
impl Transport for Connection<'_> {
    fn read(&mut self) -> Result<Snapshot, Error> {
        let n = self.native;
        let raw = read_feature(&self.primary, n.kind)?;
        let other = self
            .secondary
            .as_ref()
            .map(|e| read_feature(e, n.kind))
            .transpose()?;
        let frame = n.kind.decode(&raw, other.as_deref())?;
        Ok(Snapshot::native(&n.model, frame, n.kind.power()))
    }
    fn send(&mut self, frame: &Frame) -> Result<(), Error> {
        let kind = self.native.kind;
        match (kind, frame, &self.secondary) {
            (Kind::Dual(..), Frame::Dual(pair), Some(endpoint)) => {
                send_feature(&self.primary, kind, pair.primary.as_bytes())?;
                send_feature(endpoint, kind, pair.auxiliary.as_bytes()).map_err(|e| {
                    e.context(
                        "主控已写入，副控发送失败。请刷新。",
                        "Primary updated, but the secondary write failed. Refresh the device.",
                    )
                })
            }
            (Kind::Standard(_), Frame::Standard(_), None)
            | (Kind::Legacy(_), Frame::Legacy(_), None)
            | (Kind::Modern(_), Frame::Modern(_), None) => {
                send_feature(&self.primary, kind, frame.bytes())
            }
            _ => Err(Error::new(
                "设备和报文类型不符，已停止操作",
                "The report type does not match the device. Operation stopped.",
            )),
        }
    }
}
fn send_feature(endpoint: &Endpoint, kind: Kind, bytes: &[u8]) -> Result<(), Error> {
    let mut buf = vec![0; endpoint.capacity];
    if bytes.len() != kind.length() || bytes[0] != kind.report_id() || bytes.last() != Some(&0) {
        return Err(Error::new(
            "写入格式与主板不符",
            "The output format does not match this motherboard.",
        ));
    }
    buf[..bytes.len()].copy_from_slice(bytes);
    // SAFETY: the endpoint and full padded buffer are live until completion.
    if unsafe {
        HidD_SetFeature(
            endpoint.file.as_raw_handle(),
            buf.as_ptr().cast(),
            buf.len() as u32,
        )
    } {
        Ok(())
    } else {
        Err(last_error("写入 HID 灯效", "Writing HID lighting settings"))
    }
}

pub fn msi_running() -> bool {
    // SAFETY: the snapshot is closed exactly once, and dwSize describes the buffer.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut item);
        let mut running = false;
        while more != 0 {
            if wide_string(&item.szExeFile).eq_ignore_ascii_case("LEDKeeper2.exe") {
                running = true;
                break;
            }
            more = Process32NextW(snapshot, &mut item);
        }
        CloseHandle(snapshot);
        running
    }
}

#[cfg(test)]
pub(crate) fn fixture(model: &str, len: usize) -> Snapshot {
    let k = Kind::identify(model).unwrap();
    assert_eq!(len, k.length());
    let mut buf = vec![0; len];
    buf[0] = k.report_id();
    buf[5] = 0x28;
    let other = matches!(k, Kind::Dual(..)).then_some(buf.as_slice());
    let frame = k.decode(&buf, other).unwrap();
    assert!(k.decode(&buf[..len - 1], other).is_err());
    Snapshot::native(model, frame, k.power())
}

#[test]
fn only_native_identity_and_correct_controller_pair_are_allowed() {
    assert_eq!(
        identity(r"\\?\hid#vid_0db0&pid_0076&mi_01#test"),
        Some((0x0db0, 0x0076))
    );
    assert_eq!(
        identity(r"\\?\hid#vid_1462&pid_7c94#test"),
        Some((0x1462, 0x7c94))
    );
    assert_eq!(identity(r"\\?\hid#vid_1462&pid_7c940#test"), None);
    let k = Kind::identify("MAG B550M MORTAR MAX WIFI (MS-7C94)").unwrap();
    assert!(k.allows(0x1462, 0x7c94) && k.power());
    assert!(!k.allows(0x1462, 0x7c95) && !k.allows(0x0db0, 0x0076));
    let new = Kind::identify("MAG X870 TOMAHAWK WIFI (MS-7E51)").unwrap();
    assert!(new.allows(0x0db0, 0x0076));
    assert!(!new.allows(0x1462, 0x7e51));
    assert_eq!(new.report_id(), 0x50);
    assert!(Kind::identify("unknown (MS-7C94)").is_none());
}
