use crate::{
    layout::{Control, Layout},
    panel::Panel,
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
    UI::Input::KeyboardAndMouse::*,
};

const UNICODE_TEXT: u32 = 13;

// The clipboard is opened only for explicit copy, cut and paste commands.
fn paste(hwnd: HWND) -> Option<String> {
    // SAFETY: Windows owns the data. Bound the read by both GlobalSize and the
    // input limit. Drop the pointer before releasing the clipboard.
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let handle = GetClipboardData(UNICODE_TEXT);
        let mut result = None;
        if !handle.is_null() {
            let n = (GlobalSize(handle) / 2).min(32);
            let ptr = GlobalLock(handle);
            if !ptr.is_null() {
                let data = std::slice::from_raw_parts(ptr.cast::<u16>(), n);
                if let Some(end) = data.iter().position(|&v| v == 0) {
                    result = String::from_utf16(&data[..end]).ok();
                }
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        result
    }
}
fn copy(hwnd: HWND, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let data: Vec<_> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the block contains exactly the terminated UTF-16 string.
    // SetClipboardData owns it only on success.
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        let mut ok = false;
        if !mem.is_null() {
            let ptr = GlobalLock(mem);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u16>(), data.len());
                GlobalUnlock(mem);
                ok = EmptyClipboard() != 0 && !SetClipboardData(UNICODE_TEXT, mem).is_null();
            }
            if !ok {
                GlobalFree(mem);
            }
        }
        CloseClipboard();
        ok
    }
}
fn held(key: u16) -> bool {
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

impl Panel {
    pub fn mouse_move(&mut self, l: &Layout, x: f32, y: f32) -> bool {
        let hover = l.hit(x, y);
        // Windows can reissue WM_MOUSEMOVE without a pointer movement when
        // the window changes. Keep Tab focus until the hover target changes.
        if hover == self.hover && self.pressed.is_none() {
            return false;
        }
        self.keyboard = false;
        self.hover = hover;
        self.drag(l, x, y);
        true
    }

    pub fn mouse_down(&mut self, l: &Layout, x: f32, y: f32, double: bool) {
        let c = l.hit(x, y);
        self.keyboard = false;
        self.hover = c;
        if self.picker && !l.popup.has(x, y) && c != Some(Control::Picker) {
            self.picker = false;
            if matches!(c, Some(Control::Cycle | Control::Power | Control::Apply)) {
                self.pressed = None;
                self.focus = None;
                return;
            }
        }
        let before = self.focus;
        self.focus = c.filter(|&id| self.enabled(id));
        self.pressed = self.focus.filter(|&c| {
            !double
                || !matches!(
                    c,
                    Control::Power | Control::Cycle | Control::Apply | Control::SwitchLanguage
                )
        });
        self.drag(l, x, y);
        if self.focus == Some(Control::Hex) {
            if double || before != self.focus {
                self.select_all();
                self.pressed = None;
            } else if !held(VK_SHIFT) {
                self.anchor = self.caret;
            }
        }
    }
    pub fn mouse_up(&mut self, l: &Layout, x: f32, y: f32) {
        let hover = l.hit(x, y);
        self.hover = hover;
        if let Some(c) = self.pressed.take()
            && hover == Some(c)
        {
            self.activate(c);
        }
    }
    pub fn character(&mut self, ch: usize) {
        if self.focus == Some(Control::Hex)
            && self.enabled(Control::Hex)
            && (33..=126).contains(&ch)
        {
            self.edit(&(ch as u8 as char).to_string());
        }
    }

    pub fn key(&mut self, l: &Layout, hwnd: HWND, key: u16, repeated: bool) {
        use Control::*;
        self.keyboard = true;
        let shift = held(VK_SHIFT);
        if key == VK_TAB {
            self.focus = l.tab(self, shift);
            if self.focus == Some(Hex) {
                self.select_all();
            }
            return;
        }
        if key == VK_ESCAPE {
            if self.picker {
                self.picker = false;
                self.focus = Some(Picker);
            } else {
                if self.focus == Some(Hex) && self.invalid_hex() {
                    self.hex = msi_argb::color_hex(self.draft.color);
                    self.select_all();
                }
                self.focus = None;
            }
            return;
        }
        if key == VK_F5 && !repeated {
            self.activate(Refresh);
            return;
        }
        let Some(c) = self.focus.filter(|&c| self.enabled(c)) else {
            return;
        };
        if c == Hex {
            if held(VK_CONTROL) {
                match key {
                    VK_A => self.select_all(),
                    VK_V => {
                        if let Some(text) = paste(hwnd) {
                            self.edit(text.trim());
                        }
                    }
                    VK_C | VK_X => {
                        let copied = copy(hwnd, &self.hex[self.selection()]);
                        if copied && key == VK_X {
                            self.edit("");
                        }
                    }
                    _ => (),
                }
                return;
            }
            match key {
                VK_RETURN => self.focus = None,
                VK_HOME | VK_END | VK_LEFT | VK_RIGHT => {
                    let range = self.selection();
                    self.caret = match key {
                        VK_HOME => 0,
                        VK_END => self.hex.len(),
                        VK_LEFT if !shift && !range.is_empty() => range.start,
                        VK_RIGHT if !shift && !range.is_empty() => range.end,
                        VK_LEFT => self.caret.saturating_sub(1),
                        _ => (self.caret + 1).min(self.hex.len()),
                    };
                    if !shift {
                        self.anchor = self.caret;
                    }
                }
                VK_DELETE | VK_BACK => {
                    if self.caret == self.anchor {
                        self.anchor = if key == VK_DELETE {
                            (self.caret + 1).min(self.hex.len())
                        } else {
                            self.caret.saturating_sub(1)
                        };
                    }
                    self.edit("");
                }
                _ => (),
            }
            return;
        }
        if matches!(key, VK_RETURN | VK_SPACE) && !repeated {
            self.activate(c);
            return;
        }
        let delta = match key {
            VK_LEFT | VK_DOWN => -1,
            VK_RIGHT | VK_UP => 1,
            VK_HOME if c == Level => -10,
            VK_END if c == Level => 10,
            _ => return,
        };
        match c {
            Level => self.level_delta(delta),
            Hue | Saturation => {
                let i = if c == Hue {
                    0
                } else if key == VK_LEFT || key == VK_RIGHT {
                    1
                } else {
                    2
                };
                self.hsv[i] += delta as f32 * 0.01;
                self.adjust_picker();
            }
            _ => (),
        }
    }
    pub fn level_delta(&mut self, delta: i32) {
        if self.enabled(Control::Level) {
            self.draft.brightness =
                (i32::from(self.draft.brightness) + delta * self.level_step()).clamp(0, 10) as u8;
            self.edited();
        }
    }
}
