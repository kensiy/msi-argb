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
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let options = match msi_argb::Options::parse(&args, msi_argb::Language::preferred()) {
        Ok((options, [])) => options,
        Ok((options, _)) => {
            window::error(options.language.text(
                "用法：msi-argb-gui [--lang zh|en] [--sdk]",
                "Usage: msi-argb-gui [--lang en|zh] [--sdk]",
            ));
            return;
        }
        Err(message) => {
            window::error(&message);
            return;
        }
    };
    if let Err(message) = window::run(options) {
        window::error(&message);
    }
}

#[cfg(not(windows))]
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let lang = msi_argb::Language::preferred();
    let lang = msi_argb::Options::parse(&args, lang).map_or(lang, |(o, _)| o.language);
    eprintln!(
        "{}",
        lang.text(
            "请在 Windows 上运行 MSI-ARGB 桌面程序",
            "The MSI-ARGB desktop app requires Windows."
        )
    );
}
