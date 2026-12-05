//! Native ESC/POS thermal command builder for receipts, kitchen tickets, and cash drawers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left = 0,
    Center = 1,
    Right = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSize {
    Normal = 0x00,
    DoubleHeight = 0x01,
    DoubleWidth = 0x10,
    DoubleBoth = 0x11,
}

/// Computes character columns per line for standard 58mm and 80mm thermal rolls.
pub fn columns_for_paper_width(paper_width_mm: i32) -> usize {
    if paper_width_mm <= 58 {
        32
    } else {
        48
    }
}

/// Low-level ESC/POS byte stream and mirrored human-readable text preview builder.
#[derive(Debug, Default, Clone)]
pub struct EscPosBuilder {
    buf: Vec<u8>,
    preview: String,
}

impl EscPosBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes the printer (`ESC @`).
    pub fn init(&mut self) -> &mut Self {
        self.buf.extend_from_slice(&[0x1B, 0x40]);
        self
    }

    /// Selects active printer codepage (`ESC t n`).
    pub fn codepage(&mut self, cp: u8) -> &mut Self {
        self.buf.extend_from_slice(&[0x1B, 0x74, cp]);
        self
    }

    /// Sets horizontal alignment (`ESC a n`).
    pub fn align(&mut self, align: Align) -> &mut Self {
        self.buf.extend_from_slice(&[0x1B, 0x61, align as u8]);
        self
    }

    /// Toggles bold emphasis (`ESC E n`).
    pub fn bold(&mut self, on: bool) -> &mut Self {
        self.buf.extend_from_slice(&[0x1B, 0x45, u8::from(on)]);
        self
    }

    /// Sets character width/height multiplier (`GS ! n`).
    pub fn size(&mut self, size: TextSize) -> &mut Self {
        self.buf.extend_from_slice(&[0x1D, 0x21, size as u8]);
        self
    }

    /// Writes a text line followed by LF.
    pub fn line(&mut self, text: &str) -> &mut Self {
        self.buf.extend_from_slice(text.as_bytes());
        self.buf.push(b'\n');
        self.preview.push_str(text);
        self.preview.push('\n');
        self
    }

    /// Writes an empty line feed.
    pub fn empty_line(&mut self) -> &mut Self {
        self.buf.push(b'\n');
        self.preview.push('\n');
        self
    }

    /// Writes a repeated separator rule sized to the paper column width.
    pub fn separator(&mut self, ch: char, cols: usize) -> &mut Self {
        let count = cols.clamp(16, 64);
        let rule: String = std::iter::repeat_n(ch, count).collect();
        self.line(&rule)
    }

    /// Writes left and right columns padded to fit within `cols`.
    pub fn left_right(&mut self, left: &str, right: &str, cols: usize) -> &mut Self {
        let width = cols.clamp(16, 64);
        let left_len = left.chars().count();
        let right_len = right.chars().count();
        if left_len + right_len + 1 <= width {
            let spaces = width - left_len - right_len;
            let formatted = format!("{left}{}{right}", " ".repeat(spaces));
            self.line(&formatted)
        } else {
            self.line(&format!("{left}  {right}"))
        }
    }

    /// Emits a Model 2 QR code (`GS ( k`) when `data` is non-empty and fits payload limits.
    pub fn qr_code(&mut self, data: &str, module_size: u8) -> &mut Self {
        let trimmed = data.trim();
        if trimmed.is_empty() || trimmed.len() > 700 {
            return self;
        }
        let size = module_size.clamp(2, 12);
        let store_len = trimmed.len() + 3;
        let p_l = (store_len & 0xFF) as u8;
        let p_h = ((store_len >> 8) & 0xFF) as u8;

        // Model 2
        self.buf
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]);
        // Module size
        self.buf
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, size]);
        // Error correction level M (49)
        self.buf
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31]);
        // Store symbol data
        self.buf
            .extend_from_slice(&[0x1D, 0x28, 0x6B, p_l, p_h, 0x31, 0x50, 0x30]);
        self.buf.extend_from_slice(trimmed.as_bytes());
        // Print stored symbol
        self.buf
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]);
        self.preview.push_str(&format!("[QR: {trimmed}]\n"));
        self
    }

    /// Feeds `lines` vertical lines (`ESC d n`).
    pub fn feed(&mut self, lines: u8) -> &mut Self {
        self.buf.extend_from_slice(&[0x1B, 0x64, lines]);
        self
    }

    /// Partial paper cut (`GS V 66 0`).
    pub fn cut_partial(&mut self) -> &mut Self {
        self.buf.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
        self.preview.push_str("--- [CUT] ---\n");
        self
    }

    /// Triggers standard RJ11 cash drawer pulse on pin 2 (`ESC p 0 25 250`).
    pub fn open_cash_drawer(&mut self) -> &mut Self {
        self.buf
            .extend_from_slice(&[0x1B, 0x70, 0x00, 0x19, 0xFA]);
        self.preview.push_str("[CASH DRAWER KICK]\n");
        self
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn preview_text(&self) -> &str {
        &self.preview
    }

    pub fn into_parts(self) -> (Vec<u8>, String) {
        (self.buf, self.preview)
    }
}
