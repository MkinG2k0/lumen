//! Однострочное поле ввода для нативных Direct2D/DirectWrite-окон Lumen.
//!
//! Поддерживает стандартные системные хоткеи независимо от раскладки клавиатуры
//! (по физическим VK-кодам в `WM_KEYDOWN`):
//! - `Ctrl+A` — выделить всё
//! - `Ctrl+C` / `Ctrl+Insert` — копировать выделение
//! - `Ctrl+X` / `Shift+Delete` — вырезать выделение
//! - `Ctrl+V` / `Shift+Insert` — вставить из буфера обмена
//! - `Backspace` / `Ctrl+Backspace`, `Delete` / `Ctrl+Delete`
//! - `Left` / `Right` / `Home` / `End` (с `Shift` для выделения и `Ctrl` по словам)

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_HOME, VK_INSERT, VK_LEFT,
    VK_MENU, VK_RIGHT, VK_SHIFT,
};

use super::gpu::{FontFamily, GpuContext, TextAlign};
use super::theme::{Color, Rect};

const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKeyOutcome {
    Ignored,
    SelectionChanged,
    TextChanged,
}

#[derive(Clone, Copy, Debug)]
pub struct TextInputView<'a> {
    pub text: &'a str,
    pub cursor: usize,
    pub selection: Option<(usize, usize)>,
}

impl<'a> TextInputView<'a> {
    pub fn plain(text: &'a str) -> Self {
        Self {
            text,
            cursor: text.chars().count(),
            selection: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TextInput {
    text: String,
    cursor: usize,
    anchor: usize,
    max_chars: usize,
    secret: bool,
}

impl TextInput {
    pub fn new(max_chars: usize) -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: 0,
            max_chars,
            secret: false,
        }
    }

    pub fn new_secret(max_chars: usize) -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: 0,
            max_chars,
            secret: true,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = 0;
    }

