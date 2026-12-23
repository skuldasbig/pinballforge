//! Spiel-Textbox und Meldungs-Queue – 1:1-Port von
//! `score.c` (`TTextBoxMessage`, Zeilen 166–194) und
//! `textbox.c` (`TTextBox`, Schritt D3).

use std::collections::VecDeque;

use crate::gfx::bitmap::Bitmap8;
use crate::gfx::blit::{gdrv_copy_bitmap, gdrv_copy_bitmap_w_transparency, gdrv_fill_bitmap};
use crate::gfx::score::MsgFont;
use crate::math::Rect;
use crate::timer::TimerQueue;

/// Timer-Callback-Kennung für `TTextBox::TimerExpired` (entspricht `PB_TIMER_CB_TTEXTBOX_EXPIRED`).
pub const TIMER_CB_TEXTBOX_EXPIRED: u32 = 0x0101_41E1;

/// Einzelne Meldung in der `TextBox`-Warteschlange (`TTextBoxMessage`).
#[derive(Debug, Clone, PartialEq)]
pub struct TextBoxMessage {
    pub text: String,
    pub time: f32,
    pub end_ticks: i32,
}

impl TextBoxMessage {
    /// `0x01013AF1`: `TTextBoxMessage::TTextBoxMessage`
    pub fn new(time_ticks: i32, text: impl Into<String>, seconds: f32) -> Self {
        let end_ticks = time_ticks.wrapping_sub((f64::from(seconds) * -1000.0) as i32);
        Self { text: text.into(), time: seconds, end_ticks }
    }

    /// `0x01013B60`: `TTextBoxMessage::TimeLeft`
    pub fn time_left(&self, time_ticks: i32) -> f32 {
        ((f64::from(self.end_ticks.wrapping_sub(time_ticks))) * 0.001) as f32
    }

    /// `0x01013B82`: `TTextBoxMessage::Refresh`
    pub fn refresh(&mut self, time_ticks: i32, seconds: f32) {
        self.time = seconds;
        self.end_ticks = time_ticks.wrapping_sub((f64::from(seconds) * -1000.0) as i32);
    }
}

/// Textanzeige mit Queue, Ablauf-Timer und Bitmap-Font-Wortumbruch (`TTextBox`).
#[derive(Debug, Clone)]
pub struct TextBox {
    pub offset_x: i32,
    pub offset_y: i32,
    pub width: i32,
    pub height: i32,
    pub messages: VecDeque<TextBoxMessage>,
    /// `0` = kein Timer, `-1` = dauerhaft, `> 0` = Timer-ID aus `TimerQueue`.
    pub timer: i32,
    pub caller_id: u32,
}

impl TextBox {
    pub fn new(offset_x: i32, offset_y: i32, width: i32, height: i32, caller_id: u32) -> Self {
        Self {
            offset_x,
            offset_y,
            width,
            height,
            messages: VecDeque::new(),
            timer: 0,
            caller_id,
        }
    }

    fn clear_bg(&self, vscreen: &mut Bitmap8, bg: Option<&Bitmap8>) {
        if let Some(bg_bmp) = bg {
            gdrv_copy_bitmap(
                vscreen,
                self.width,
                self.height,
                self.offset_x,
                self.offset_y,
                bg_bmp,
                self.offset_x,
                self.offset_y,
            );
        } else {
            gdrv_fill_bitmap(
                vscreen,
                self.width,
                self.height,
                self.offset_x,
                self.offset_y,
                0,
            );
        }
    }

    fn rect(&self) -> Rect {
        Rect { x: self.offset_x, y: self.offset_y, width: self.width, height: self.height }
    }

    /// `0x01014143`: `pb_textbox_clear`
    pub fn clear(
        &mut self,
        vscreen: &mut Bitmap8,
        bg: Option<&Bitmap8>,
        timers: &mut TimerQueue,
    ) -> Rect {
        self.clear_bg(vscreen, bg);
        if self.timer != 0 {
            if self.timer != -1 {
                timers.kill(self.timer);
            }
            self.timer = 0;
        }
        self.messages.clear();
        self.rect()
    }

    /// `0x010141E1`: `pb_textbox_timer_expired`
    /// Gibt `true` zurück, wenn eine Meldung entfernt wurde (Caller sendet dann Control-Code 60).
    pub fn timer_expired(
        &mut self,
        vscreen: &mut Bitmap8,
        bg: Option<&Bitmap8>,
        font: Option<&MsgFont>,
        render_has_bg: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
    ) -> bool {
        self.timer = 0;
        if self.messages.pop_front().is_some() {
            self.draw(vscreen, bg, font, render_has_bg, timers, time_ticks);
            return true;
        }
        false
    }

