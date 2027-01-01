//! Language is explicit, including for messages returned by the HID/SDK worker.
//! A language change never retries a command or reads the device again.
use std::{
    borrow::Cow,
    env, fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Chinese,
    English,
}

impl Language {
    pub const fn text<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Chinese => zh,
            Self::English => en,
        }
    }

    pub const fn other(self) -> Self {
        match self {
            Self::Chinese => Self::English,
            Self::English => Self::Chinese,
        }
    }

    fn parse(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh-hans" => Some(Self::Chinese),
            "en" | "en-us" | "en-gb" => Some(Self::English),
            _ => None,
        }
    }

    #[cfg(any(windows, test))]
    fn from_lang_id(id: u16) -> Self {
        // PRIMARYLANGID extracts the low ten bits of a Windows LANGID.
        if id & 0x03ff == 0x04 {
            Self::Chinese
        } else {
            Self::English
        }
    }

    #[cfg(windows)]
    fn system() -> Self {
        // SAFETY: no pointers or handles. Read the current user's display language.
        Self::from_lang_id(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
    }

    #[cfg(not(windows))]
    fn system() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| env::var(key).ok())
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        if locale
            .split(['-', '_', '.'])
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
        {
            Self::Chinese
        } else {
            Self::English
        }
    }

    fn path() -> Option<PathBuf> {
        let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
        base.is_absolute()
            .then(|| base.join("MSI-ARGB").join("language.txt"))
    }

    fn load_from(path: &Path) -> Option<Self> {
        let mut code = String::new();
        fs::File::open(path)
            .ok()?
            .take(32)
            .read_to_string(&mut code)
            .ok()?;
        Self::parse(&code)
    }

    pub fn preferred() -> Self {
        Self::path()
            .as_deref()
            .and_then(Self::load_from)
            .unwrap_or_else(Self::system)
    }

    fn save_to(self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.text("zh", "en"))
    }

    /// Only a manual switch in the UI should change the stored preference.
    pub fn save(self) -> io::Result<()> {
        let path = Self::path().ok_or(io::ErrorKind::NotFound)?;
        self.save_to(&path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub language: Language,
    pub sdk: bool,
}

impl Options {
    /// Consume global options before the command without modifying command arguments.
    pub fn parse<'a>(
        mut args: &'a [&'a str],
        default: Language,
    ) -> Result<(Self, &'a [&'a str]), String> {
        let mut language = default;
        let mut specified = false;
        let mut sdk = false;
        while let Some((&flag, rest)) = args.split_first() {
            let value = match flag {
                "--sdk" if !sdk => {
                    sdk = true;
                    args = rest;
                    continue;
                }
                "--sdk" => {
                    return Err(language
                        .text("请勿重复指定 --sdk", "Specify --sdk only once.")
                        .into());
                }
                "--lang" => {
                    let Some((&code, tail)) = rest.split_first() else {
                        return Err(language
                            .text("--lang 需要 en 或 zh", "--lang requires en or zh.")
                            .into());
                    };
                    args = tail;
                    code
                }
                _ if flag.starts_with("--lang=") => {
                    args = rest;
                    &flag["--lang=".len()..]
                }
                _ => break,
            };
            if specified {
                return Err(language
                    .text("请勿重复指定 --lang", "Specify --lang only once.")
                    .into());
            }
            language = Language::parse(value).ok_or_else(|| {
                language
                    .text(
                        "语言无效，请使用 --lang en 或 --lang zh",
                        "Invalid language. Use --lang en or --lang zh.",
                    )
                    .to_owned()
            })?;
            specified = true;
        }
        Ok((Self { language, sdk }, args))
    }
}

/// Keep both versions of a failure so the UI can switch languages even when a
/// device is disconnected. Static errors borrow their strings without allocating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    zh: Cow<'static, str>,
    en: Cow<'static, str>,
}

impl Error {
    pub fn new(zh: impl Into<Cow<'static, str>>, en: impl Into<Cow<'static, str>>) -> Self {
        Self {
            zh: zh.into(),
            en: en.into(),
        }
    }

    pub fn text(&self, language: Language) -> &str {
        language.text(&self.zh, &self.en)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn context(self, zh: &str, en: &str) -> Self {
        Self::new(format!("{zh}{}", self.zh), format!("{en} {}", self.en))
    }

    pub(crate) fn missing_header(t: crate::Target) -> Self {
        Self::new(
            format!("主板没有可控制的 {t}"),
            format!(
                "No controllable header matches {}.",
                t.label(Language::English)
            ),
        )
    }

    #[cfg(windows)]
    pub fn windows(zh: &str, en: &str, err: io::Error) -> Self {
        // The OS description follows Windows, even when the app overrides it.
        // Preserve the code and an English category in the English message.
        let reason = match err.raw_os_error() {
            Some(code) => format!("Windows error {code} ({:?})", err.kind()),
            None => format!("{:?}", err.kind()),
        };
        Self::new(
            format!("{zh}失败，{err}"),
            format!("{en} failed. {reason}."),
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.zh)
    }
}
impl std::error::Error for Error {}
impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.zh.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::*;

    #[test]
    fn display_language_uses_primary_language_id() {
        for id in [0x0804, 0x0404, 0x0c04, 0x1004] {
            assert_eq!(Language::from_lang_id(id), Chinese);
        }
        for id in [0x0409, 0x0809, 0x0411, 0] {
            assert_eq!(Language::from_lang_id(id), English);
        }
    }

    #[test]
    fn preferences_round_trip_and_ignore_bad_settings() {
        let dir = env::temp_dir().join(format!("msi-argb-language-test-{}", std::process::id()));
        let path = dir.join("language.txt");
        assert_eq!(Language::load_from(&path), None);
        for lang in [English, Chinese] {
            lang.save_to(&path).unwrap();
            assert_eq!(Language::load_from(&path), Some(lang));
        }
        fs::write(&path, "  en-US\r\n").unwrap();
        assert_eq!(Language::load_from(&path), Some(English));
        for invalid in [b"".as_slice(), b"unknown", &[0xff; 5]] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(Language::load_from(&path), None);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn global_options_preserve_sdk_and_command_arguments() {
        for args in [
            "--lang en --sdk status --hex",
            "--sdk --lang=en-US status --hex",
            "--sdk --lang EN status --hex",
        ] {
            let args: Vec<_> = args.split_whitespace().collect();
            let (o, rest) = Options::parse(&args, Chinese).unwrap();
            assert_eq!(
                o,
                Options {
                    language: English,
                    sdk: true
                }
            );
            assert_eq!(rest, ["status", "--hex"]);
        }
        assert_eq!(
            Options::parse(&["--lang", "zh-CN"], English)
                .unwrap()
                .0
                .language,
            Chinese
        );
        assert_eq!(
            Options::parse(&["models"], English).unwrap().0.language,
            English
        );
        for bad in [
            "--lang",
            "--lang=",
            "--lang xx",
            "--lang en --lang zh",
            "--sdk --sdk",
        ] {
            let args: Vec<_> = bad.split_whitespace().collect();
            assert!(Options::parse(&args, Chinese).is_err());
        }
    }
}
