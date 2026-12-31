#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod fan;
#[cfg(windows)]
mod graphics;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod layout;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    if let Err(message) = window::run() {
        window::error(&message);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("请在 Windows 上运行 MSI-ARGB 桌面程序");
}
