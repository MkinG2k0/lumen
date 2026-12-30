use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::path::Path;

use base64::Engine;
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows_numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::{E_INVALIDARG, E_UNEXPECTED, FALSE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1Image,
    ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_PARAMETERS1,
    D2D1_LINE_JOIN_ROUND, D2D1_MAP_OPTIONS_READ, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES1, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use super::theme::{pt, Color, Rect};

const SHADOW_PADDING: f32 = 10.0;
const SHADOW_OFFSET_Y: f32 = 1.5;
const SHADOW_SCALE: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFamily {
    Sans,
    Mono,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    family: FontFamily,
    size_tenths: u16,
    weight: u16,
    align: TextAlign,
    v_center: bool,
    ellipsis: bool,
    wrap: bool,
}

pub struct GpuContext {
    pub d3d: ID3D11Device,
    pub dxgi_factory: IDXGIFactory2,
    pub d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    pub dc: ID2D1DeviceContext,
    pub dcomp: IDCompositionDevice,
    pub dwrite: IDWriteFactory,
    pub brush: ID2D1SolidColorBrush,
    pub round_stroke: ID2D1StrokeStyle,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    icons: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
    images: RefCell<HashMap<String, Option<(ID2D1Bitmap1, u32, u32)>>>,
    shadows: RefCell<HashMap<u32, ID2D1Bitmap1>>,
}

thread_local! {
    static GPU: RefCell<Option<GpuContext>> = const { RefCell::new(None) };
}

pub fn with_gpu<R>(f: impl FnOnce(&GpuContext) -> windows::core::Result<R>) -> windows::core::Result<R> {
    GPU.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if borrow.is_none() {
            *borrow = Some(GpuContext::new()?);
        }
        f(borrow.as_ref().expect("gpu initialized"))
    })
}

