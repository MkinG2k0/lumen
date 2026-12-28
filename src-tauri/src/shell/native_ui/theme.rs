use windows_numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub const fn hex_alpha(rgb: u32, a: f32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: (self.a * a).clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub const fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }

    pub fn inset(self, pad: f32) -> Self {
        Self {
            x: self.x + pad,
            y: self.y + pad,
            w: (self.w - pad * 2.0).max(0.0),
            h: (self.h - pad * 2.0).max(0.0),
        }
    }

    pub const fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

pub const fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Палитра темы Lumen (1:1 с `src/app/styles.css`).
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub panel: Color,
    pub surface: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    pub line: Color,
    pub signal: Color,
    pub warn: Color,
    pub mid: Color,
    pub meter: Color,
    pub meter_fill: Color,
    pub hover: Color,
    pub hover_strong: Color,
    #[allow(dead_code)]
    pub sheen: Color,
}

impl Theme {
    pub fn by_name(name: &str) -> Self {
        match name {
            "midnight" => Self {
                panel: Color::hex(0x0c1220),
                surface: Color::hex(0x131b2c),
                ink: Color::hex(0xe8eefc),
                muted: Color::hex(0x8f95a5),
                faint: Color::hex(0x646b7b),
                line: Color::hex(0x243049),
                signal: Color::hex(0xa8c0ff),
                warn: Color::hex(0xfb7185),
                mid: Color::hex(0xfbbf24),
                meter: Color::hex(0x243049),
                meter_fill: Color::hex(0xa8c0ff),
                hover: Color::rgba(168, 192, 255, 0.16),
                hover_strong: Color::rgba(168, 192, 255, 0.26),
                sheen: Color::rgba(232, 238, 252, 0.05),
            },
            "ember" => Self {
                panel: Color::hex(0x14100e),
                surface: Color::hex(0x1d1815),
                ink: Color::hex(0xf6efe8),
                muted: Color::hex(0x9b958f),
                faint: Color::hex(0x6f6a65),
                line: Color::hex(0x332b25),
                signal: Color::hex(0xe8c4a0),
                warn: Color::hex(0xf87171),
                mid: Color::hex(0xfbbf24),
                meter: Color::hex(0x332b25),
                meter_fill: Color::hex(0xe8c4a0),
                hover: Color::rgba(232, 196, 160, 0.16),
                hover_strong: Color::rgba(232, 196, 160, 0.26),
                sheen: Color::rgba(246, 239, 232, 0.05),
            },
            "moss" => Self {
                panel: Color::hex(0x0c120f),
                surface: Color::hex(0x141e19),
                ink: Color::hex(0xedf5ef),
                muted: Color::hex(0x8b9a90),
                faint: Color::hex(0x617066),
                line: Color::hex(0x23332a),
                signal: Color::hex(0x86d9a8),
                warn: Color::hex(0xf87171),
                mid: Color::hex(0xfbbf24),
                meter: Color::hex(0x23332a),
                meter_fill: Color::hex(0x86d9a8),
                hover: Color::rgba(134, 217, 168, 0.14),
                hover_strong: Color::rgba(134, 217, 168, 0.24),
                sheen: Color::rgba(237, 245, 239, 0.05),
            },
            "plum" => Self {
                panel: Color::hex(0x110e17),
                surface: Color::hex(0x1b1625),
                ink: Color::hex(0xf2eef9),
                muted: Color::hex(0x9790a6),
                faint: Color::hex(0x6c657b),
                line: Color::hex(0x2e263d),
                signal: Color::hex(0xc4b5fd),
                warn: Color::hex(0xfb7185),
                mid: Color::hex(0xfbbf24),
                meter: Color::hex(0x2e263d),
                meter_fill: Color::hex(0xc4b5fd),
                hover: Color::rgba(196, 181, 253, 0.15),
                hover_strong: Color::rgba(196, 181, 253, 0.25),
                sheen: Color::rgba(242, 238, 249, 0.05),
            },
            "chalk" => Self {
                panel: Color::hex(0xf4f4f5),
                surface: Color::hex(0xeaeaec),
                ink: Color::hex(0x18181b),
                muted: Color::hex(0x68686a),
                faint: Color::hex(0x8c8c8e),
                line: Color::hex(0xd4d4d8),
                signal: Color::hex(0x3f4a3c),
                warn: Color::hex(0xdc2626),
                mid: Color::hex(0xca8a04),
                meter: Color::hex(0xd4d4d8),
                meter_fill: Color::hex(0x3f4a3c),
                hover: Color::rgba(63, 74, 60, 0.12),
                hover_strong: Color::rgba(63, 74, 60, 0.20),
                sheen: Color::rgba(24, 24, 27, 0.04),
            },
            "liquid-glass" => Self {
                panel: Color::rgba(16, 22, 34, 0.86),
                surface: Color::rgba(255, 255, 255, 0.08),
                ink: Color::hex(0xf6f9ff),
                muted: Color::rgba(235, 244, 255, 0.72),
                faint: Color::rgba(220, 232, 248, 0.50),
                line: Color::rgba(255, 255, 255, 0.18),
                signal: Color::hex(0x7dd3fc),
                warn: Color::hex(0xff6961),
                mid: Color::hex(0xffd60a),
                meter: Color::rgba(255, 255, 255, 0.14),
                meter_fill: Color::hex(0x7dd3fc),
                hover: Color::rgba(255, 255, 255, 0.12),
                hover_strong: Color::rgba(255, 255, 255, 0.20),
                sheen: Color::rgba(255, 255, 255, 0.12),
            },
            "apple-widgets" => Self {
                panel: Color::hex(0x000000),
                surface: Color::hex(0x0c0c0f),
                ink: Color::hex(0xf5f5f7),
                muted: Color::hex(0x8e8e93),
                faint: Color::hex(0x636366),
                line: Color::rgba(255, 255, 255, 0.09),
                signal: Color::hex(0x30d158),
                warn: Color::hex(0xff453a),
                mid: Color::hex(0xff9f0a),
                meter: Color::rgba(255, 255, 255, 0.10),
                meter_fill: Color::hex(0x30d158),
                hover: Color::rgba(255, 255, 255, 0.09),
                hover_strong: Color::rgba(255, 255, 255, 0.16),
                sheen: Color::rgba(255, 255, 255, 0.04),
            },
            "amoled" => Self {
                panel: Color::hex(0x000000),
                surface: Color::hex(0x0f0f11),
                ink: Color::hex(0xffffff),
                muted: Color::hex(0xa1a1aa),
                faint: Color::hex(0x6b6b73),
                line: Color::hex(0x1c1c1f),
                signal: Color::hex(0xffffff),
                warn: Color::hex(0xff453a),
                mid: Color::hex(0xff9f0a),
                meter: Color::hex(0x1c1c1f),
                meter_fill: Color::hex(0xffffff),
                hover: Color::rgba(255, 255, 255, 0.10),
                hover_strong: Color::rgba(255, 255, 255, 0.18),
                sheen: Color::rgba(255, 255, 255, 0.04),
            },
            "windows" => Self {
                panel: Color::hex(0x202020),
                surface: Color::hex(0x2b2b2b),
                ink: Color::hex(0xffffff),
                muted: Color::rgba(255, 255, 255, 0.78),
                faint: Color::rgba(255, 255, 255, 0.60),
                line: Color::rgba(255, 255, 255, 0.06),
                signal: Color::hex(0x60cdff),
                warn: Color::hex(0xff99a4),
                mid: Color::hex(0xfce100),
                meter: Color::rgba(255, 255, 255, 0.14),
                meter_fill: Color::hex(0x60cdff),
                hover: Color::rgba(255, 255, 255, 0.06),
                hover_strong: Color::rgba(255, 255, 255, 0.09),
                sheen: Color::TRANSPARENT,
            },
            _ => Self {
                // graphite (default)
                panel: Color::hex(0x0d0d0f),
                surface: Color::hex(0x17171a),
                ink: Color::hex(0xf4f4f5),
                muted: Color::hex(0x9a9aa0),
                faint: Color::hex(0x6c6c72),
                line: Color::hex(0x27272c),
                signal: Color::hex(0xffffff),
                warn: Color::hex(0xf87171),
                mid: Color::hex(0xfbbf24),
                meter: Color::hex(0x27272c),
                meter_fill: Color::hex(0xffffff),
                hover: Color::rgba(255, 255, 255, 0.11),
                hover_strong: Color::rgba(255, 255, 255, 0.19),
                sheen: Color::rgba(255, 255, 255, 0.05),
            },
        }
    }
}

