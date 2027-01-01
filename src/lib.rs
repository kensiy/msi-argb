mod channel;
mod dual;
mod language;
mod legacy;
mod modern;
mod modern_models;
pub mod profiles;
mod protocol;
#[cfg(windows)]
mod sdk;
pub use channel::*;
pub use language::{Error, Language, Options};
pub use protocol::*;
#[cfg(test)]
mod tests;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Device, board_name, msi_running};

pub fn native_models() -> impl Iterator<Item = (&'static str, usize)> {
    profiles::models()
        .map(|(name, _)| (name, 185))
        .chain(dual::BOARDS.into_iter().map(|(n, _, _)| (n, 185)))
        .chain(modern_models::models().map(|(n, _)| (n, 290)))
        .chain(legacy::models().map(|(name, p)| (name, p.len)))
}

/// The known header layout only. Device::open still verifies the HID endpoint.
pub fn native_headers(model: &str) -> Vec<Zone> {
    if let Some(old) = legacy::lookup(model) {
        return old.zones().collect();
    }
    profiles::lookup(model)
        .or_else(|| modern_models::lookup(model))
        .or_else(|| dual::lookup(model).map(|(p, _)| p))
        .map(|p| p.zones().collect())
        .unwrap_or_default()
}

#[cfg(not(windows))]
mod unsupported {
    use super::*;
    pub struct Device;
    fn unsupported() -> Error {
        Error::new(
            "硬件控制需要在 Windows 下运行",
            "Hardware control requires Windows.",
        )
    }
    impl Device {
        pub fn open_with_sdk(_: bool) -> Result<Self, Error> {
            Err(unsupported())
        }
        pub fn open() -> Result<Self, Error> {
            Err(unsupported())
        }
        pub fn read(&self) -> Result<Snapshot, Error> {
            Err(unsupported())
        }
        pub fn power(&self, _: Option<bool>) -> Result<bool, Error> {
            Err(unsupported())
        }
        pub fn cycle_power(&self) -> Result<Snapshot, Error> {
            Err(unsupported())
        }
        pub fn apply(&self, _: Target, _: Setting) -> Result<Snapshot, Error> {
            Err(unsupported())
        }
    }
    pub fn msi_running() -> bool {
        false
    }
    pub fn board_name() -> Result<String, Error> {
        Err(unsupported())
    }
}
#[cfg(not(windows))]
pub use unsupported::*;

#[cfg(any(windows, test))]
trait Transport {
    fn read(&mut self) -> Result<Snapshot, Error>;
    fn send(&mut self, frame: &Frame) -> Result<(), Error>;
}

#[cfg(any(windows, test))]
fn apply(io: &mut impl Transport, target: Target, setting: Setting) -> Result<Snapshot, Error> {
    let current = io.read()?;
    let next = current.preview(target, setting)?;
    let before = current
        .frame
        .as_ref()
        .ok_or(Error::new(
            "缺少原始报文",
            "Missing the original lighting report.",
        ))?
        .temporary();
    let after = next.frame.as_ref().ok_or(Error::new(
        "缺少新报文",
        "Missing the updated lighting report.",
    ))?;
    if &before == after {
        return Ok(current);
    }
    // Only the 185-byte family needs a current/new pair. Never request flash storage.
    if matches!(before, Frame::Standard(_)) {
        io.send(&before)?;
    }
    io.send(after)?;
    std::thread::sleep(std::time::Duration::from_millis(80));
    let actual = io.read().map_err(|e| {
        e.context(
            "已发送，但设备回读失败。",
            "Settings sent, but readback failed.",
        )
    })?;
    if !actual
        .frame
        .as_ref()
        .is_some_and(|f| f.matches_output(after))
    {
        return Err(Error::new(
            "已发送，但设备回读与预期不符。请刷新并检查其他灯控软件。",
            "Settings sent, but the device returned different values. Refresh and check other lighting apps.",
        ));
    }
    Ok(actual)
}
