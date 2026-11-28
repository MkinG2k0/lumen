use image::{ImageFormat, RgbaImage};
use std::cell::Cell;
use std::io::Cursor;
use windows::core::HSTRING;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

#[derive(Debug, Clone, Copy)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    pub fn from_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: left,
            y: top,
            w: (right - left).max(0),
            h: (bottom - top).max(0),
        }
    }

    pub fn left(self) -> i32 {
        self.x
    }

    pub fn top(self) -> i32 {
        self.y
    }

    pub fn right(self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn inflate(self, dx: i32, dy: i32) -> Self {
        Self::from_ltrb(
            self.left() - dx,
            self.top() - dy,
            self.right() + dx,
            self.bottom() + dy,
        )
    }

    pub fn intersect(self, other: Self) -> Self {
        let left = self.left().max(other.left());
        let top = self.top().max(other.top());
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= left || bottom <= top {
            Self {
                x: left,
                y: top,
                w: 0,
                h: 0,
            }
        } else {
            Self::from_ltrb(left, top, right, bottom)
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.w <= 0 || self.h <= 0 {
            return other;
        }
        if other.w <= 0 || other.h <= 0 {
            return self;
        }
        Self::from_ltrb(
            self.left().min(other.left()),
            self.top().min(other.top()),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    pub fn contains_point(self, x: i32, y: i32) -> bool {
        x >= self.left() && x < self.right() && y >= self.top() && y < self.bottom()
    }

    pub fn area(self) -> i32 {
        self.w.saturating_mul(self.h)
    }
}

#[derive(Debug, Clone)]
pub struct OcrLineInfo {
    pub text: String,
    pub translation: String,
    pub bounds: RectI,
    pub word_bounds: Vec<RectI>,
    pub line_bounds: Vec<RectI>,
}

fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|err| err.to_string())?;
    Ok(png.into_inner())
}

fn ensure_com() {
    thread_local! {
        static READY: Cell<bool> = const { Cell::new(false) };
    }
    READY.with(|ready| {
        if ready.get() {
            return;
        }
        let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let ok = started.is_ok() || started == RPC_E_CHANGED_MODE;
        if ok {
            ready.set(true);
        }
    });
}

pub fn recognize_lines(image: &RgbaImage) -> Result<Vec<OcrLineInfo>, String> {
    ensure_com();
    let png = png_bytes(image)?;
    let stream = InMemoryRandomAccessStream::new().map_err(|err| err.to_string())?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|err| err.to_string())?;
    writer.WriteBytes(&png).map_err(|err| err.to_string())?;
    writer
        .StoreAsync()
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    writer.DetachStream().map_err(|err| err.to_string())?;
    stream.Seek(0).map_err(|err| err.to_string())?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let bitmap = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)
        .map_err(|err| err.to_string())?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|err| err.to_string())?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let lines = result.Lines().map_err(|err| err.to_string())?;
    let mut out = Vec::new();
    for line in lines {
        let text = line.Text().unwrap_or_else(|_| HSTRING::new()).to_string();
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let words = match line.Words() {
            Ok(words) => words,
            Err(_) => continue,
        };
        let mut word_bounds = Vec::new();
        let mut left = f64::MAX;
        let mut top = f64::MAX;
        let mut right = f64::MIN;
        let mut bottom = f64::MIN;
        let mut any = false;
        for word in words {
            let rect = match word.BoundingRect() {
                Ok(rect) => rect,
                Err(_) => continue,
            };
            let x = f64::from(rect.X);
            let y = f64::from(rect.Y);
            let w = f64::from(rect.Width);
            let h = f64::from(rect.Height);
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            any = true;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + w);
            bottom = bottom.max(y + h);
            word_bounds.push(RectI::from_ltrb(
                x.floor() as i32,
                y.floor() as i32,
                (x + w).ceil() as i32,
                (y + h).ceil() as i32,
            ));
        }
        if !any || word_bounds.is_empty() {
            continue;
        }
        let line_bounds = RectI::from_ltrb(
            left.floor() as i32,
            top.floor() as i32,
            right.ceil() as i32,
            bottom.ceil() as i32,
        );
        out.push(OcrLineInfo {
            text,
            translation: String::new(),
            bounds: line_bounds,
            word_bounds,
            line_bounds: vec![line_bounds],
        });
    }
    Ok(out)
}
