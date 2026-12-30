//! Общий GPU-ускоренный UI-движок для нативных всплывающих окон Lumen.
//!
//! Архитектура (в духе Smooth):
//! - Один выделенный поток (`runtime`), полностью независимый от главного цикла Tauri/WebView2.
//! - Direct3D11 + DXGI Premultiplied SwapChain + DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`).
//! - Direct2D для аппаратного векторного рендера и DirectWrite для чёткого текста на любом DPI.
//! - Синхронизация анимаций по `DwmFlush()` (честные 60/120/144/240 Гц монитора) и 0% CPU в покое.

pub mod gpu;
pub mod icons;
pub mod motion;
pub mod runtime;
pub mod text_input;
pub mod theme;

pub use theme::{Rect, Theme};