/// Палитра панели задач, флайаутов и меню «Пуск», совпадающая с `deriveDockThemeVars`.
#[derive(Clone, Copy, Debug)]
pub struct DockPalette {
    pub bg: Color,
    pub card_bg: Color,
    pub surface: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub border: Color,
    pub sep: Color,
    pub hover: Color,
    pub hover_strong: Color,
    pub danger: Color,
    pub warn: Color,
    pub ok: Color,
    #[allow(dead_code)]
    pub light: bool,
}

impl DockPalette {
    pub fn from_dock(dock: &crate::core::models::DockPrefs) -> Self {
        let (bg_hex, ink_hex, surface_hex, accent_hex) = if let Some(custom) = &dock.custom_theme {
            (
                parse_hex(&custom.bg).unwrap_or(Color::hex(0x202020)),
                parse_hex(&custom.ink).unwrap_or(Color::hex(0xf3f3f3)),
                parse_hex(&custom.surface).unwrap_or(Color::hex(0x323232)),
                parse_hex(&custom.accent).unwrap_or(Color::hex(0x7aa2f7)),
            )
        } else {
            match dock.theme.as_str() {
                "glass" => (
                    Color::hex(0x141716),
                    Color::hex(0xf3f4f4),
                    Color::hex(0x232827),
                    Color::hex(0xd5ddd0),
                ),
                "windows-light" => (
                    Color::hex(0xf3f3f3),
                    Color::hex(0x1a1a1a),
                    Color::hex(0xe2e2e2),
                    Color::hex(0x0067c0),
                ),
                "lumen" => (
                    Color::hex(0x101012),
                    Color::hex(0xf4f4f5),
                    Color::hex(0x242428),
                    Color::hex(0xd5ddd0),
                ),
                "midnight" => (
                    Color::hex(0x0f172a),
                    Color::hex(0xe8eefc),
                    Color::hex(0x1e293b),
                    Color::hex(0x7aa2f7),
                ),
                "amoled" => (
                    Color::hex(0x000000),
                    Color::hex(0xffffff),
                    Color::hex(0x121212),
                    Color::hex(0xffffff),
                ),
                _ => (
                    Color::hex(0x202020),
                    Color::hex(0xf3f3f3),
                    Color::hex(0x323232),
                    Color::hex(0x60cdff),
                ),
            }
        };

        let lum = 0.2126 * bg_hex.r + 0.7152 * bg_hex.g + 0.0722 * bg_hex.b;
        let light = lum > 0.55;
        let opacity = (dock.opacity as f32 / 100.0).clamp(0.72, 0.99);
        let accent_lum = 0.2126 * accent_hex.r + 0.7152 * accent_hex.g + 0.0722 * accent_hex.b;
        let accent_ink = if accent_lum > 0.58 {
            Color::hex(0x101012)
        } else {
            Color::hex(0xffffff)
        };

        Self {
            bg: bg_hex.with_alpha(opacity),
            card_bg: bg_hex.with_alpha(opacity.max(0.93)),
            surface: surface_hex.with_alpha(if light { 0.85 } else { 0.78 }),
            ink: ink_hex,
            muted: ink_hex.with_alpha(if light { 0.65 } else { 0.68 }),
            faint: ink_hex.with_alpha(if light { 0.45 } else { 0.44 }),
            accent: accent_hex,
            accent_ink,
            border: if light {
                Color::rgba(0, 0, 0, 0.12)
            } else {
                Color::rgba(255, 255, 255, 0.11)
            },
            sep: if light {
                Color::rgba(0, 0, 0, 0.09)
            } else {
                Color::rgba(255, 255, 255, 0.09)
            },
            hover: if light {
                Color::rgba(0, 0, 0, 0.07)
            } else {
                Color::rgba(255, 255, 255, 0.08)
            },
            hover_strong: if light {
                Color::rgba(0, 0, 0, 0.13)
            } else {
                Color::rgba(255, 255, 255, 0.14)
            },
            danger: Color::hex(0xf87171),
            warn: Color::hex(0xfbbf24),
            ok: Color::hex(0x34d399),
            light,
        }
    }
}

pub fn parse_hex(raw: &str) -> Option<Color> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() == 6 {
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Color::hex(v))
    } else if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
        Some(Color::rgb(r, g, b))
    } else {
        None
    }
}