impl GpuContext {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let mut d3d = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            if D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )
            .is_err()
            {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    Default::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )?;
            }
            let d3d = d3d.expect("d3d device");
            let dxgi_device: IDXGIDevice = d3d.cast()?;
            let adapter = dxgi_device.GetAdapter()?;
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent()?;

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = d2d_factory.CreateDevice(&dxgi_device)?;
            let dc = d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let brush = dc.CreateSolidColorBrush(&Color::TRANSPARENT.d2d(), None)?;
            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let round_stroke = d2d_factory.CreateStrokeStyle(&stroke_props, None)?.into();

            Ok(Self {
                d3d,
                dxgi_factory,
                d2d_factory,
                _d2d_device: d2d_device,
                dc,
                dcomp,
                dwrite,
                brush,
                round_stroke,
                formats: RefCell::new(HashMap::new()),
                icons: RefCell::new(HashMap::new()),
                images: RefCell::new(HashMap::new()),
                shadows: RefCell::new(HashMap::new()),
            })
        }
    }

    pub fn set_color(&self, color: Color) {
        unsafe {
            self.brush.SetColor(&color.d2d());
        }
    }

    pub fn fill_rect(&self, rect: Rect, color: Color) {
        if color.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.set_color(color);
        unsafe {
            self.dc.FillRectangle(&rect.d2d(), &self.brush);
        }
    }

    pub fn fill_polygon(&self, points: &[Vector2], color: Color) {
        if color.a <= 0.001 || points.len() < 3 {
            return;
        }
        let Ok(geo) = (unsafe { self.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };
        unsafe {
            sink.BeginFigure(
                points[0],
                windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_BEGIN_FILLED,
            );
            sink.AddLines(&points[1..]);
            sink.EndFigure(windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
        }
        self.set_color(color);
        unsafe {
            self.dc.FillGeometry(&geo, &self.brush, None);
        }
    }

    pub fn fill_rounded_rect(&self, rect: Rect, radius: f32, color: Color) {
        if color.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
        self.set_color(color);
        unsafe {
            self.dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect.d2d(),
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_rounded_rect(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        if color.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
        self.set_color(color);
        unsafe {
            self.dc.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect.d2d(),
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                width,
                None,
            );
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        if color.a <= 0.001 || radius <= 0.0 {
            return;
        }
        self.set_color(color);
        unsafe {
            self.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt(cx, cy),
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, width: f32, color: Color) {
        self.stroke_ellipse(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            width,
            color,
        );
    }

    pub fn stroke_ellipse(&self, rect: Rect, width: f32, color: Color) {
        if color.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let rx = rect.w * 0.5;
        let ry = rect.h * 0.5;
        self.set_color(color);
        unsafe {
            self.dc.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt(rect.x + rx, rect.y + ry),
                    radiusX: rx,
                    radiusY: ry,
                },
                &self.brush,
                width,
                Some(&self.round_stroke),
            );
        }
    }

    pub fn draw_line(&self, ax: f32, ay: f32, bx: f32, by: f32, width: f32, color: Color) {
        if color.a <= 0.001 {
            return;
        }
        self.set_color(color);
        unsafe {
            self.dc
                .DrawLine(pt(ax, ay), pt(bx, by), &self.brush, width, Some(&self.round_stroke));
        }
    }

    pub fn draw_polyline(&self, points: &[Vector2], width: f32, closed: bool, color: Color) {
        if color.a <= 0.001 || points.len() < 2 {
            return;
        }
        let Ok(geo) = (unsafe { self.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };
        unsafe {
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLines(&points[1..]);
            sink.EndFigure(if closed {
                windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            let _ = sink.Close();
        }
        self.set_color(color);
        unsafe {
            self.dc
                .DrawGeometry(&geo, &self.brush, width, Some(&self.round_stroke));
        }
    }

    pub fn fill_path(&self, geo: &ID2D1PathGeometry, color: Color) {
        if color.a <= 0.001 {
            return;
        }
        self.set_color(color);
        unsafe {
            self.dc.FillGeometry(geo, &self.brush, None);
        }
    }

    pub fn stroke_path(&self, geo: &ID2D1PathGeometry, width: f32, color: Color) {
        if color.a <= 0.001 {
            return;
        }
        self.set_color(color);
        unsafe {
            self.dc
                .DrawGeometry(geo, &self.brush, width, Some(&self.round_stroke));
        }
    }

    pub fn d2d_factory(&self) -> &ID2D1Factory1 {
        &self.d2d_factory
    }

    /// Освобождает кеш декодированных крупных изображений (фото/миниатюры) при закрытии окон.
    pub fn clear_images(&self) {
        self.images.borrow_mut().clear();
    }

    /// Просит DXGI/драйвер немедленно сбросить временные GPU/RAM буферы.
    pub fn trim_gpu(&self) {
        if let Ok(dxgi3) = self.d3d.cast::<IDXGIDevice3>() {
            unsafe {
                dxgi3.Trim();
            }
        }
    }

    /// Рисует живой мини-спарклайн (полупрозрачная заливка под кривой + чёткая линия).
    pub fn draw_sparkline(
        &self,
        rect: Rect,
        points: &[f32],
        fixed_max: Option<f32>,
        accent: Color,
        alpha: f32,
    ) {
        if points.len() < 2 || alpha <= 0.001 || rect.w <= 4.0 || rect.h <= 4.0 {
            return;
        }
        let peak = fixed_max.unwrap_or_else(|| {
            points
                .iter()
                .copied()
                .fold(1.0f32, |acc, v| if v.is_finite() { acc.max(v) } else { acc })
        });
        let span = peak.max(0.001);
        let n = points.len();
        let mut line: Vec<Vector2> = Vec::with_capacity(n);
        for (i, &val) in points.iter().enumerate() {
            let v = if val.is_finite() { val.max(0.0) } else { 0.0 };
            let norm = (v / span).clamp(0.0, 1.0);
            let x = rect.x + (i as f32 / (n - 1).max(1) as f32) * rect.w;
            let y = rect.bottom() - 2.0 - norm * (rect.h - 6.0).max(2.0);
            line.push(pt(x, y));
        }
        let mut area = Vec::with_capacity(n + 2);
        area.extend_from_slice(&line);
        area.push(pt(rect.right(), rect.bottom()));
        area.push(pt(rect.x, rect.bottom()));
        self.fill_polygon(&area, accent.with_alpha(0.15 * alpha));
        self.draw_polyline(&line, 1.35, false, accent.with_alpha(0.75 * alpha));
    }

    pub fn draw_card_shadow(&self, card: Rect, radius: f32, alpha: f32) {
        if alpha <= 0.001 || card.w <= 2.0 || card.h <= 2.0 {
            return;
        }
        let radius = radius.clamp(0.0, (card.w.min(card.h) - 2.0) * 0.5) as u32;
        let edge = SHADOW_PADDING + radius as f32;
        let size = ((edge * 2.0 + 2.0) * SHADOW_SCALE) as u32;
        let bitmap = {
            let mut shadows = self.shadows.borrow_mut();
            if let Some(bitmap) = shadows.get(&radius) {
                bitmap.clone()
            } else {
                let pixels = shadow_pixels(size, radius as f32);
                let Some(bitmap) = self.create_bgra_bitmap(size, size, &pixels) else {
                    return;
                };
                shadows.insert(radius, bitmap.clone());
                bitmap
            }
        };

        // Stretch the center and straight edges while keeping each corner at its native size.
        let inner = edge * SHADOW_SCALE;
        let source = [0.0, inner, size as f32 - inner, size as f32];
        let x = [
            card.x - SHADOW_PADDING,
            card.x + radius as f32,
            card.right() - radius as f32,
            card.right() + SHADOW_PADDING,
        ];
        let y = [
            card.y - SHADOW_PADDING,
            card.y + radius as f32,
            card.bottom() - radius as f32,
            card.bottom() + SHADOW_PADDING,
        ];
        for row in 0..3 {
            for col in 0..3 {
                let dest = Rect::new(
                    x[col],
                    y[row] + SHADOW_OFFSET_Y,
                    x[col + 1] - x[col],
                    y[row + 1] - y[row],
                );
                let src = Rect::new(
                    source[col],
                    source[row],
                    source[col + 1] - source[col],
                    source[row + 1] - source[row],
                );
                self.draw_bitmap(&bitmap, dest, Some(src), alpha);
            }
        }
    }

    pub fn push_clip(&self, rect: Rect) {
        unsafe {
            self.dc
                .PushAxisAlignedClip(&rect.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    fn text_format(&self, key: FormatKey) -> windows::core::Result<IDWriteTextFormat> {
        if let Some(cached) = self.formats.borrow().get(&key) {
            return Ok(cached.clone());
        }
        let family: PCWSTR = match key.family {
            FontFamily::Sans => w!("Segoe UI"),
            FontFamily::Mono => w!("Cascadia Mono"),
        };
        let format = unsafe {
            let fmt = self.dwrite.CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT(key.weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                key.size_tenths as f32 / 10.0,
                w!("ru-RU"),
            )?;
            let _ = fmt.SetTextAlignment(match key.align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(if key.v_center {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            let _ = fmt.SetWordWrapping(if key.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if key.ellipsis {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(sign) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trimming, &sign);
                }
            }
            fmt
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &self,
        text: &str,
        rect: Rect,
        family: FontFamily,
        size: f32,
        weight: u16,
        align: TextAlign,
        v_center: bool,
        ellipsis: bool,
        color: Color,
    ) {
        if text.is_empty() || color.a <= 0.001 || rect.w <= 0.5 || rect.h <= 0.5 {
            return;
        }
        let key = FormatKey {
            family,
            size_tenths: (size * 10.0).round() as u16,
            weight,
            align,
            v_center,
            ellipsis,
            wrap: false,
        };
        let Ok(format) = self.text_format(key) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        self.set_color(color);
        unsafe {
            self.dc.DrawText(
                &wide,
                &format,
                &rect.d2d(),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_wrapped(
        &self,
        text: &str,
        rect: Rect,
        family: FontFamily,
        size: f32,
        weight: u16,
        color: Color,
    ) {
        if text.is_empty() || color.a <= 0.001 || rect.w <= 0.5 || rect.h <= 0.5 {
            return;
        }
        let key = FormatKey {
            family,
            size_tenths: (size * 10.0).round() as u16,
            weight,
            align: TextAlign::Left,
            v_center: false,
            ellipsis: true,
            wrap: true,
        };
        let Ok(format) = self.text_format(key) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        self.set_color(color);
        unsafe {
            self.dc.DrawText(
                &wide,
                &format,
                &rect.d2d(),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn measure_text_width(&self, text: &str, family: FontFamily, size: f32, weight: u16) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let key = FormatKey {
            family,
            size_tenths: (size * 10.0).round() as u16,
            weight,
            align: TextAlign::Left,
            v_center: false,
            ellipsis: false,
            wrap: false,
        };
        let Ok(format) = self.text_format(key) else {
            return 0.0;
        };
        let wide = HSTRING::from(text);
        let layout: windows::core::Result<IDWriteTextLayout> = unsafe {
            self.dwrite
                .CreateTextLayout(&wide, &format, 4000.0, 200.0)
        };
        let Ok(layout) = layout else {
            return 0.0;
        };
        let mut metrics = Default::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            metrics.widthIncludingTrailingWhitespace
        } else {
            0.0
        }
    }

    pub fn measure_text_height(
        &self,
        text: &str,
        max_width: f32,
        family: FontFamily,
        size: f32,
        weight: u16,
    ) -> f32 {
        if text.is_empty() || max_width <= 1.0 {
            return 0.0;
        }
        let key = FormatKey {
            family,
            size_tenths: (size * 10.0).round() as u16,
            weight,
            align: TextAlign::Left,
            v_center: false,
            ellipsis: false,
            wrap: true,
        };
        let Ok(format) = self.text_format(key) else {
            return 0.0;
        };
        let wide = HSTRING::from(text);
        let layout: windows::core::Result<IDWriteTextLayout> = unsafe {
            self.dwrite
                .CreateTextLayout(&wide, &format, max_width, 4000.0)
        };
        let Ok(layout) = layout else {
            return 0.0;
        };
        let mut metrics = Default::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            metrics.height
        } else {
            0.0
        }
    }

    /// Рисует файл изображения (JPEG/PNG) с кешированием `ID2D1Bitmap1` (`cover` или `contain`).
    pub fn draw_image_file(&self, path: &Path, dest: Rect, cover: bool, opacity: f32) -> bool {
        if opacity <= 0.001 || dest.w <= 1.0 || dest.h <= 1.0 {
            return false;
        }
        let key = path.to_string_lossy().into_owned();
        let entry = {
            let mut cache = self.images.borrow_mut();
            if let Some(hit) = cache.get(&key) {
                hit.clone()
            } else {
                let decoded = std::fs::read(path)
                    .ok()
                    .and_then(|bytes| decode_image_bitmap(&self.dc, &bytes));
                if cache.len() > 48 {
                    cache.clear();
                }
                cache.insert(key, decoded.clone());
                decoded
            }
        };
        let Some((bitmap, iw, ih)) = entry else {
            return false;
        };
        let src_w = iw as f32;
        let src_h = ih as f32;
        let (src_rect, dst_rect) = if cover {
            let dest_ratio = dest.w / dest.h;
            let src_ratio = src_w / src_h;
            if src_ratio > dest_ratio {
                let crop_w = src_h * dest_ratio;
                let sx = (src_w - crop_w) * 0.5;
                (Rect::new(sx, 0.0, crop_w, src_h), dest)
            } else {
                let crop_h = src_w / dest_ratio;
                let sy = (src_h - crop_h) * 0.5;
                (Rect::new(0.0, sy, src_w, crop_h), dest)
            }
        } else {
            let scale = (dest.w / src_w).min(dest.h / src_h);
            let rw = src_w * scale;
            let rh = src_h * scale;
            (
                Rect::new(0.0, 0.0, src_w, src_h),
                Rect::new(
                    dest.x + (dest.w - rw) * 0.5,
                    dest.y + (dest.h - rh) * 0.5,
                    rw,
                    rh,
                ),
            )
        };
        unsafe {
            self.dc.DrawBitmap(
                &bitmap,
                Some(&dst_rect.d2d()),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src_rect.d2d()),
                None,
            );
        }
        true
    }

    /// Рисует PNG/JPEG data URL с `cover`-обрезкой (для миниатюр фото и аватаров) и GPU-кешем.
    pub fn draw_data_url_cover(&self, cache_key: &str, data_url: &str, dest: Rect, opacity: f32) -> bool {
        if data_url.is_empty() || opacity <= 0.001 || dest.w <= 1.0 || dest.h <= 1.0 {
            return false;
        }
        let entry = {
            let mut cache = self.images.borrow_mut();
            if let Some(hit) = cache.get(cache_key) {
                hit.clone()
            } else {
                let decoded = data_url
                    .split_once("base64,")
                    .map(|(_, b)| b)
                    .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok())
                    .and_then(|bytes| decode_image_bitmap(&self.dc, &bytes));
                if cache.len() > 48 {
                    cache.clear();
                }
                cache.insert(cache_key.to_string(), decoded.clone());
                decoded
            }
        };
        let Some((bitmap, iw, ih)) = entry else {
            return false;
        };
        let src_w = iw as f32;
        let src_h = ih as f32;
        let dest_ratio = dest.w / dest.h;
        let src_ratio = src_w / src_h;
        let src_rect = if src_ratio > dest_ratio {
            let crop_w = src_h * dest_ratio;
            Rect::new((src_w - crop_w) * 0.5, 0.0, crop_w, src_h)
        } else {
            let crop_h = src_w / dest_ratio;
            Rect::new(0.0, (src_h - crop_h) * 0.5, src_w, crop_h)
        };
        unsafe {
            self.dc.DrawBitmap(
                &bitmap,
                Some(&dest.d2d()),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src_rect.d2d()),
                None,
            );
        }
        true
    }

    pub fn draw_data_url_ellipse(
        &self,
        cache_key: &str,
        data_url: &str,
        dest: Rect,
        opacity: f32,
    ) -> bool {
        if data_url.is_empty() || opacity <= 0.001 || dest.w <= 1.0 || dest.h <= 1.0 {
            return false;
        }
        let rx = dest.w * 0.5;
        let ry = dest.h * 0.5;
        let ellipse = D2D1_ELLIPSE {
            point: pt(dest.x + rx, dest.y + ry),
            radiusX: rx,
            radiusY: ry,
        };
        let Ok(mask) = (unsafe { self.d2d_factory.CreateEllipseGeometry(&ellipse) }) else {
            return false;
        };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: dest.d2d(),
            geometricMask: ManuallyDrop::new(Some(mask.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        unsafe { self.dc.PushLayer(&layer, None) };
        let drawn = self.draw_data_url_cover(cache_key, data_url, dest, opacity);
        unsafe { self.dc.PopLayer() };
        drop(ManuallyDrop::into_inner(layer.geometricMask));
        drawn
    }

    /// Рисует PNG data URL (`data:image/png;base64,...`) с кешированием `ID2D1Bitmap1`.
    pub fn draw_data_url_icon(&self, data_url: &str, dest: Rect) -> bool {
        if data_url.is_empty() {
            return false;
        }
        let bitmap = {
            let mut cache = self.icons.borrow_mut();
            if let Some(entry) = cache.get(data_url) {
                entry.clone()
            } else {
                let decoded = decode_png_bitmap(&self.dc, data_url);
                if cache.len() > 256 {
                    cache.clear();
                }
                cache.insert(data_url.to_string(), decoded.clone());
                decoded
            }
        };
        let Some(bitmap) = bitmap else {
            return false;
        };
        unsafe {
            self.dc.DrawBitmap(
                &bitmap,
                Some(&dest.d2d()),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }

    /// Создаёт GPU-битмап напрямую из буфера BGRA (premultiplied / opaque) без декодирования PNG/JPEG.
    pub fn create_bgra_bitmap(
        &self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> Option<ID2D1Bitmap1> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || bgra.len() < expected {
            return None;
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe {
            self.dc
                .CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(bgra.as_ptr().cast()),
                    width * 4,
                    &props,
                )
                .ok()
        }
    }

    /// Рисует произвольный `ID2D1Bitmap1` (с опциональным исходным прямоугольником в пикселях).
    pub fn draw_bitmap(
        &self,
        bitmap: &ID2D1Bitmap1,
        dest: Rect,
        src: Option<Rect>,
        opacity: f32,
    ) {
        if opacity <= 0.001 || dest.w <= 0.5 || dest.h <= 0.5 {
            return;
        }
        let src_d2d = src.map(|r| r.d2d());
        unsafe {
            self.dc.DrawBitmap(
                bitmap,
                Some(&dest.d2d() as *const _),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                src_d2d.as_ref().map(|r| r as *const _),
                None,
            );
        }
    }

    /// Рендерит оффскрин-превью в прозрачный буфер `ID2D1Bitmap1` с тем же DPI, что и `Surface`,
    /// и возвращает пиксели в формате straight RGBA (`width_px * height_px * 4`).
    pub fn render_preview_rgba(
        &self,
        width_px: u32,
        height_px: u32,
        scale: f32,
        draw: impl FnOnce(&Self),
    ) -> windows::core::Result<Vec<u8>> {
        if width_px == 0 || height_px == 0 {
            return Err(windows::core::Error::from(E_INVALIDARG));
        }
        let row_bytes = (width_px as usize)
            .checked_mul(4)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
        let total_bytes = row_bytes
            .checked_mul(height_px as usize)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;

        let scale = if scale.is_finite() {
            scale.max(0.5)
        } else {
            1.0
        };
        let dpi = 96.0 * scale;
        let size = D2D_SIZE_U {
            width: width_px,
            height: height_px,
        };
        let pixel_format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        let target_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let staging_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };

        // Create both bitmaps before mutating device context state.
        let target = unsafe { self.dc.CreateBitmap(size, None, 0, &target_props)? };
        let staging = unsafe { self.dc.CreateBitmap(size, None, 0, &staging_props)? };

        let prev_target: Option<ID2D1Image> = unsafe { self.dc.GetTarget().ok() };
        let mut prev_dpi_x = 96.0;
        let mut prev_dpi_y = 96.0;
        let mut prev_transform = Matrix3x2::identity();
        unsafe {
            self.dc.GetDpi(&mut prev_dpi_x, &mut prev_dpi_y);
            self.dc.GetTransform(&mut prev_transform);
        }

        let mut guard = DrawStateGuard {
            dc: &self.dc,
            prev_target,
            prev_dpi_x,
            prev_dpi_y,
            prev_transform,
            in_draw: false,
        };

        unsafe {
            self.dc.SetTarget(&target);
            self.dc.SetDpi(dpi, dpi);
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.BeginDraw();
            guard.in_draw = true;
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }

        draw(self);

        let end_res = unsafe {
            guard.in_draw = false;
            self.dc.EndDraw(None, None)
        };
        drop(guard);
        end_res?;

        unsafe {
            staging.CopyFromBitmap(None, &target, None)?;
        }
        let mapped = unsafe { staging.Map(D2D1_MAP_OPTIONS_READ)? };
        let _map_guard = BitmapMapGuard(&staging);

        let pitch = mapped.pitch as usize;
        if mapped.bits.is_null() || pitch < row_bytes {
            return Err(windows::core::Error::from(E_UNEXPECTED));
        }

        let mut rgba = vec![0u8; total_bytes];
        for y in 0..height_px as usize {
            let src_offset = y
                .checked_mul(pitch)
                .ok_or_else(|| windows::core::Error::from(E_UNEXPECTED))?;
            let src_row = unsafe { std::slice::from_raw_parts(mapped.bits.add(src_offset), row_bytes) };
            let dst_row = &mut rgba[y * row_bytes..(y + 1) * row_bytes];
            convert_bgra_premul_row_to_rgba(src_row, dst_row);
        }

        Ok(rgba)
    }
}

struct DrawStateGuard<'a> {
    dc: &'a ID2D1DeviceContext,
    prev_target: Option<ID2D1Image>,
    prev_dpi_x: f32,
    prev_dpi_y: f32,
    prev_transform: Matrix3x2,
    in_draw: bool,
}

impl Drop for DrawStateGuard<'_> {
    fn drop(&mut self) {
        unsafe {
            if self.in_draw {
                let _ = self.dc.EndDraw(None, None);
                self.in_draw = false;
            }
            self.dc.SetTransform(&self.prev_transform);
            self.dc.SetDpi(self.prev_dpi_x, self.prev_dpi_y);
            self.dc.SetTarget(self.prev_target.as_ref());
        }
    }
}

struct BitmapMapGuard<'a>(&'a ID2D1Bitmap1);

impl Drop for BitmapMapGuard<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Unmap();
        }
    }
}

fn unpremultiply_channel(channel: u8, alpha: u8) -> u8 {
    let c = u32::from(channel);
    let a = u32::from(alpha);
    ((c * 255 + a / 2) / a).min(255) as u8
}

fn convert_bgra_premul_row_to_rgba(src_bgra: &[u8], dst_rgba: &mut [u8]) {
    for (src, dst) in src_bgra
        .chunks_exact(4)
        .zip(dst_rgba.chunks_exact_mut(4))
    {
        let a = src[3];
        if a == 0 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        } else {
            dst[0] = unpremultiply_channel(src[2], a);
            dst[1] = unpremultiply_channel(src[1], a);
            dst[2] = unpremultiply_channel(src[0], a);
            dst[3] = a;
        }
    }
}

fn shadow_pixels(size: u32, radius: f32) -> Vec<u8> {
    let center = size as f32 * 0.5;
    let mut pixels = vec![0; size as usize * size as usize * 4];
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (((i % size as usize) as f32 + 0.5 - center) / SHADOW_SCALE).abs() - 1.0;
        let y = (((i / size as usize) as f32 + 0.5 - center) / SHADOW_SCALE).abs() - 1.0;
        let distance = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius;
        let t = ((distance + 4.0) / (SHADOW_PADDING + 4.0)).clamp(0.0, 1.0);
        let opacity = (1.0 - t) * (1.0 - t) * (1.0 + 2.0 * t);
        pixel[3] = (opacity * 0.30 * 255.0).round() as u8;
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::{
        convert_bgra_premul_row_to_rgba, shadow_pixels, GpuContext, SHADOW_PADDING, SHADOW_SCALE,
    };
    use crate::shell::native_ui::theme::{Color, Rect};
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
    };
    use windows::Win32::Graphics::Direct2D::{
        ID2D1Image, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
        D2D1_BITMAP_PROPERTIES1,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows_numerics::Matrix3x2;

    #[test]
    fn card_shadow_fades_smoothly_to_transparent() {
        let radius = 16.0;
        let size = ((2.0 * (SHADOW_PADDING + radius) + 2.0) * SHADOW_SCALE) as u32;
        let pixels = shadow_pixels(size, radius);
        let alpha = |x: u32, y: u32| pixels[((y * size + x) * 4 + 3) as usize];
        let center = size / 2;
        let edge = (SHADOW_PADDING * SHADOW_SCALE) as u32;
        assert_eq!(alpha(center, 0), 0);
        assert!(alpha(center, edge) > 40);
        for y in 0..edge {
            let current = alpha(center, y);
            let next = alpha(center, y + 1);
            assert!((current..=current + 5).contains(&next));
            assert_eq!(current, alpha(center, size - 1 - y));
        }
        assert!(alpha(edge, edge) < alpha(center, edge));
    }

    #[test]
    fn bgra_premul_row_converts_to_straight_rgba() {
        let src = [
            50, 100, 150, 0, // transparent with dirty rgb -> zeroed
            10, 20, 30, 255, // opaque BGRA -> RGBA
            128, 64, 0, 128, // semi-transparent premultiplied
            200, 100, 50, 100, // channel > alpha -> clamped to 255
        ];
        let mut dst = [0u8; 16];
        convert_bgra_premul_row_to_rgba(&src, &mut dst);
        assert_eq!(
            dst,
            [
                0, 0, 0, 0, // transparent
                30, 20, 10, 255, // opaque
                0, 128, 255, 128, // straight unpremultiplied
                128, 255, 255, 100, // clamped
            ]
        );
    }

    fn set_sentinel_state(gpu: &GpuContext) -> (ID2D1Image, f32, f32, Matrix3x2) {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 144.0,
            dpiY: 144.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let sentinel_bmp = unsafe {
            gpu.dc
                .CreateBitmap(D2D_SIZE_U { width: 4, height: 4 }, None, 0, &props)
                .expect("sentinel bitmap")
        };
        let sentinel_img: ID2D1Image = sentinel_bmp.cast().expect("bitmap as image");
        let sentinel_dpi_x = 144.0f32;
        let sentinel_dpi_y = 120.0f32;
        let sentinel_transform = Matrix3x2::translation(7.0, 11.0);
        unsafe {
            gpu.dc.SetTarget(&sentinel_img);
            gpu.dc.SetDpi(sentinel_dpi_x, sentinel_dpi_y);
            gpu.dc.SetTransform(&sentinel_transform);
        }
        (sentinel_img, sentinel_dpi_x, sentinel_dpi_y, sentinel_transform)
    }

    fn assert_sentinel_state(
        gpu: &GpuContext,
        expected_target: &ID2D1Image,
        expected_dpi_x: f32,
        expected_dpi_y: f32,
        expected_transform: &Matrix3x2,
    ) {
        let actual_target = unsafe { gpu.dc.GetTarget().expect("target restored") };
        assert_eq!(actual_target.as_raw(), expected_target.as_raw());
        let mut actual_dpi_x = 0.0;
        let mut actual_dpi_y = 0.0;
        unsafe { gpu.dc.GetDpi(&mut actual_dpi_x, &mut actual_dpi_y) };
        assert_eq!((actual_dpi_x, actual_dpi_y), (expected_dpi_x, expected_dpi_y));
        let mut actual_transform = Matrix3x2::default();
        unsafe { gpu.dc.GetTransform(&mut actual_transform) };
        assert_eq!(actual_transform, *expected_transform);
    }

    #[test]
    fn render_preview_rgba_renders_transparent_scaled_and_restores_state() {
        let gpu = GpuContext::new().expect("gpu context");
        assert!(gpu.render_preview_rgba(0, 8, 1.0, |_| {}).is_err());
        assert!(gpu.render_preview_rgba(8, 0, 1.0, |_| {}).is_err());

        let (sentinel_img, dpi_x, dpi_y, transform) = set_sentinel_state(&gpu);

        let rgba = gpu
            .render_preview_rgba(16, 8, 2.0, |g| {
                // At scale = 2.0, 16x8 px corresponds to 8x4 DIPs.
                g.fill_rect(Rect::new(0.0, 0.0, 3.0, 3.0), Color::rgba(255, 0, 0, 1.0));
                g.fill_rect(Rect::new(3.0, 0.0, 3.0, 3.0), Color::rgba(0, 0, 255, 0.5));
            })
            .expect("render_preview_rgba");
        assert_eq!(rgba.len(), 16 * 8 * 4);

        let px = |x: usize, y: usize| {
            let i = (y * 16 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        assert_eq!(px(0, 0), [255, 0, 0, 255]);
        assert_eq!(px(5, 5), [255, 0, 0, 255]);

        let semi = px(10, 2);
        assert!(semi[0] <= 5 && semi[1] <= 5, "unexpected r/g: {semi:?}");
        assert!(semi[2] >= 250, "expected straight blue near 255: {semi:?}");
        assert!((126..=129).contains(&semi[3]), "expected alpha near 128: {semi:?}");

        assert_eq!(px(12, 2), [0, 0, 0, 0]);
        assert_eq!(px(15, 7), [0, 0, 0, 0]);
        assert_sentinel_state(&gpu, &sentinel_img, dpi_x, dpi_y, &transform);
    }

    #[test]
    fn render_preview_rgba_restores_state_on_end_draw_error() {
        let gpu = GpuContext::new().expect("gpu context");
        let (sentinel_img, dpi_x, dpi_y, transform) = set_sentinel_state(&gpu);

        let res = gpu.render_preview_rgba(8, 8, 1.0, |g| {
            g.push_clip(Rect::new(0.0, 0.0, 4.0, 4.0));
            // Intentionally omit pop_clip so EndDraw fails.
        });
        assert!(res.is_err(), "expected EndDraw error for unmatched clip");
        assert_sentinel_state(&gpu, &sentinel_img, dpi_x, dpi_y, &transform);
    }
}

fn decode_image_bitmap(dc: &ID2D1DeviceContext, bytes: &[u8]) -> Option<(ID2D1Bitmap1, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for px in img.pixels() {
        let a = u16::from(px[3]);
        let b = ((u16::from(px[2]) * a + 127) / 255) as u8;
        let g = ((u16::from(px[1]) * a + 127) / 255) as u8;
        let r = ((u16::from(px[0]) * a + 127) / 255) as u8;
        bgra.extend_from_slice(&[b, g, r, px[3]]);
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let bmp = unsafe {
        dc.CreateBitmap(
            D2D_SIZE_U {
                width: w,
                height: h,
            },
            Some(bgra.as_ptr().cast()),
            w * 4,
            &props,
        )
        .ok()?
    };
    Some((bmp, w, h))
}

fn decode_png_bitmap(dc: &ID2D1DeviceContext, data_url: &str) -> Option<ID2D1Bitmap1> {
    let encoded = data_url
        .strip_prefix("data:image/png;base64,")
        .or_else(|| data_url.split_once("base64,").map(|(_, b)| b))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    decode_image_bitmap(dc, &bytes).map(|(bmp, _, _)| bmp)
}

/// Аппаратная поверхность DirectComposition + DXGI SwapChain + Direct2D target для одного HWND.
pub struct Surface {
    swap_chain: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    bitmap: ID2D1Bitmap1,
    width_px: u32,
    height_px: u32,
    scale: f32,
}

impl Surface {
    pub fn new(
        gpu: &GpuContext,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> windows::core::Result<Self> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        let scale = scale.max(0.5);
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width_px,
                Height: height_px,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: FALSE,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap_chain = gpu
                .dxgi_factory
                .CreateSwapChainForComposition(&gpu.d3d, &desc, None)?;
            let target = gpu.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = gpu.dcomp.CreateVisual()?;
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            gpu.dcomp.Commit()?;
            let bitmap = create_target_bitmap(&gpu.dc, &swap_chain, scale)?;
            Ok(Self {
                swap_chain,
                _target: target,
                _visual: visual,
                bitmap,
                width_px,
                height_px,
                scale,
            })
        }
    }

    pub fn resize(
        &mut self,
        gpu: &GpuContext,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> windows::core::Result<()> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        let scale = scale.max(0.5);
        if self.width_px == width_px && self.height_px == height_px {
            if (self.scale - scale).abs() > 0.001 {
                self.scale = scale;
                unsafe {
                    gpu.dc.SetTarget(None);
                }
                self.bitmap = create_target_bitmap(&gpu.dc, &self.swap_chain, scale)?;
            }
            return Ok(());
        }
        unsafe {
            gpu.dc.SetTarget(None);
            // Временно создаём новый битмап после сброса буферов — сначала освобождаем текущий.
            let dummy = create_dummy_bitmap(&gpu.dc)?;
            self.bitmap = dummy;
            self.swap_chain.ResizeBuffers(
                2,
                width_px,
                height_px,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                Default::default(),
            )?;
            self.bitmap = create_target_bitmap(&gpu.dc, &self.swap_chain, scale)?;
            gpu.dcomp.Commit()?;
        }
        self.width_px = width_px;
        self.height_px = height_px;
        self.scale = scale;
        Ok(())
    }

    /// Сжимает скрытый SwapChain до 1×1 px, мгновенно освобождая десятки МБ видеопамяти/RAM.
    pub fn shrink_idle(&mut self, gpu: &GpuContext) {
        if self.width_px <= 1 && self.height_px <= 1 {
            return;
        }
        let _ = self.resize(gpu, 1, 1, self.scale);
    }

    pub fn draw(
        &self,
        gpu: &GpuContext,
        paint: impl FnOnce(&GpuContext),
    ) -> windows::core::Result<()> {
        let dpi = 96.0 * self.scale;
        unsafe {
            gpu.dc.SetTarget(&self.bitmap);
            gpu.dc.SetDpi(dpi, dpi);
            gpu.dc.BeginDraw();
            gpu.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
        paint(gpu);
        unsafe {
            let end_res = gpu.dc.EndDraw(None, None);
            gpu.dc.SetTarget(None);
            end_res?;
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }
}

fn create_target_bitmap(
    dc: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    scale: f32,
) -> windows::core::Result<ID2D1Bitmap1> {
    unsafe {
        let surface: IDXGISurface = swap_chain.GetBuffer(0)?;
        let dpi = 96.0 * scale;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))
    }
}

fn create_dummy_bitmap(dc: &ID2D1DeviceContext) -> windows::core::Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    unsafe { dc.CreateBitmap(D2D_SIZE_U { width: 1, height: 1 }, None, 0, &props) }
}