    pub fn take(&mut self) -> String {
        self.cursor = 0;
        self.anchor = 0;
        std::mem::take(&mut self.text)
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        if self.anchor == self.cursor {
            None
        } else {
            Some((self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
        }
    }

    pub fn view(&self) -> TextInputView<'_> {
        TextInputView {
            text: &self.text,
            cursor: self.cursor,
            selection: self.selection(),
        }
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        let start = byte_index_at_char(&self.text, a);
        let end = byte_index_at_char(&self.text, b);
        Some(&self.text[start..end])
    }

    pub fn select_all(&mut self) -> bool {
        let len = self.char_len();
        if len == 0 || (self.anchor == 0 && self.cursor == len) {
            return false;
        }
        self.anchor = 0;
        self.cursor = len;
        true
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        self.replace_selection_with(s)
    }

    pub fn insert_str(&mut self, raw: &str) -> bool {
        let mut clean = String::with_capacity(raw.len());
        let mut prev_space = false;
        for ch in raw.chars() {
            if matches!(ch, '\r' | '\n' | '\t') {
                if !prev_space && !clean.is_empty() {
                    clean.push(' ');
                    prev_space = true;
                }
            } else if !ch.is_control() {
                clean.push(ch);
                prev_space = false;
            }
        }
        let trimmed = clean.trim_end_matches(' ');
        if trimmed.is_empty() {
            return false;
        }
        self.replace_selection_with(trimmed)
    }

    fn replace_selection_with(&mut self, insert: &str) -> bool {
        let (start_ch, end_ch) = self.selection().unwrap_or((self.cursor, self.cursor));
        let cur_len = self.char_len();
        let remaining = self.max_chars.saturating_sub(cur_len - (end_ch - start_ch));
        let slice: String = insert.chars().take(remaining).collect();
        let added = slice.chars().count();
        if added == 0 && start_ch == end_ch {
            return false;
        }
        let start_b = byte_index_at_char(&self.text, start_ch);
        let end_b = byte_index_at_char(&self.text, end_ch);
        self.text.replace_range(start_b..end_b, &slice);
        self.cursor = start_ch + added;
        self.anchor = self.cursor;
        true
    }

    pub fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            return false;
        };
        let start_b = byte_index_at_char(&self.text, a);
        let end_b = byte_index_at_char(&self.text, b);
        self.text.replace_range(start_b..end_b, "");
        self.cursor = a;
        self.anchor = a;
        true
    }

    pub fn backspace(&mut self, word: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let target = if word {
            prev_word_boundary(&self.text, self.cursor)
        } else {
            self.cursor - 1
        };
        let start_b = byte_index_at_char(&self.text, target);
        let end_b = byte_index_at_char(&self.text, self.cursor);
        self.text.replace_range(start_b..end_b, "");
        self.cursor = target;
        self.anchor = target;
        true
    }

    pub fn delete_forward(&mut self, word: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        let len = self.char_len();
        if self.cursor >= len {
            return false;
        }
        let target = if word {
            next_word_boundary(&self.text, self.cursor)
        } else {
            self.cursor + 1
        };
        let start_b = byte_index_at_char(&self.text, self.cursor);
        let end_b = byte_index_at_char(&self.text, target);
        self.text.replace_range(start_b..end_b, "");
        self.anchor = self.cursor;
        true
    }

    pub fn move_left(&mut self, word: bool, extend: bool) -> bool {
        let prev = (self.cursor, self.anchor);
        if !extend {
            if let Some((a, _)) = self.selection() {
                self.cursor = a;
                self.anchor = a;
                return prev != (self.cursor, self.anchor);
            }
        }
        if self.cursor > 0 {
            self.cursor = if word {
                prev_word_boundary(&self.text, self.cursor)
            } else {
                self.cursor - 1
            };
        }
        if !extend {
            self.anchor = self.cursor;
        }
        prev != (self.cursor, self.anchor)
    }

    pub fn move_right(&mut self, word: bool, extend: bool) -> bool {
        let prev = (self.cursor, self.anchor);
        if !extend {
            if let Some((_, b)) = self.selection() {
                self.cursor = b;
                self.anchor = b;
                return prev != (self.cursor, self.anchor);
            }
        }
        let len = self.char_len();
        if self.cursor < len {
            self.cursor = if word {
                next_word_boundary(&self.text, self.cursor)
            } else {
                self.cursor + 1
            };
        }
        if !extend {
            self.anchor = self.cursor;
        }
        prev != (self.cursor, self.anchor)
    }

    pub fn move_home(&mut self, extend: bool) -> bool {
        let prev = (self.cursor, self.anchor);
        self.cursor = 0;
        if !extend {
            self.anchor = 0;
        }
        prev != (self.cursor, self.anchor)
    }

    pub fn move_end(&mut self, extend: bool) -> bool {
        let prev = (self.cursor, self.anchor);
        let len = self.char_len();
        self.cursor = len;
        if !extend {
            self.anchor = len;
        }
        prev != (self.cursor, self.anchor)
    }

    pub fn copy_selection(&self) -> bool {
        if self.secret {
            return false;
        }
        let Some(selected) = self.selected_text() else {
            return false;
        };
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(selected.to_string());
            return true;
        }
        false
    }

    pub fn cut_selection(&mut self) -> bool {
        if self.selection().is_none() {
            return false;
        }
        let _ = self.copy_selection();
        self.delete_selection()
    }

    pub fn paste_clipboard(&mut self) -> bool {
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return false;
        };
        let Ok(clip) = cb.get_text() else {
            return false;
        };
        self.insert_str(&clip)
    }

    pub fn handle_key_down(&mut self, vk: u32) -> TextKeyOutcome {
        let ctrl = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0;
        let shift = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
        let alt = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
        self.handle_key_with_mods(vk, ctrl, shift, alt)
    }

    pub fn handle_key_with_mods(
        &mut self,
        vk: u32,
        ctrl: bool,
        shift: bool,
        alt: bool,
    ) -> TextKeyOutcome {
        if alt {
            return TextKeyOutcome::Ignored;
        }
        if ctrl && !shift {
            match vk {
                VK_A => {
                    return if self.select_all() {
                        TextKeyOutcome::SelectionChanged
                    } else {
                        TextKeyOutcome::Ignored
                    };
                }
                VK_C => {
                    let _ = self.copy_selection();
                    return TextKeyOutcome::Ignored;
                }
                VK_X => {
                    return if self.cut_selection() {
                        TextKeyOutcome::TextChanged
                    } else {
                        TextKeyOutcome::Ignored
                    };
                }
                VK_V => {
                    return if self.paste_clipboard() {
                        TextKeyOutcome::TextChanged
                    } else {
                        TextKeyOutcome::Ignored
                    };
                }
                k if k == u32::from(VK_INSERT.0) => {
                    let _ = self.copy_selection();
                    return TextKeyOutcome::Ignored;
                }
                _ => {}
            }
        }
        if shift && !ctrl {
            if vk == u32::from(VK_INSERT.0) {
                return if self.paste_clipboard() {
                    TextKeyOutcome::TextChanged
                } else {
                    TextKeyOutcome::Ignored
                };
            }
            if vk == u32::from(VK_DELETE.0) {
                return if self.cut_selection() {
                    TextKeyOutcome::TextChanged
                } else {
                    TextKeyOutcome::Ignored
                };
            }
        }
        match vk {
            k if k == u32::from(VK_BACK.0) => {
                if self.backspace(ctrl) {
                    TextKeyOutcome::TextChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            k if k == u32::from(VK_DELETE.0) => {
                if self.delete_forward(ctrl) {
                    TextKeyOutcome::TextChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            k if k == u32::from(VK_LEFT.0) => {
                if self.move_left(ctrl, shift) {
                    TextKeyOutcome::SelectionChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            k if k == u32::from(VK_RIGHT.0) => {
                if self.move_right(ctrl, shift) {
                    TextKeyOutcome::SelectionChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            k if k == u32::from(VK_HOME.0) => {
                if self.move_home(shift) {
                    TextKeyOutcome::SelectionChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            k if k == u32::from(VK_END.0) => {
                if self.move_end(shift) {
                    TextKeyOutcome::SelectionChanged
                } else {
                    TextKeyOutcome::Ignored
                }
            }
            _ => TextKeyOutcome::Ignored,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_single_line(
    gpu: &GpuContext,
    rect: Rect,
    view: TextInputView<'_>,
    placeholder: &str,
    masked: bool,
    show_caret: bool,
    family: FontFamily,
    size: f32,
    weight: u16,
    text_color: Color,
    placeholder_color: Color,
    selection_color: Color,
    caret_color: Color,
) {
    gpu.push_clip(rect);
    if view.text.is_empty() {
        gpu.draw_text(
            placeholder,
            rect,
            family,
            size,
            400,
            TextAlign::Left,
            true,
            true,
            placeholder_color,
        );
        if show_caret {
            let cy0 = rect.y + (rect.h - (size + 4.0)).max(6.0) * 0.5;
            let cy1 = rect.bottom() - (rect.h - (size + 4.0)).max(6.0) * 0.5;
            gpu.draw_line(rect.x + 1.0, cy0, rect.x + 1.0, cy1, 1.3, caret_color);
        }
        gpu.pop_clip();
        return;
    }

    let owned_mask;
    let display: &str = if masked {
        owned_mask = "•".repeat(view.text.chars().count());
        &owned_mask
    } else {
        view.text
    };

    let char_len = display.chars().count();
    let cursor = view.cursor.min(char_len);
    let cursor_b = byte_index_at_char(display, cursor);
    let cursor_w = gpu.measure_text_width(&display[..cursor_b], family, size, weight);
    let scroll_x = (cursor_w - (rect.w - 4.0)).max(0.0);
    let draw_rect = Rect::new(rect.x - scroll_x, rect.y, rect.w + scroll_x + 24.0, rect.h);

    if let Some((a, b)) = view.selection {
        let a = a.min(char_len);
        let b = b.min(char_len);
        if b > a {
            let x0 = gpu.measure_text_width(
                &display[..byte_index_at_char(display, a)],
                family,
                size,
                weight,
            );
            let x1 = gpu.measure_text_width(
                &display[..byte_index_at_char(display, b)],
                family,
                size,
                weight,
            );
            let h = (size + 7.0).min(rect.h - 6.0).max(12.0);
            let sy = rect.y + (rect.h - h) * 0.5;
            gpu.fill_rounded_rect(
                Rect::new(draw_rect.x + x0, sy, (x1 - x0).max(3.0), h),
                4.0,
                selection_color,
            );
        }
    }

    gpu.draw_text(
        display,
        draw_rect,
        family,
        size,
        weight,
        TextAlign::Left,
        true,
        false,
        text_color,
    );

    if show_caret {
        let cx = (draw_rect.x + cursor_w + 0.5).clamp(rect.x + 1.0, rect.right() - 1.5);
        let pad = ((rect.h - (size + 5.0)) * 0.5).max(5.0);
        gpu.draw_line(cx, rect.y + pad, cx, rect.bottom() - pad, 1.3, caret_color);
    }

    gpu.pop_clip();
}

pub fn byte_index_at_char(s: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    s.char_indices()
        .nth(char_idx)
        .map_or(s.len(), |(byte_idx, _)| byte_idx)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn prev_word_boundary(s: &str, cursor: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = cursor.min(chars.len());
    while i > 0 && !is_word_char(chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word_char(chars[i - 1]) {
        i -= 1;
    }
    i
}

fn next_word_boundary(s: &str, cursor: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = cursor.min(len);
    while i < len && !is_word_char(chars[i]) {
        i += 1;
    }
    while i < len && is_word_char(chars[i]) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_all_and_replace_works_for_cyrillic_and_latin() {
        let mut inp = TextInput::new(64);
        assert!(inp.insert_str("Привет мир"));
        assert_eq!(inp.as_str(), "Привет мир");
        assert_eq!(inp.handle_key_with_mods(VK_A, true, false, false), TextKeyOutcome::SelectionChanged);
        assert_eq!(inp.selected_text(), Some("Привет мир"));
        assert!(inp.insert_char('C'));
        assert_eq!(inp.as_str(), "C");
        assert_eq!(inp.selection(), None);
    }

    #[test]
    fn word_navigation_and_deletion_work() {
        let mut inp = TextInput::new(64);
        inp.insert_str("visual studio code");
        assert_eq!(
            inp.handle_key_with_mods(u32::from(VK_BACK.0), true, false, false),
            TextKeyOutcome::TextChanged
        );
        assert_eq!(inp.as_str(), "visual studio ");
        assert_eq!(
            inp.handle_key_with_mods(u32::from(VK_LEFT.0), true, true, false),
            TextKeyOutcome::SelectionChanged
        );
        assert_eq!(inp.selected_text(), Some("studio "));
        assert_eq!(
            inp.handle_key_with_mods(u32::from(VK_DELETE.0), false, false, false),
            TextKeyOutcome::TextChanged
        );
        assert_eq!(inp.as_str(), "visual ");
    }

    #[test]
    fn paste_flattens_newlines_and_respects_max_chars() {
        let mut inp = TextInput::new(10);
        assert!(inp.insert_str("hello\r\nworld\t123"));
        assert_eq!(inp.as_str(), "hello worl");
        assert_eq!(inp.char_len(), 10);
    }
}