    /// `0x01014269`: `pb_textbox_draw`
    pub fn draw(
        &mut self,
        vscreen: &mut Bitmap8,
        bg: Option<&Bitmap8>,
        font: Option<&MsgFont>,
        render_has_bg: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
    ) -> Rect {
        self.clear_bg(vscreen, bg);

        let mut has_msg = false;
        while let Some(msg) = self.messages.front() {
            if msg.time == -1.0 {
                if self.messages.len() == 1 {
                    self.timer = -1;
                    has_msg = true;
                    break;
                }
                self.messages.pop_front();
            } else {
                let left = msg.time_left(time_ticks);
                if f64::from(left) < -2.0 {
                    self.messages.pop_front();
                } else {
                    let delay = if f64::from(left) < 0.25 { 0.25 } else { left };
                    self.timer = timers.set(
                        time_ticks,
                        delay,
                        self.caller_id,
                        TIMER_CB_TEXTBOX_EXPIRED,
                    );
                    has_msg = true;
                    break;
                }
            }
        }

        if !has_msg {
            return self.rect();
        }

        let Some(font) = font else {
            return self.rect();
        };
        let bytes = self.messages[0].text.as_bytes();
        let mut idx = 0usize;
        let mut y = self.offset_y;

        while idx < bytes.len() {
            if y + font.height > self.offset_y + self.height {
                break;
            }

            let mut line_w = 0i32;
            let mut last_space: Option<usize> = None;
            let mut scan = idx;
            while scan < bytes.len() {
                let ch = bytes[scan] & 0x7F;
                if ch == 0 || ch == b'\n' {
                    break;
                }
                if let Some(ref g) = font.chars[ch as usize] {
                    let next_w = line_w + g.width + font.gap_width;
                    if next_w > self.width {
                        if let Some(sp) = last_space {
                            scan = sp;
                        }
                        break;
                    }
                    if bytes[scan] == b' ' {
                        last_space = Some(scan);
                    }
                    line_w = next_w;
                }
                scan += 1;
            }

            let mut x = self.offset_x;
            while idx < scan {
                let ch = bytes[idx] & 0x7F;
                idx += 1;
                if let Some(ref g) = font.chars[ch as usize] {
                    if render_has_bg {
                        gdrv_copy_bitmap_w_transparency(
                            vscreen,
                            g.width,
                            g.height,
                            x,
                            y,
                            g,
                            0,
                            0,
                        );
                    } else {
                        gdrv_copy_bitmap(vscreen, g.width, g.height, x, y, g, 0, 0);
                    }
                    x += font.gap_width + g.width;
                }
            }

            while idx < bytes.len() && (bytes[idx] & 0x7F) == b' ' {
                idx += 1;
            }
            if idx < bytes.len() && (bytes[idx] & 0x7F) == b'\n' {
                idx += 1;
            }
            y += font.height;
        }

        self.rect()
    }

    /// `0x010144B7`: `pb_textbox_display`
    #[allow(clippy::too_many_arguments)]
    pub fn display(
        &mut self,
        text: &str,
        seconds: f32,
        vscreen: &mut Bitmap8,
        bg: Option<&Bitmap8>,
        font: Option<&MsgFont>,
        render_has_bg: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
    ) {
        if !self.messages.is_empty() && self.messages.back().is_some_and(|t| t.text == text) {
            if let Some(tail) = self.messages.back_mut() {
                tail.refresh(time_ticks, seconds);
            }
            if self.messages.len() == 1 {
                if self.timer != 0 && self.timer != -1 {
                    timers.kill(self.timer);
                }
                if seconds == -1.0 {
                    self.timer = -1;
                } else {
                    self.timer = timers.set(
                        time_ticks,
                        seconds,
                        self.caller_id,
                        TIMER_CB_TEXTBOX_EXPIRED,
                    );
                }
            }
            return;
        }

        if self.timer == -1 {
            self.clear(vscreen, bg, timers);
        }

        self.messages.push_back(TextBoxMessage::new(time_ticks, text, seconds));

        if self.timer == 0 {
            self.draw(vscreen, bg, font, render_has_bg, timers, time_ticks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::score::ScoreDisplay;
    use pinball_assets::crc::crc32;

    fn make_synthetic_font() -> Vec<u8> {
        let mut buf = vec![0u8; 0x86];
        buf[0..2].copy_from_slice(&1i16.to_le_bytes()); // gap_w = 1
        buf[4..6].copy_from_slice(&3i16.to_le_bytes()); // height = 3
        // Glyphs ' ', 'A', 'B'
        let glyphs: &[(u8, u8, &[u8])] = &[
            (b' ', 2, &[0, 0, 0, 0, 0, 0]),
            (b'A', 3, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
            (b'B', 2, &[10, 11, 12, 13, 14, 15]),
        ];
        for &(ch, w, px) in glyphs {
            buf[6 + ch as usize] = w;
            buf.push(0xAA); // leading byte (ignored)
            buf.extend_from_slice(px);
        }
        buf
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn msg_font_and_textbox_work_cross_target() {
        let font = MsgFont::from_rcdata(&make_synthetic_font()).unwrap();
        assert_eq!(font.gap_width, 1);
        assert_eq!(font.height, 3);
        let ga = font.chars[b'A' as usize].as_ref().unwrap();
        // top-down [1,2,3 / 4,5,6 / 7,8,9] -> bottom-up [7,8,9 / 4,5,6 / 1,2,3]
        assert_eq!(ga.pixels, vec![7, 8, 9, 4, 5, 6, 1, 2, 3]);

        // EndTicks-Formel prüfen
        let m = TextBoxMessage::new(1000, "A B", 2.5);
        assert_eq!(m.end_ticks, 3500);
        assert_eq!(m.time_left(1500), 2.0);

        // TextBox Queue + Ablauf + Word-Wrap
        let mut vscreen = Bitmap8::new_raw(20, 12, true).unwrap();
        let mut timers = TimerQueue::new(64);
        let mut tb = TextBox::new(0, 0, 12, 12, 1);
        tb.display("A B A", 1.0, &mut vscreen, None, Some(&font), false, &mut timers, 1000);
        let c1 = crc32(&vscreen.pixels);
        assert_ne!(c1, crc32(&vec![0u8; vscreen.pixels.len()]));
        assert_eq!(tb.messages.len(), 1);
        assert!(tb.timer > 0);

        // Zweite & dritte Meldung in Queue
        tb.display("B", 2.0, &mut vscreen, None, Some(&font), false, &mut timers, 1000);
        tb.display("A", -1.0, &mut vscreen, None, Some(&font), false, &mut timers, 1000);
        assert_eq!(tb.messages.len(), 3);

        // Ablauf über TimerQueue schaltet auf nächste Meldung weiter
        let mut fired_count = 0usize;
        timers.check(2000, |q, cb, _tid, _caller| {
            assert_eq!(cb, TIMER_CB_TEXTBOX_EXPIRED);
            assert!(tb.timer_expired(&mut vscreen, None, Some(&font), false, q, 2000));
            fired_count += 1;
        });
        assert_eq!(fired_count, 1);
        assert_eq!(tb.messages.len(), 2);
        assert_ne!(crc32(&vscreen.pixels), c1);

        // Clear leert Queue und Timer
        tb.clear(&mut vscreen, None, &mut timers);
        assert_eq!(tb.messages.len(), 0);
        assert_eq!(tb.timer, 0);
        assert_eq!(timers.active_count(), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn score_display_respects_bounds_cross_target() {
        let mut vscreen = Bitmap8::new_raw(40, 8, true).unwrap();
        let mut char_bmp: [Option<Bitmap8>; 10] = Default::default();
        for (d, slot) in char_bmp.iter_mut().enumerate() {
            let mut b = Bitmap8::new_raw(4, 5, false).unwrap();
            b.pixels.fill((d + 1) as u8);
            *slot = Some(b);
        }
        let mut sc = ScoreDisplay {
            score: -9999,
            dirty_flag: false,
            x: 0,
            y: 0,
            width: 40,
            height: 8,
            char_bmp,
        };

        // > 1_000_000_000 wird ignoriert (dirty_flag bleibt true)
        sc.set(1_000_000_001);
        assert!(sc.update(&mut vscreen, None, false).is_none());
        assert!(sc.dirty_flag);

        // == 1_000_000_000 ist erlaubt
        sc.set(1_000_000_000);
        assert!(sc.update(&mut vscreen, None, false).is_some());
        assert!(!sc.dirty_flag);
        assert_ne!(crc32(&vscreen.pixels), crc32(&vec![0u8; vscreen.pixels.len()]));

        // < 0 löscht nur
        sc.set(-9999);
        assert!(sc.update(&mut vscreen, None, false).is_some());
        assert_eq!(crc32(&vscreen.pixels), crc32(&vec![0u8; vscreen.pixels.len()]));

        // Transparenz-Pfad (render_has_bg = true vs. false) über nicht-schwarzem Hintergrund
        let mut bg = Bitmap8::new_raw(40, 8, true).unwrap();
        bg.pixels.fill(77);
        let mut digit1 = Bitmap8::new_raw(4, 5, false).unwrap();
        digit1.pixels[0] = 0; // transparent
        digit1.pixels[1] = 99; // deckend
        sc.char_bmp[1] = Some(digit1);

        sc.set(1);
        sc.update(&mut vscreen, Some(&bg), true);
        let stride = vscreen.stride as usize;
        // bottom-up Zeile 0 von digit1 (y=0, h=5 in 8px vscreen -> Pufferzeile 8-5-0 = 3), x = 40 - 4 = 36
        assert_eq!(vscreen.pixels[3 * stride + 36], 77, "px=0 bleibt bei render_has_bg=true Hintergrund");
        assert_eq!(vscreen.pixels[3 * stride + 37], 99);

        sc.set(1);
        sc.update(&mut vscreen, Some(&bg), false);
        assert_eq!(vscreen.pixels[3 * stride + 36], 0, "px=0 überschreibt bei render_has_bg=false");
        assert_eq!(vscreen.pixels[3 * stride + 37], 99);
    }

}
