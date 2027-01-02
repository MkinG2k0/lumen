//! Захват 2-го (или виртуального) монитора Windows для потоковой передачи
//! на экран телефона по MJPEG, детекция окон на мониторе (для авто-переключения
//! Виджеты ↔ Экран), отслеживание курсора у правого края и установка
//! официального подписанного Virtual Display Driver в 1 клик.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::core::state::guard;

use super::PhonePanelState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelMonitorInfo {
    pub id: String,
    pub name: String,
    pub friendly_name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub is_primary: bool,
    pub is_virtual: bool,
    pub scale_percent: u32,
    pub supported_scales: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelScreenTelemetry {
    pub available: bool,
    pub has_secondary: bool,
    pub vdd_installed: bool,
    pub monitor_id: String,
    pub monitor_name: String,
    pub width: i32,
    pub height: i32,
    pub is_primary: bool,
    pub is_virtual: bool,
    pub scale_percent: u32,
    pub supported_scales: Vec<u32>,
    pub has_window: bool,
    pub window_title: String,
    pub cursor_on_monitor: bool,
    pub cursor_on_right_edge: bool,
    pub auto_switch: bool,
    pub default_fps: u8,
    pub default_quality: u8,
    pub default_max_width: u16,
    pub h264_available: bool,
    pub h264_encoder: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelMonitorsSnapshot {
    pub monitors: Vec<PanelMonitorInfo>,
    pub vdd_installed: bool,
    pub effective_monitor_id: Option<String>,
    pub effective_monitor_name: Option<String>,
    pub has_secondary: bool,
    pub h264_available: bool,
    pub h264_encoder: String,
}

#[derive(Clone, Debug)]
struct FfmpegH264Caps {
    exe: PathBuf,
    encoder: String, // "h264_nvenc" | "h264_amf" | "h264_qsv" | "libx264"
    label: String,   // "NVENC" | "AMF" | "QSV" | "x264"
}

static FFMPEG_CAPS: OnceLock<Option<FfmpegH264Caps>> = OnceLock::new();

#[cfg(windows)]
fn detect_ffmpeg_h264() -> Option<&'static FfmpegH264Caps> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    FFMPEG_CAPS
        .get_or_init(|| {
            let mut candidates: Vec<PathBuf> = vec![PathBuf::from("ffmpeg")];
            if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
                let winget_links = PathBuf::from(&local_app)
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join("ffmpeg.exe");
                candidates.push(winget_links);
            }
            for exe in candidates {
                let Ok(out) = Command::new(&exe)
                    .args(["-hide_banner", "-encoders"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .output()
                else {
                    continue;
                };
                if !out.status.success() {
                    continue;
                }
                let text = String::from_utf8_lossy(&out.stdout);
                // Проверяем наличие NVIDIA GPU перед выбором h264_nvenc (быстрый probe кодирования 1 кадра)
                let probe_ok = |enc: &str| -> bool {
                    Command::new(&exe)
                        .args([
                            "-hide_banner",
                            "-loglevel",
                            "error",
                            "-f",
                            "lavfi",
                            "-i",
                            "color=c=black:s=256x144:d=0.05:r=20",
                            "-c:v",
                            enc,
                            "-pix_fmt",
                            "yuv420p",
                            "-f",
                            "null",
                            "-",
                        ])
                        .creation_flags(CREATE_NO_WINDOW)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                };
                if text.contains("h264_nvenc") && probe_ok("h264_nvenc") {
                    return Some(FfmpegH264Caps {
                        exe,
                        encoder: "h264_nvenc".into(),
                        label: "NVENC".into(),
                    });
                }
                if text.contains("h264_amf") && probe_ok("h264_amf") {
                    return Some(FfmpegH264Caps {
                        exe,
                        encoder: "h264_amf".into(),
                        label: "AMF".into(),
                    });
                }
                if text.contains("h264_qsv") && probe_ok("h264_qsv") {
                    return Some(FfmpegH264Caps {
                        exe,
                        encoder: "h264_qsv".into(),
                        label: "QSV".into(),
                    });
                }
                if text.contains("libx264") {
                    return Some(FfmpegH264Caps {
                        exe,
                        encoder: "libx264".into(),
                        label: "x264".into(),
                    });
                }
            }
            None
        })
        .as_ref()
}

#[cfg(not(windows))]
fn detect_ffmpeg_h264() -> Option<&'static FfmpegH264Caps> {
    None
}

fn is_virtual_adapter_label(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "virtual display",
        "mttvdd",
        "iddsample",
        "indirect display",
        "parsec virtual",
        "sudomaker",
        "usbmmidd",
        "spacedesk",
        "amyuni",
        "lumen virtual",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

#[cfg(windows)]
pub fn list_monitors() -> Vec<PanelMonitorInfo> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR,
        MONITORINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        let out = &mut *(data.0 as *mut Vec<PanelMonitorInfo>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut _ as *mut _).as_bool() {
            let end = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let dev_name = String::from_utf16_lossy(&mi.szDevice[..end]);
            let rc = mi.monitorInfo.rcMonitor;
            let width = (rc.right - rc.left).max(0);
            let height = (rc.bottom - rc.top).max(0);
            let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

            let mut dd = DISPLAY_DEVICEW::default();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let mut friendly = String::new();
            let mut is_virtual = false;

            // Сначала проверяем имя видеоадаптера (например, "Virtual Display Driver")
            let mut adapter_dd = DISPLAY_DEVICEW::default();
            adapter_dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let mut idx = 0u32;
            while EnumDisplayDevicesW(None, idx, &mut adapter_dd, 0).as_bool() {
                let a_end = adapter_dd
                    .DeviceName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(adapter_dd.DeviceName.len());
                let a_name = String::from_utf16_lossy(&adapter_dd.DeviceName[..a_end]);
                if a_name.eq_ignore_ascii_case(&dev_name) {
                    let s_end = adapter_dd
                        .DeviceString
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(adapter_dd.DeviceString.len());
                    let adapter_str = String::from_utf16_lossy(&adapter_dd.DeviceString[..s_end]);
                    if is_virtual_adapter_label(&adapter_str) {
                        is_virtual = true;
                        friendly = adapter_str;
                    }
                    break;
                }
                idx += 1;
            }

            if EnumDisplayDevicesW(
                windows::core::PCWSTR(mi.szDevice.as_ptr()),
                0,
                &mut dd,
                0,
            )
            .as_bool()
            {
                let f_end = dd
                    .DeviceString
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(dd.DeviceString.len());
                let mon_str = String::from_utf16_lossy(&dd.DeviceString[..f_end]);
                if is_virtual_adapter_label(&mon_str) {
                    is_virtual = true;
                }
                if friendly.is_empty() && !mon_str.trim().is_empty() {
                    friendly = mon_str;
                }
            }

            let short_num = out.len() + 1;
            if friendly.is_empty() || friendly.eq_ignore_ascii_case("Generic PnP Monitor") {
                friendly = if is_virtual {
                    format!("Виртуальный экран #{short_num}")
                } else if is_primary {
                    format!("Основной экран #{short_num}")
                } else {
                    format!("Экран #{short_num}")
                };
            }

            out.push(PanelMonitorInfo {
                id: dev_name.clone(),
                name: dev_name,
                friendly_name: friendly,
                x: rc.left,
                y: rc.top,
                width,
                height,
                is_primary,
                is_virtual,
                scale_percent: 100,
                supported_scales: vec![100, 125, 150, 175, 200],
            });
        }
        true.into()
    }

    let mut list: Vec<PanelMonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut list as *mut Vec<PanelMonitorInfo> as isize),
        );
    }
    for mon in &mut list {
        if let Some((cur, supported)) = query_monitor_dpi_scale(&mon.id) {
            mon.scale_percent = cur;
            mon.supported_scales = supported;
        }
    }
    list.sort_by_key(|m| (m.is_primary, !m.is_virtual, m.x, m.y));
    list
}

const DPI_SCALE_VALS: &[u32] = &[
    100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500,
];

#[cfg(windows)]
fn query_display_config_source(
    monitor_id: &str,
) -> Option<(windows::Win32::Foundation::LUID, u32)> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_MODE_INFO,
        DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
    };

    unsafe {
        let mut num_paths = 0u32;
        let mut num_modes = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut num_paths, &mut num_modes)
            .0
            != 0
        {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); num_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); num_modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut num_paths,
            paths.as_mut_ptr(),
            &mut num_modes,
            modes.as_mut_ptr(),
            None,
        )
        .0
            != 0
        {
            return None;
        }
        paths.truncate(num_paths as usize);

        for p in &paths {
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            src_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            src_name.header.size =
                std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            src_name.header.adapterId = p.sourceInfo.adapterId;
            src_name.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut src_name.header) == 0 {
                let end = src_name
                    .viewGdiDeviceName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(src_name.viewGdiDeviceName.len());
                let gdi_name = String::from_utf16_lossy(&src_name.viewGdiDeviceName[..end]);
                if gdi_name.eq_ignore_ascii_case(monitor_id) {
                    return Some((p.sourceInfo.adapterId, p.sourceInfo.id));
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn query_monitor_dpi_scale(monitor_id: &str) -> Option<(u32, Vec<u32>)> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_DEVICE_INFO_TYPE,
    };

    #[repr(C)]
    struct GetDpiScale {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        min_scale_rel: i32,
        cur_scale_rel: i32,
        max_scale_rel: i32,
    }

    let (adapter_id, source_id) = query_display_config_source(monitor_id)?;
    unsafe {
        let mut req = GetDpiScale {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(-3),
                size: std::mem::size_of::<GetDpiScale>() as u32,
                adapterId: adapter_id,
                id: source_id,
            },
            min_scale_rel: 0,
            cur_scale_rel: 0,
            max_scale_rel: 0,
        };
        if DisplayConfigGetDeviceInfo(&mut req.header) != 0 {
            return None;
        }
        let rec_idx = (-req.min_scale_rel).max(0);
        let win_max_idx = (rec_idx + req.max_scale_rel)
            .clamp(0, (DPI_SCALE_VALS.len() - 1) as i32) as usize;
        // Разрешаем выбирать до 250% даже если стандартный ползунок Windows для 1080p ограничен 175%
        let ui_max_idx = win_max_idx.max(6).min(DPI_SCALE_VALS.len() - 1);
        let cur_idx = (rec_idx + req.cur_scale_rel)
            .clamp(0, (DPI_SCALE_VALS.len() - 1) as i32) as usize;
        let cur = DPI_SCALE_VALS[cur_idx];
        let supported: Vec<u32> = DPI_SCALE_VALS[..=ui_max_idx]
            .iter()
            .copied()
            .filter(|&v| v <= 300)
            .collect();
        Some((cur, supported))
    }
}

#[cfg(windows)]
pub fn set_monitor_dpi_scale(monitor_id: &str, target_percent: u32) -> Result<u32, String> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
    };

    #[repr(C)]
    struct GetDpiScale {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        min_scale_rel: i32,
        cur_scale_rel: i32,
        max_scale_rel: i32,
    }

    #[repr(C)]
    struct SetDpiScale {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        scale_rel: i32,
    }

    let (adapter_id, source_id) = query_display_config_source(monitor_id)
        .ok_or_else(|| format!("Не удалось найти монитор {monitor_id} в DisplayConfig"))?;

    unsafe {
        let mut get_req = GetDpiScale {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(-3),
                size: std::mem::size_of::<GetDpiScale>() as u32,
                adapterId: adapter_id,
                id: source_id,
            },
            min_scale_rel: 0,
            cur_scale_rel: 0,
            max_scale_rel: 0,
        };
        let get_rc = DisplayConfigGetDeviceInfo(&mut get_req.header);
        if get_rc != 0 {
            return Err(format!("DisplayConfigGetDeviceInfo вернул код {get_rc}"));
        }

        let rec_idx = (-get_req.min_scale_rel).max(0);
        let win_max_idx = (rec_idx + get_req.max_scale_rel)
            .clamp(0, (DPI_SCALE_VALS.len() - 1) as i32) as usize;
        let extended_max_idx = win_max_idx.max(6).min(DPI_SCALE_VALS.len() - 1);
        let allowed = &DPI_SCALE_VALS[..=extended_max_idx];
        let (target_idx, &desired_val) = allowed
            .iter()
            .enumerate()
            .min_by_key(|(_, &v)| v.abs_diff(target_percent))
            .ok_or_else(|| "Нет доступных масштабов".to_string())?;

        let try_apply = |idx: usize| -> i32 {
            let rel = (idx as i32) - rec_idx;
            let mut set_req = SetDpiScale {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(-4),
                    size: std::mem::size_of::<SetDpiScale>() as u32,
                    adapterId: adapter_id,
                    id: source_id,
                },
                scale_rel: rel,
            };
            DisplayConfigSetDeviceInfo(&mut set_req.header)
        };

        let rc = try_apply(target_idx);
        if rc != 0 && target_idx > win_max_idx {
            let fallback_rc = try_apply(win_max_idx);
            if fallback_rc != 0 {
                return Err(format!(
                    "Не удалось применить масштаб {desired_val}% (код {rc})"
                ));
            }
            return Ok(DPI_SCALE_VALS[win_max_idx]);
        }
        if rc != 0 {
            return Err(format!(
                "Не удалось применить масштаб {desired_val}% (код {rc})"
            ));
        }
        // Перечитываем реальный применённый масштаб Windows
        if let Some((actual, _)) = query_monitor_dpi_scale(monitor_id) {
            return Ok(actual);
        }
        Ok(desired_val)
    }
}

#[cfg(not(windows))]
pub fn set_monitor_dpi_scale(_monitor_id: &str, _target_percent: u32) -> Result<u32, String> {
    Err("Масштабирование монитора доступно только на Windows".into())
}

#[cfg(not(windows))]
pub fn list_monitors() -> Vec<PanelMonitorInfo> {
    Vec::new()
}

pub fn pick_target_monitor(
    monitors: &[PanelMonitorInfo],
    preferred_id: &str,
) -> Option<PanelMonitorInfo> {
    let pref = preferred_id.trim();
    if !pref.is_empty() && pref != "auto" {
        if let Some(found) = monitors.iter().find(|m| m.id.eq_ignore_ascii_case(pref)) {
            return Some(found.clone());
        }
    }
    // Авто-выбор: 1) виртуальный не-основной, 2) любой не-основной (2-й монитор),
    // 3) любой виртуальный, 4) основной (если подключён всего 1 монитор)
    monitors
        .iter()
        .find(|m| m.is_virtual && !m.is_primary)
        .or_else(|| monitors.iter().find(|m| !m.is_primary))
        .or_else(|| monitors.iter().find(|m| m.is_virtual))
        .or_else(|| monitors.first())
        .cloned()
}

#[cfg(windows)]
fn detect_vdd_installed(monitors: &[PanelMonitorInfo]) -> bool {
    if monitors.iter().any(|m| m.is_virtual) {
        return true;
    }
    if Path::new(r"C:\VirtualDisplayDriver").exists()
        || Path::new(r"C:\IddSampleDriver").exists()
    {
        return true;
    }
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    unsafe {
        let mut dd = DISPLAY_DEVICEW::default();
        dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        let mut idx = 0u32;
        while EnumDisplayDevicesW(None, idx, &mut dd, 0).as_bool() {
            let s_end = dd
                .DeviceString
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(dd.DeviceString.len());
            let s = String::from_utf16_lossy(&dd.DeviceString[..s_end]);
            if is_virtual_adapter_label(&s) {
                return true;
            }
            idx += 1;
        }
    }
    false
}

#[cfg(not(windows))]
fn detect_vdd_installed(_monitors: &[PanelMonitorInfo]) -> bool {
    false
}

pub fn build_monitors_snapshot(preferred_id: &str) -> PanelMonitorsSnapshot {
    let monitors = list_monitors();
    let vdd_installed = detect_vdd_installed(&monitors);
    let has_secondary = monitors.iter().any(|m| !m.is_primary);
    let eff = pick_target_monitor(&monitors, preferred_id);
    let h264 = detect_ffmpeg_h264();
    PanelMonitorsSnapshot {
        effective_monitor_id: eff.as_ref().map(|m| m.id.clone()),
        effective_monitor_name: eff.as_ref().map(|m| m.friendly_name.clone()),
        monitors,
        vdd_installed,
        has_secondary,
        h264_available: h264.is_some(),
        h264_encoder: h264.map(|c| c.label.clone()).unwrap_or_default(),
    }
}

#[cfg(windows)]
fn inspect_monitor_activity(mon: &PanelMonitorInfo) -> (bool, String, bool, bool) {
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetCursorPos, GetShellWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
        IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    let mut cursor_on_mon = false;
    let mut cursor_right_edge = false;
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            if pt.x >= mon.x
                && pt.x < mon.x + mon.width
                && pt.y >= mon.y
                && pt.y < mon.y + mon.height
            {
                cursor_on_mon = true;
                if pt.x >= mon.x + mon.width - 28 {
                    cursor_right_edge = true;
                }
            }
        }
    }

    // Детекцию перетащенного окна делаем осмысленной только на не-основном (2-м) мониторе,
    // чтобы авто-переключение не срабатывало от окон на главном экране.
    if mon.is_primary {
        return (false, String::new(), cursor_on_mon, cursor_right_edge);
    }

    struct SearchCtx {
        mon_x: i32,
        mon_y: i32,
        mon_w: i32,
        mon_h: i32,
        shell: HWND,
        found_title: Option<String>,
    }

    unsafe extern "system" fn win_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let ctx = &mut *(lparam.0 as *mut SearchCtx);
        if ctx.found_title.is_some() {
            return false.into();
        }
        if hwnd == ctx.shell || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return true.into();
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return true.into();
        }
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return true.into();
        }
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return true.into();
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 140 || h < 90 {
            return true.into();
        }
        // Вычисляем пересечение окна с целевым 2-м монитором
        let ix1 = rc.left.max(ctx.mon_x);
        let iy1 = rc.top.max(ctx.mon_y);
        let ix2 = rc.right.min(ctx.mon_x + ctx.mon_w);
        let iy2 = rc.bottom.min(ctx.mon_y + ctx.mon_h);
        if ix2 <= ix1 || iy2 <= iy1 {
            return true.into();
        }
        let inter_area = (ix2 - ix1) as i64 * (iy2 - iy1) as i64;
        let win_area = (w as i64 * h as i64).max(1);
        if inter_area * 100 < win_area * 30 {
            return true.into();
        }

        let mut buf = [0u16; 160];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return true.into();
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
        if title.is_empty()
            || title.eq_ignore_ascii_case("Program Manager")
            || title.eq_ignore_ascii_case("Windows Input Experience")
            || title.eq_ignore_ascii_case("LumenPowerWatch")
            || title.eq_ignore_ascii_case("Lumen")
        {
            return true.into();
        }

        ctx.found_title = Some(title);
        false.into()
    }

    let mut ctx = SearchCtx {
        mon_x: mon.x,
        mon_y: mon.y,
        mon_w: mon.width,
        mon_h: mon.height,
        shell: unsafe { GetShellWindow() },
        found_title: None,
    };
    unsafe {
        let _ = EnumWindows(Some(win_proc), LPARAM(&mut ctx as *mut SearchCtx as isize));
    }

    match ctx.found_title {
        Some(title) => (true, title, cursor_on_mon, cursor_right_edge),
        None => (false, String::new(), cursor_on_mon, cursor_right_edge),
    }
}

#[cfg(not(windows))]
fn inspect_monitor_activity(_mon: &PanelMonitorInfo) -> (bool, String, bool, bool) {
    (false, String::new(), false, false)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelCursorEvent {
    pub on: bool,
    pub x: f32,
    pub y: f32,
    pub edge: bool,
    pub down: bool,
}

#[cfg(windows)]
pub fn sample_cursor_on_target(app: &AppHandle) -> PanelCursorEvent {
    use std::sync::Mutex;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    static CACHED_MON: Mutex<Option<(Instant, String, Option<PanelMonitorInfo>)>> =
        Mutex::new(None);

    let pref_id = app
        .try_state::<PhonePanelState>()
        .map(|s| guard(&s.config).screen_monitor_id.clone())
        .unwrap_or_default();

    let mon = {
        let mut slot = guard(&CACHED_MON);
        let fresh = slot
            .as_ref()
            .is_some_and(|(ts, pid, _)| ts.elapsed() < Duration::from_secs(2) && *pid == pref_id);
        if !fresh {
            let mons = list_monitors();
            let picked = pick_target_monitor(&mons, &pref_id);
            *slot = Some((Instant::now(), pref_id, picked));
        }
        slot.as_ref().and_then(|(_, _, m)| m.clone())
    };

    let Some(mon) = mon else {
        return PanelCursorEvent {
            on: false,
            x: 0.0,
            y: 0.0,
            edge: false,
            down: false,
        };
    };
    if mon.width <= 0 || mon.height <= 0 {
        return PanelCursorEvent {
            on: false,
            x: 0.0,
            y: 0.0,
            edge: false,
            down: false,
        };
    }

    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return PanelCursorEvent {
            on: false,
            x: 0.0,
            y: 0.0,
            edge: false,
            down: false,
        };
    }

    let on = pt.x >= mon.x
        && pt.x < mon.x + mon.width
        && pt.y >= mon.y
        && pt.y < mon.y + mon.height;
    if !on {
        return PanelCursorEvent {
            on: false,
            x: 0.0,
            y: 0.0,
            edge: false,
            down: false,
        };
    }

    let nx = ((pt.x - mon.x) as f32 / mon.width as f32).clamp(0.0, 1.0);
    let ny = ((pt.y - mon.y) as f32 / mon.height as f32).clamp(0.0, 1.0);
    let edge = pt.x >= mon.x + mon.width - 28;
    let down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };

    PanelCursorEvent {
        on: true,
        x: (nx * 1000.0).round() / 1000.0,
        y: (ny * 1000.0).round() / 1000.0,
        edge,
        down,
    }
}

#[cfg(not(windows))]
pub fn sample_cursor_on_target(_app: &AppHandle) -> PanelCursorEvent {
    PanelCursorEvent {
        on: false,
        x: 0.0,
        y: 0.0,
        edge: false,
        down: false,
    }
}

pub fn collect_screen_telemetry(app: &AppHandle) -> PanelScreenTelemetry {
    let (pref_id, auto_switch, fps, quality, max_width) = app
        .try_state::<PhonePanelState>()
        .map(|s| {
            let cfg = guard(&s.config);
            (
                cfg.screen_monitor_id.clone(),
                cfg.screen_auto_switch,
                cfg.screen_fps,
                cfg.screen_quality,
                cfg.screen_max_width,
            )
        })
        .unwrap_or_else(|| (String::new(), true, 30, 58, 960));

    let monitors = list_monitors();
    let vdd_installed = detect_vdd_installed(&monitors);
    let has_secondary = monitors.iter().any(|m| !m.is_primary);
    let h264 = detect_ffmpeg_h264();
    let Some(target) = pick_target_monitor(&monitors, &pref_id) else {
        return PanelScreenTelemetry {
            vdd_installed,
            has_secondary,
            auto_switch,
            default_fps: fps,
            default_quality: quality,
            default_max_width: max_width,
            h264_available: h264.is_some(),
            h264_encoder: h264.map(|c| c.label.clone()).unwrap_or_default(),
            ..PanelScreenTelemetry::default()
        };
    };

    let (has_window, window_title, cursor_on_monitor, cursor_on_right_edge) =
        inspect_monitor_activity(&target);

    PanelScreenTelemetry {
        available: true,
        has_secondary,
        vdd_installed,
        monitor_id: target.id,
        monitor_name: target.friendly_name,
        width: target.width,
        height: target.height,
        is_primary: target.is_primary,
        is_virtual: target.is_virtual,
        scale_percent: target.scale_percent,
        supported_scales: target.supported_scales,
        has_window,
        window_title,
        cursor_on_monitor,
        cursor_on_right_edge,
        auto_switch,
        default_fps: fps,
        default_quality: quality,
        default_max_width: max_width,
        h264_available: h264.is_some(),
        h264_encoder: h264.map(|c| c.label.clone()).unwrap_or_default(),
    }
}

#[cfg(windows)]
fn draw_cursor_overlay(rgb: &mut [u8], dst_w: usize, dst_h: usize, mon: &PanelMonitorInfo) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    if mon.width <= 0 || mon.height <= 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    if pt.x < mon.x
        || pt.x >= mon.x + mon.width
        || pt.y < mon.y
        || pt.y >= mon.y + mon.height
    {
        return;
    }
    let cx = (((pt.x - mon.x) as f32 / mon.width as f32) * dst_w as f32).round() as isize;
    let cy = (((pt.y - mon.y) as f32 / mon.height as f32) * dst_h as f32).round() as isize;

    // Компактная контрастная стрелка 12×16 (белая с чёрной обводкой)
    const ARROW: &[&str] = &[
        "B...........",
        "BB..........",
        "BWB.........",
        "BWWB........",
        "BWWWB.......",
        "BWWWWB......",
        "BWWWWWB.....",
        "BWWWWWWB....",
        "BWWWWWWWB...",
        "BWWWWWWWWB..",
        "BWWWWWBBBB..",
        "BWWBWWB.....",
        "BWB.BWWB....",
        "BB..BWWB....",
        "....BWWB....",
        ".....BB.....",
    ];

    for (dy, row) in ARROW.iter().enumerate() {
        let py = cy + dy as isize;
        if py < 0 || py >= dst_h as isize {
            continue;
        }
        for (dx, ch) in row.bytes().enumerate() {
            if ch == b'.' {
                continue;
            }
            let px = cx + dx as isize;
            if px < 0 || px >= dst_w as isize {
                continue;
            }
            let off = ((py as usize) * dst_w + (px as usize)) * 3;
            if off + 2 < rgb.len() {
                if ch == b'W' {
                    rgb[off] = 255;
                    rgb[off + 1] = 255;
                    rgb[off + 2] = 255;
                } else {
                    rgb[off] = 12;
                    rgb[off + 1] = 14;
                    rgb[off + 2] = 18;
                }
            }
        }
    }
}

#[cfg(windows)]
fn find_hmonitor_for_id(monitor_id: &str) -> Option<windows::Win32::Graphics::Gdi::HMONITOR> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };

    struct Ctx<'a> {
        target: &'a str,
        found: Option<HMONITOR>,
    }

    unsafe extern "system" fn proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        if ctx.found.is_some() {
            return false.into();
        }
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut _ as *mut _).as_bool() {
            let end = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let name = String::from_utf16_lossy(&mi.szDevice[..end]);
            if name.eq_ignore_ascii_case(ctx.target) {
                ctx.found = Some(hmon);
                return false.into();
            }
        }
        true.into()
    }

    let mut ctx = Ctx {
        target: monitor_id,
        found: None,
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        );
    }
    ctx.found
}

#[cfg(windows)]
struct WgcMonitorCapturer {
    monitor_id: String,
    device: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    context: windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    pool: windows::Graphics::Capture::Direct3D11CaptureFramePool,
    session: windows::Graphics::Capture::GraphicsCaptureSession,
    _item: windows::Graphics::Capture::GraphicsCaptureItem,
    _winrt_device: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice,
    pool_size: windows::Graphics::SizeInt32,
    staging: Option<(
        u32,
        u32,
        windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
        windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    )>,
}

#[cfg(windows)]
impl Drop for WgcMonitorCapturer {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(windows)]
impl WgcMonitorCapturer {
    fn open(monitor_id: &str) -> Result<Self, String> {
        use windows::core::{factory, Interface};
        use windows::Graphics::Capture::{
            Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
        };
        use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
        use windows::Graphics::DirectX::DirectXPixelFormat;
        use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
        };
        use windows::Win32::Graphics::Dxgi::IDXGIDevice;
        use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
        use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };

        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = RoInitialize(RO_INIT_MULTITHREADED);

            let hmon = find_hmonitor_for_id(monitor_id)
                .ok_or_else(|| format!("HMONITOR не найден для {monitor_id}"))?;

            let mut device = None;
            let mut context = None;
            let created = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .or_else(|_| {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            });
            created.map_err(|e| format!("WGC D3D11CreateDevice: {e}"))?;
            let device = device.ok_or("WGC D3D11Device отсутствует")?;
            let context = context.ok_or("WGC D3D11DeviceContext отсутствует")?;

            let dxgi_dev: IDXGIDevice = device
                .cast()
                .map_err(|e| format!("WGC cast IDXGIDevice: {e}"))?;
            let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_dev)
                .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice: {e}"))?;
            let winrt_device: IDirect3DDevice = inspectable
                .cast()
                .map_err(|e| format!("WGC cast IDirect3DDevice: {e}"))?;

            let interop: IGraphicsCaptureItemInterop =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .map_err(|e| format!("IGraphicsCaptureItemInterop: {e}"))?;
            let item: GraphicsCaptureItem = interop
                .CreateForMonitor(hmon)
                .map_err(|e| format!("CreateForMonitor: {e}"))?;
            let size = item.Size().map_err(|e| format!("item.Size: {e}"))?;
            if size.Width <= 0 || size.Height <= 0 {
                return Err("Нулевой размер монитора WGC".into());
            }

            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt_device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                size,
            )
            .map_err(|e| format!("CreateFreeThreaded: {e}"))?;
            let session: GraphicsCaptureSession = pool
                .CreateCaptureSession(&item)
                .map_err(|e| format!("CreateCaptureSession: {e}"))?;
            let _ = session.SetIsCursorCaptureEnabled(true);
            let _ = session.SetIsBorderRequired(false);
            session
                .StartCapture()
                .map_err(|e| format!("StartCapture: {e}"))?;

            Ok(Self {
                monitor_id: monitor_id.to_string(),
                device,
                context,
                pool,
                session,
                _item: item,
                _winrt_device: winrt_device,
                pool_size: size,
                staging: None,
            })
        }
    }

    fn capture_jpeg(
        &mut self,
        max_width: u16,
        quality: u8,
        rgb_buf: &mut Vec<u8>,
        jpeg_buf: &mut Vec<u8>,
    ) -> DxgiCaptureOutcome {
        use windows::core::Interface;
        use windows::Graphics::DirectX::DirectXPixelFormat;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;

        // Забираем самый свежий кадр из пула (отбрасывая более старые, чтобы не было лага)
        let mut latest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(prev) = latest.replace(frame) {
                let _ = prev.Close();
            }
        }
        let Some(frame) = latest else {
            return DxgiCaptureOutcome::Unchanged;
        };

        let content_size = frame.ContentSize().unwrap_or(self.pool_size);
        if content_size.Width > 0
            && content_size.Height > 0
            && (content_size.Width != self.pool_size.Width
                || content_size.Height != self.pool_size.Height)
        {
            if self
                .pool
                .Recreate(
                    &self._winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    2,
                    content_size,
                )
                .is_ok()
            {
                self.pool_size = content_size;
            }
        }

        let res = (|| -> DxgiCaptureOutcome {
            let Ok(surface) = frame.Surface() else {
                return DxgiCaptureOutcome::Unchanged;
            };
            let Ok(access) = surface.cast::<IDirect3DDxgiInterfaceAccess>() else {
                return DxgiCaptureOutcome::AccessLost;
            };
            let Ok(tex) = (unsafe { access.GetInterface::<ID3D11Texture2D>() }) else {
                return DxgiCaptureOutcome::AccessLost;
            };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut desc) };
            let src_w = desc.Width;
            let src_h = desc.Height;
            if src_w == 0 || src_h == 0 {
                return DxgiCaptureOutcome::Unchanged;
            }

            let need_new_staging = match &self.staging {
                Some((w, h, fmt, _)) => *w != src_w || *h != src_h || *fmt != desc.Format,
                None => true,
            };
            if need_new_staging {
                let mut st_desc = desc;
                st_desc.Usage = D3D11_USAGE_STAGING;
                st_desc.BindFlags = 0;
                st_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                st_desc.MiscFlags = 0;
                st_desc.MipLevels = 1;
                st_desc.ArraySize = 1;
                let mut st_tex = None;
                if unsafe { self.device.CreateTexture2D(&st_desc, None, Some(&mut st_tex)) }
                    .is_err()
                {
                    return DxgiCaptureOutcome::AccessLost;
                }
                let Some(st_tex) = st_tex else {
                    return DxgiCaptureOutcome::AccessLost;
                };
                self.staging = Some((src_w, src_h, desc.Format, st_tex));
            }

            let Some((_, _, _, ref staging)) = self.staging else {
                return DxgiCaptureOutcome::AccessLost;
            };
            unsafe { self.context.CopyResource(staging, &tex) };

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if unsafe {
                self.context
                    .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            }
            .is_err()
            {
                return DxgiCaptureOutcome::AccessLost;
            }

            let cap_w = (max_width as u32).clamp(320, 1920);
            let (dst_w, dst_h) = if src_w > cap_w {
                let h = ((src_h as u64 * cap_w as u64) / src_w as u64).max(2) as u32;
                (cap_w & !1, (h & !1).max(2))
            } else {
                (src_w, src_h)
            };

            let dst_w_u = dst_w as usize;
            let dst_h_u = dst_h as usize;
            rgb_buf.resize(dst_w_u * dst_h_u * 3, 0);

            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *const u8;
            unsafe {
                if dst_w == src_w && dst_h == src_h {
                    for y in 0..dst_h_u {
                        let row = std::slice::from_raw_parts(base.add(y * pitch), dst_w_u * 4);
                        let dst_row = &mut rgb_buf[y * dst_w_u * 3..(y + 1) * dst_w_u * 3];
                        for (src, dst) in row.chunks_exact(4).zip(dst_row.chunks_exact_mut(3)) {
                            dst[0] = src[2];
                            dst[1] = src[1];
                            dst[2] = src[0];
                        }
                    }
                } else {
                    let step_x = ((src_w as u64) << 16) / (dst_w as u64);
                    let step_y = ((src_h as u64) << 16) / (dst_h as u64);
                    let max_sx = (src_w - 1) as usize;
                    let max_sy = (src_h - 1) as usize;
                    let mut sy_fp = 0u64;
                    for y in 0..dst_h_u {
                        let sy = ((sy_fp >> 16) as usize).min(max_sy);
                        sy_fp += step_y;
                        let row = std::slice::from_raw_parts(
                            base.add(sy * pitch),
                            (src_w as usize) * 4,
                        );
                        let dst_row = &mut rgb_buf[y * dst_w_u * 3..(y + 1) * dst_w_u * 3];
                        let mut sx_fp = 0u64;
                        for x in 0..dst_w_u {
                            let sx = ((sx_fp >> 16) as usize).min(max_sx) * 4;
                            sx_fp += step_x;
                            let di = x * 3;
                            dst_row[di] = row[sx + 2];
                            dst_row[di + 1] = row[sx + 1];
                            dst_row[di + 2] = row[sx];
                        }
                    }
                }
                self.context.Unmap(staging, 0);
            }

            jpeg_buf.clear();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                jpeg_buf,
                quality.clamp(35, 92),
            );
            if enc
                .encode(rgb_buf, dst_w, dst_h, image::ExtendedColorType::Rgb8)
                .is_ok()
            {
                DxgiCaptureOutcome::Frame
            } else {
                DxgiCaptureOutcome::Unchanged
            }
        })();

        let _ = frame.Close();
        res
    }

    /// Быстрый захват кадра напрямую в BGRA заданного размера (для аппаратного H.264 NVENC/x264 без JPEG).
    fn capture_bgra_scaled(
        &mut self,
        dst_w: u32,
        dst_h: u32,
        bgra_out: &mut Vec<u8>,
    ) -> DxgiCaptureOutcome {
        use windows::core::Interface;
        use windows::Graphics::DirectX::DirectXPixelFormat;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;

        let mut latest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(prev) = latest.replace(frame) {
                let _ = prev.Close();
            }
        }
        let Some(frame) = latest else {
            return DxgiCaptureOutcome::Unchanged;
        };

        let content_size = frame.ContentSize().unwrap_or(self.pool_size);
        if content_size.Width > 0
            && content_size.Height > 0
            && (content_size.Width != self.pool_size.Width
                || content_size.Height != self.pool_size.Height)
        {
            if self
                .pool
                .Recreate(
                    &self._winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    2,
                    content_size,
                )
                .is_ok()
            {
                self.pool_size = content_size;
            }
        }

        let res = (|| -> DxgiCaptureOutcome {
            let Ok(surface) = frame.Surface() else {
                return DxgiCaptureOutcome::Unchanged;
            };
            let Ok(access) = surface.cast::<IDirect3DDxgiInterfaceAccess>() else {
                return DxgiCaptureOutcome::AccessLost;
            };
            let Ok(tex) = (unsafe { access.GetInterface::<ID3D11Texture2D>() }) else {
                return DxgiCaptureOutcome::AccessLost;
            };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut desc) };
            let src_w = desc.Width;
            let src_h = desc.Height;
            if src_w == 0 || src_h == 0 {
                return DxgiCaptureOutcome::Unchanged;
            }

            let need_new_staging = match &self.staging {
                Some((w, h, fmt, _)) => *w != src_w || *h != src_h || *fmt != desc.Format,
                None => true,
            };
            if need_new_staging {
                let mut st_desc = desc;
                st_desc.Usage = D3D11_USAGE_STAGING;
                st_desc.BindFlags = 0;
                st_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                st_desc.MiscFlags = 0;
                st_desc.MipLevels = 1;
                st_desc.ArraySize = 1;
                let mut st_tex = None;
                if unsafe { self.device.CreateTexture2D(&st_desc, None, Some(&mut st_tex)) }
                    .is_err()
                {
                    return DxgiCaptureOutcome::AccessLost;
                }
                let Some(st_tex) = st_tex else {
                    return DxgiCaptureOutcome::AccessLost;
                };
                self.staging = Some((src_w, src_h, desc.Format, st_tex));
            }

            let Some((_, _, _, ref staging)) = self.staging else {
                return DxgiCaptureOutcome::AccessLost;
            };
            unsafe { self.context.CopyResource(staging, &tex) };

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if unsafe {
                self.context
                    .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            }
            .is_err()
            {
                return DxgiCaptureOutcome::AccessLost;
            }

            let dst_w_u = dst_w as usize;
            let dst_h_u = dst_h as usize;
            bgra_out.resize(dst_w_u * dst_h_u * 4, 0);

            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *const u8;
            unsafe {
                if dst_w == src_w && dst_h == src_h {
                    let row_bytes = dst_w_u * 4;
                    for y in 0..dst_h_u {
                        let src_row = std::slice::from_raw_parts(base.add(y * pitch), row_bytes);
                        bgra_out[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src_row);
                    }
                } else {
                    let step_x = ((src_w as u64) << 16) / (dst_w as u64);
                    let step_y = ((src_h as u64) << 16) / (dst_h as u64);
                    let max_sx = (src_w - 1) as usize;
                    let max_sy = (src_h - 1) as usize;
                    let mut sy_fp = 0u64;
                    for y in 0..dst_h_u {
                        let sy = ((sy_fp >> 16) as usize).min(max_sy);
                        sy_fp += step_y;
                        let src_row = std::slice::from_raw_parts(
                            base.add(sy * pitch) as *const u32,
                            src_w as usize,
                        );
                        let dst_row = std::slice::from_raw_parts_mut(
                            bgra_out.as_mut_ptr().add(y * dst_w_u * 4) as *mut u32,
                            dst_w_u,
                        );
                        let mut sx_fp = 0u64;
                        for dst_px in dst_row.iter_mut() {
                            let sx = ((sx_fp >> 16) as usize).min(max_sx);
                            sx_fp += step_x;
                            *dst_px = src_row[sx];
                        }
                    }
                }
                self.context.Unmap(staging, 0);
            }
            DxgiCaptureOutcome::Frame
        })();

        let _ = frame.Close();
        res
    }
}

#[cfg(windows)]
enum DxgiCaptureOutcome {
    Frame,
    Unchanged,
    AccessLost,
}

#[cfg(windows)]
struct DxgiMonitorCapturer {
    monitor_id: String,
    device: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    context: windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    duplication: windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication,
    staging: Option<(
        u32,
        u32,
        windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
        windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    )>,
}

#[cfg(windows)]
impl DxgiMonitorCapturer {
    fn open(monitor_id: &str) -> Result<Self, String> {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1, IDXGIOutput1, IDXGIOutput5,
        };
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };

        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let factory: IDXGIFactory1 =
                CreateDXGIFactory1().map_err(|e| format!("CreateDXGIFactory1: {e}"))?;
            let mut adapter_idx = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(adapter_idx) {
                let mut output_idx = 0u32;
                while let Ok(output) = adapter.EnumOutputs(output_idx) {
                    if let Ok(desc) = output.GetDesc() {
                        let end = desc
                            .DeviceName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.DeviceName.len());
                        let name = String::from_utf16_lossy(&desc.DeviceName[..end]);
                        if name.eq_ignore_ascii_case(monitor_id) {
                            let base_adapter: IDXGIAdapter = adapter
                                .cast()
                                .map_err(|e| format!("cast IDXGIAdapter: {e}"))?;
                            let mut device = None;
                            let mut context = None;
                            D3D11CreateDevice(
                                Some(&base_adapter),
                                D3D_DRIVER_TYPE_UNKNOWN,
                                Default::default(),
                                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                                None,
                                D3D11_SDK_VERSION,
                                Some(&mut device),
                                None,
                                Some(&mut context),
                            )
                            .map_err(|e| format!("D3D11CreateDevice: {e}"))?;
                            let device = device.ok_or("D3D11Device отсутствует")?;
                            let context = context.ok_or("D3D11DeviceContext отсутствует")?;
                            // Сначала пробуем IDXGIOutput5::DuplicateOutput1 (поддерживает HDR / 10-bit / Virtual Display Driver),
                            // затем fallback на IDXGIOutput1::DuplicateOutput.
                            let formats = [DXGI_FORMAT_B8G8R8A8_UNORM];
                            let duplication = if let Ok(output5) = output.cast::<IDXGIOutput5>() {
                                output5.DuplicateOutput1(&device, 0, &formats).or_else(|_| {
                                    let output1: IDXGIOutput1 = output
                                        .cast()
                                        .map_err(|e| format!("cast IDXGIOutput1: {e}"))?;
                                    output1
                                        .DuplicateOutput(&device)
                                        .map_err(|e| format!("DuplicateOutput: {e}"))
                                })
                            } else {
                                let output1: IDXGIOutput1 = output
                                    .cast()
                                    .map_err(|e| format!("cast IDXGIOutput1: {e}"))?;
                                output1
                                    .DuplicateOutput(&device)
                                    .map_err(|e| format!("DuplicateOutput: {e}"))
                            }?;
                            return Ok(Self {
                                monitor_id: monitor_id.to_string(),
                                device,
                                context,
                                duplication,
                                staging: None,
                            });
                        }
                    }
                    output_idx += 1;
                }
                adapter_idx += 1;
            }
            Err(format!("DXGI output не найден для {monitor_id}"))
        }
    }

    fn capture_jpeg(
        &mut self,
        mon: &PanelMonitorInfo,
        max_width: u16,
        quality: u8,
        timeout_ms: u32,
        rgb_buf: &mut Vec<u8>,
        jpeg_buf: &mut Vec<u8>,
    ) -> DxgiCaptureOutcome {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::Graphics::Dxgi::{
            DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
        };

        struct FrameRelease<'a>(&'a windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication);
        impl Drop for FrameRelease<'_> {
            fn drop(&mut self) {
                unsafe {
                    let _ = self.0.ReleaseFrame();
                }
            }
        }

        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            if let Err(err) = self
                .duplication
                .AcquireNextFrame(timeout_ms, &mut info, &mut resource)
            {
                if err.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    return DxgiCaptureOutcome::Unchanged;
                }
                return DxgiCaptureOutcome::AccessLost;
            }
            let _release_guard = FrameRelease(&self.duplication);

            let Some(res) = resource else {
                return DxgiCaptureOutcome::Unchanged;
            };
            let Ok(tex) = res.cast::<ID3D11Texture2D>() else {
                return DxgiCaptureOutcome::Unchanged;
            };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut desc);
            let src_w = desc.Width;
            let src_h = desc.Height;
            if src_w == 0 || src_h == 0 {
                return DxgiCaptureOutcome::Unchanged;
            }

            let need_new_staging = match &self.staging {
                Some((w, h, fmt, _)) => *w != src_w || *h != src_h || *fmt != desc.Format,
                None => true,
            };
            if need_new_staging {
                let mut st_desc = desc;
                st_desc.Usage = D3D11_USAGE_STAGING;
                st_desc.BindFlags = 0;
                st_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                st_desc.MiscFlags = 0;
                st_desc.MipLevels = 1;
                st_desc.ArraySize = 1;
                let mut st_tex = None;
                if self
                    .device
                    .CreateTexture2D(&st_desc, None, Some(&mut st_tex))
                    .is_err()
                {
                    return DxgiCaptureOutcome::AccessLost;
                }
                let Some(st_tex) = st_tex else {
                    return DxgiCaptureOutcome::AccessLost;
                };
                self.staging = Some((src_w, src_h, desc.Format, st_tex));
            }

            let Some((_, _, _, ref staging)) = self.staging else {
                return DxgiCaptureOutcome::AccessLost;
            };
            self.context.CopyResource(staging, &tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .is_err()
            {
                return DxgiCaptureOutcome::AccessLost;
            }

            let cap_w = (max_width as u32).clamp(320, 1920);
            let (dst_w, dst_h) = if src_w > cap_w {
                let h = ((src_h as u64 * cap_w as u64) / src_w as u64).max(2) as u32;
                (cap_w & !1, (h & !1).max(2))
            } else {
                (src_w, src_h)
            };

            let dst_w_u = dst_w as usize;
            let dst_h_u = dst_h as usize;
            rgb_buf.resize(dst_w_u * dst_h_u * 3, 0);

            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *const u8;
            if dst_w == src_w && dst_h == src_h {
                for y in 0..dst_h_u {
                    let row = std::slice::from_raw_parts(base.add(y * pitch), dst_w_u * 4);
                    let dst_row = &mut rgb_buf[y * dst_w_u * 3..(y + 1) * dst_w_u * 3];
                    for (src, dst) in row.chunks_exact(4).zip(dst_row.chunks_exact_mut(3)) {
                        dst[0] = src[2];
                        dst[1] = src[1];
                        dst[2] = src[0];
                    }
                }
            } else {
                // Быстрое целочисленное масштабирование (fixed-point 16.16)
                let step_x = ((src_w as u64) << 16) / (dst_w as u64);
                let step_y = ((src_h as u64) << 16) / (dst_h as u64);
                let max_sx = (src_w - 1) as usize;
                let max_sy = (src_h - 1) as usize;
                let mut sy_fp = 0u64;
                for y in 0..dst_h_u {
                    let sy = ((sy_fp >> 16) as usize).min(max_sy);
                    sy_fp += step_y;
                    let row = std::slice::from_raw_parts(base.add(sy * pitch), (src_w as usize) * 4);
                    let dst_row = &mut rgb_buf[y * dst_w_u * 3..(y + 1) * dst_w_u * 3];
                    let mut sx_fp = 0u64;
                    for x in 0..dst_w_u {
                        let sx = ((sx_fp >> 16) as usize).min(max_sx) * 4;
                        sx_fp += step_x;
                        let di = x * 3;
                        dst_row[di] = row[sx + 2];
                        dst_row[di + 1] = row[sx + 1];
                        dst_row[di + 2] = row[sx];
                    }
                }
            }

            self.context.Unmap(staging, 0);

            draw_cursor_overlay(rgb_buf, dst_w_u, dst_h_u, mon);

            jpeg_buf.clear();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                jpeg_buf,
                quality.clamp(35, 92),
            );
            if enc
                .encode(rgb_buf, dst_w, dst_h, image::ExtendedColorType::Rgb8)
                .is_ok()
            {
                DxgiCaptureOutcome::Frame
            } else {
                DxgiCaptureOutcome::Unchanged
            }
        }
    }
}

#[cfg(windows)]
fn capture_monitor_jpeg_gdi(
    mon: &PanelMonitorInfo,
    max_width: u16,
    quality: u8,
    rgb_buf: &mut Vec<u8>,
    jpeg_buf: &mut Vec<u8>,
) -> Option<u64> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        COLORONCOLOR, DIB_RGB_COLORS, SRCCOPY,
    };

    if mon.width <= 0 || mon.height <= 0 {
        return None;
    }

    let src_w = mon.width as u32;
    let src_h = mon.height as u32;
    let cap_w = (max_width as u32).clamp(320, 1920);
    let (dst_w, dst_h) = if src_w > cap_w {
        let h = ((src_h as u64 * cap_w as u64) / src_w as u64).max(1) as u32;
        (cap_w & !1, (h & !1).max(2))
    } else {
        (src_w, src_h)
    };

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = dst_w as i32;
        bmi.bmiHeader.biHeight = -(dst_h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(
            Some(hdc_mem),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        };

        if bits_ptr.is_null() {
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let old_obj = SelectObject(hdc_mem, hbmp.into());
        let _ = SetStretchBltMode(hdc_mem, COLORONCOLOR);
        let ok = StretchBlt(
            hdc_mem,
            0,
            0,
            dst_w as i32,
            dst_h as i32,
            Some(hdc_screen),
            mon.x,
            mon.y,
            mon.width,
            mon.height,
            SRCCOPY,
        )
        .as_bool();

        if ok {
            let px_count = (dst_w as usize) * (dst_h as usize);
            let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, px_count * 4);
            rgb_buf.resize(px_count * 3, 0);
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for (i, (src, dst)) in bgra
                .chunks_exact(4)
                .zip(rgb_buf.chunks_exact_mut(3))
                .enumerate()
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                if (i & 31) == 0 {
                    hash ^= ((src[2] as u64) << 16) | ((src[1] as u64) << 8) | (src[0] as u64);
                    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }

            let _ = SelectObject(hdc_mem, old_obj);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);

            draw_cursor_overlay(rgb_buf, dst_w as usize, dst_h as usize, mon);

            jpeg_buf.clear();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                jpeg_buf,
                quality.clamp(35, 92),
            );
            if enc
                .encode(rgb_buf, dst_w, dst_h, image::ExtendedColorType::Rgb8)
                .is_ok()
            {
                return Some(hash);
            }
            return None;
        }

        let _ = SelectObject(hdc_mem, old_obj);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        None
    }
}

#[cfg(not(windows))]
fn capture_monitor_jpeg_gdi(
    _mon: &PanelMonitorInfo,
    _max_width: u16,
    _quality: u8,
    _rgb_buf: &mut Vec<u8>,
    _jpeg_buf: &mut Vec<u8>,
) -> Option<u64> {
    None
}

fn write_stream_frame(stream: &mut TcpStream, binary: bool, jpeg: &[u8]) -> bool {
    if binary {
        let len_be = (jpeg.len() as u32).to_be_bytes();
        stream.write_all(&len_be).is_ok()
            && stream.write_all(jpeg).is_ok()
            && stream.flush().is_ok()
    } else {
        let part_head = format!(
            "--lumenframe\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
            jpeg.len()
        );
        stream.write_all(part_head.as_bytes()).is_ok()
            && stream.write_all(jpeg).is_ok()
            && stream.write_all(b"\r\n").is_ok()
            && stream.flush().is_ok()
    }
}

#[cfg(windows)]
fn capture_monitor_bgra_gdi(
    mon: &PanelMonitorInfo,
    dst_w: u32,
    dst_h: u32,
    bgra_out: &mut Vec<u8>,
) -> bool {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        COLORONCOLOR, DIB_RGB_COLORS, SRCCOPY,
    };

    if mon.width <= 0 || mon.height <= 0 || dst_w == 0 || dst_h == 0 {
        return false;
    }
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return false;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = dst_w as i32;
        bmi.bmiHeader.biHeight = -(dst_h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(
            Some(hdc_mem),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        };
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        }

        let old_obj = SelectObject(hdc_mem, hbmp.into());
        let _ = SetStretchBltMode(hdc_mem, COLORONCOLOR);
        let ok = StretchBlt(
            hdc_mem,
            0,
            0,
            dst_w as i32,
            dst_h as i32,
            Some(hdc_screen),
            mon.x,
            mon.y,
            mon.width,
            mon.height,
            SRCCOPY,
        )
        .as_bool();

        if ok {
            let total = (dst_w as usize) * (dst_h as usize) * 4;
            let slice = std::slice::from_raw_parts(bits_ptr as *const u8, total);
            bgra_out.resize(total, 0);
            bgra_out.copy_from_slice(slice);
        }

        let _ = SelectObject(hdc_mem, old_obj);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        ok
    }
}

/// Аппаратный H.264 видеопоток (NVENC/AMF/QSV/x264) в формате zero-latency fragmented MP4 (fMP4)
/// для `<video>` MSE на телефоне: даёт стабильные 60 FPS в чётком 720p/1080p при трафике всего 3–6 Мбит/с.
pub fn handle_screen_h264(
    app: &AppHandle,
    mut stream: TcpStream,
    override_monitor: Option<String>,
    override_fps: Option<u8>,
    override_quality: Option<u8>,
    override_max_width: Option<u16>,
) {
    #[cfg(not(windows))]
    {
        let _ = (app, override_monitor, override_fps, override_quality, override_max_width);
        let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let Some(caps) = detect_ffmpeg_h264() else {
            let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            return;
        };

        let (cfg_mon, cfg_fps, cfg_q, cfg_mw) = app
            .try_state::<PhonePanelState>()
            .map(|s| {
                let c = guard(&s.config);
                (
                    c.screen_monitor_id.clone(),
                    c.screen_fps,
                    c.screen_quality,
                    c.screen_max_width,
                )
            })
            .unwrap_or_else(|| (String::new(), 60, 72, 1280));

        let monitors = list_monitors();
        let pref_id = override_monitor
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cfg_mon);
        let Some(target) = pick_target_monitor(&monitors, pref_id) else {
            let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            return;
        };

        let fps = override_fps.unwrap_or(cfg_fps).clamp(15, 60);
        let quality = override_quality.unwrap_or(cfg_q).clamp(40, 92);
        let max_width = override_max_width.unwrap_or(cfg_mw).clamp(640, 1920);
        let src_w = target.width.max(320) as u32;
        let src_h = target.height.max(180) as u32;
        let (dst_w, dst_h) = if src_w > max_width as u32 {
            let h = ((src_h as u64 * max_width as u64) / src_w as u64).max(2) as u32;
            ((max_width as u32) & !1, (h & !1).max(2))
        } else {
            (src_w & !1, src_h & !1)
        };

        let base_kbps: u32 = if dst_w <= 860 {
            2400
        } else if dst_w <= 1040 {
            3600
        } else if dst_w <= 1360 {
            5200
        } else {
            7500
        };
        let bitrate_kbps = ((base_kbps as f32) * (0.65 + (quality as f32 / 100.0) * 0.55)) as u32;
        let bufsize_kbps = (bitrate_kbps / 2).max(1000);
        let size_arg = format!("{dst_w}x{dst_h}");
        let fps_arg = fps.to_string();
        let br_arg = format!("{bitrate_kbps}k");
        let buf_arg = format!("{bufsize_kbps}k");
        let gop_arg = fps.to_string();

        let mut args: Vec<String> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "bgra".into(),
            "-s".into(),
            size_arg,
            "-r".into(),
            fps_arg,
            "-i".into(),
            "pipe:0".into(),
            "-an".into(),
            "-c:v".into(),
            caps.encoder.clone(),
        ];

        match caps.encoder.as_str() {
            "h264_nvenc" => {
                args.extend([
                    "-preset".into(),
                    "p1".into(),
                    "-tune".into(),
                    "ull".into(),
                    "-zerolatency".into(),
                    "1".into(),
                    "-profile:v".into(),
                    "baseline".into(),
                    "-rc".into(),
                    "cbr".into(),
                    "-b:v".into(),
                    br_arg.clone(),
                    "-maxrate".into(),
                    br_arg,
                    "-bufsize".into(),
                    buf_arg,
                    "-g".into(),
                    gop_arg,
                    "-bf".into(),
                    "0".into(),
                ]);
            }
            "h264_amf" => {
                args.extend([
                    "-usage".into(),
                    "ultralowlatency".into(),
                    "-quality".into(),
                    "speed".into(),
                    "-profile:v".into(),
                    "baseline".into(),
                    "-b:v".into(),
                    br_arg.clone(),
                    "-maxrate".into(),
                    br_arg,
                    "-bufsize".into(),
                    buf_arg,
                    "-g".into(),
                    gop_arg,
                    "-bf".into(),
                    "0".into(),
                ]);
            }
            "h264_qsv" => {
                args.extend([
                    "-preset".into(),
                    "veryfast".into(),
                    "-profile:v".into(),
                    "baseline".into(),
                    "-b:v".into(),
                    br_arg.clone(),
                    "-maxrate".into(),
                    br_arg,
                    "-bufsize".into(),
                    buf_arg,
                    "-g".into(),
                    gop_arg,
                    "-bf".into(),
                    "0".into(),
                ]);
            }
            _ => {
                args.extend([
                    "-preset".into(),
                    "ultrafast".into(),
                    "-tune".into(),
                    "zerolatency".into(),
                    "-profile:v".into(),
                    "baseline".into(),
                    "-b:v".into(),
                    br_arg.clone(),
                    "-maxrate".into(),
                    br_arg,
                    "-bufsize".into(),
                    buf_arg,
                    "-g".into(),
                    gop_arg,
                    "-bf".into(),
                    "0".into(),
                ]);
            }
        }

        args.extend([
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-f".into(),
            "mp4".into(),
            "-movflags".into(),
            "empty_moov+default_base_moof+frag_every_frame".into(),
            "-flush_packets".into(),
            "1".into(),
            "pipe:1".into(),
        ]);

        let Ok(mut child) = Command::new(&caps.exe)
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            return;
        };

        let Some(mut ff_stdin) = child.stdin.take() else {
            let _ = child.kill();
            return;
        };
        let Some(mut ff_stdout) = child.stdout.take() else {
            let _ = child.kill();
            return;
        };

        let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
        let _ = stream.set_nodelay(true);
        let cap_hdr = format!("wgc-h264-{}:{}@{}fps", caps.label, target.id, fps);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nCache-Control: no-cache, no-store\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nX-Accel-Buffering: no\r\nX-Lumen-Capture: {cap_hdr}\r\n\r\n"
        );
        if stream.write_all(head.as_bytes()).is_err() || stream.flush().is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let writer_stop = stop_flag.clone();
        let writer_app = app.clone();
        let writer_target = target.clone();

        let writer_thread = thread::Builder::new()
            .name("lumen-h264-feeder".into())
            .spawn(move || {
                let mut wgc = WgcMonitorCapturer::open(&writer_target.id).ok();
                let mut bgra = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
                // Начальный GDI-кадр, чтобы первый keyframe сразу содержал актуальную картинку
                let _ = capture_monitor_bgra_gdi(&writer_target, dst_w, dst_h, &mut bgra);
                let stream_start = Instant::now();
                let mut frames_sent: u64 = 0;

                // Отправляем 3 начальных кадра, чтобы MSE сразу получил стартовый буфер без underrun
                for _ in 0..3 {
                    if ff_stdin.write_all(&bgra).is_err() {
                        return;
                    }
                    frames_sent += 1;
                }

                while !writer_stop.load(Ordering::Relaxed) {
                    if let Some(st) = writer_app.try_state::<PhonePanelState>() {
                        if st.stop.load(Ordering::Relaxed) {
                            break;
                        }
                    } else {
                        break;
                    }

                    // Вычисляем, сколько кадров должно быть отправлено к текущему моменту реального времени,
                    // чтобы поток НИКОГДА не отставал от `-r {fps}` (иначе <video> MSE голодает и мигает каждую секунду!)
                    let target_frames =
                        ((stream_start.elapsed().as_micros() as u64) * (fps as u64)) / 1_000_000 + 3;
                    if frames_sent >= target_frames {
                        let next_due_us = ((frames_sent - 2) * 1_000_000) / (fps as u64);
                        let now_us = stream_start.elapsed().as_micros() as u64;
                        let sleep_us = next_due_us.saturating_sub(now_us).clamp(1000, 12_000);
                        thread::sleep(Duration::from_micros(sleep_us));
                        continue;
                    }

                    if let Some(ref mut cap) = wgc {
                        match cap.capture_bgra_scaled(dst_w, dst_h, &mut bgra) {
                            DxgiCaptureOutcome::Frame | DxgiCaptureOutcome::Unchanged => {}
                            DxgiCaptureOutcome::AccessLost => {
                                wgc = WgcMonitorCapturer::open(&writer_target.id).ok();
                            }
                        }
                    } else {
                        let _ = capture_monitor_bgra_gdi(&writer_target, dst_w, dst_h, &mut bgra);
                    }

                    let behind = (target_frames - frames_sent).min(4);
                    let mut write_ok = true;
                    for _ in 0..behind {
                        if ff_stdin.write_all(&bgra).is_err() {
                            write_ok = false;
                            break;
                        }
                        frames_sent += 1;
                    }
                    if !write_ok {
                        break;
                    }
                }
            })
            .ok();

        let mut chunk = vec![0u8; 32 * 1024];
        loop {
            if let Some(st) = app.try_state::<PhonePanelState>() {
                if st.stop.load(Ordering::Relaxed) {
                    break;
                }
            } else {
                break;
            }
            match ff_stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if stream.write_all(&chunk[..n]).is_err() || stream.flush().is_err() {
                        break;
                    }
                }
            }
        }

        stop_flag.store(true, Ordering::Relaxed);
        let _ = child.kill();
        let _ = child.wait();
        if let Some(h) = writer_thread {
            let _ = h.join();
        }
    }
}

/// Отдаёт живой видеопоток выбранного (2-го / виртуального) монитора в HTTP-соединение.
/// Использует аппаратный DXGI Desktop Duplication (ловит YouTube / GPU-видео на Virtual Display Driver
/// без зависаний!), с автоматическим fallback на GDI.
/// Цикл работает только пока клиент держит поток открытым (0% CPU в режиме виджетов).
pub fn handle_screen_stream(
    app: &AppHandle,
    mut stream: TcpStream,
    binary: bool,
    override_monitor: Option<String>,
    override_fps: Option<u8>,
    override_quality: Option<u8>,
    override_max_width: Option<u16>,
) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_nodelay(true);

    let mut cached_monitors: Vec<PanelMonitorInfo> = list_monitors();
    let initial_pref = override_monitor
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            app.try_state::<PhonePanelState>()
                .map(|s| guard(&s.config).screen_monitor_id.clone())
                .unwrap_or_default()
        });
    let initial_target = pick_target_monitor(&cached_monitors, &initial_pref);

    #[cfg(windows)]
    let (mut wgc, mut dxgi, capture_hdr) = match initial_target.as_ref() {
        Some(t) => match WgcMonitorCapturer::open(&t.id) {
            Ok(cap) => (Some(cap), None, format!("wgc:{}", t.id)),
            Err(wgc_err) => {
                crate::core::debug::note(
                    "warn",
                    format!("phone_panel: WGC open {} failed: {wgc_err}", t.id),
                );
                match DxgiMonitorCapturer::open(&t.id) {
                    Ok(cap) => (None, Some(cap), format!("dxgi:{}", t.id)),
                    Err(err) => {
                        crate::core::debug::note(
                            "warn",
                            format!("phone_panel: DXGI open {} failed: {err}", t.id),
                        );
                        (None, None, format!("gdi-fallback:{wgc_err} | {err}"))
                    }
                }
            }
        },
        None => (None, None, "none".to_string()),
    };
    #[cfg(not(windows))]
    let capture_hdr = "gdi".to_string();

    let clean_hdr: String = capture_hdr
        .chars()
        .filter(|c| c.is_ascii() && *c != '\r' && *c != '\n')
        .take(120)
        .collect();
    let head = if binary {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-cache, no-store\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nX-Accel-Buffering: no\r\nX-Lumen-Capture: {clean_hdr}\r\n\r\n")
    } else {
        format!("HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=lumenframe\r\nCache-Control: no-cache, no-store\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nX-Accel-Buffering: no\r\nX-Lumen-Capture: {clean_hdr}\r\n\r\n")
    };
    if stream.write_all(head.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let mut rgb_buf: Vec<u8> = Vec::new();
    let mut jpeg_buf: Vec<u8> = Vec::new();
    let mut last_mon_scan = Instant::now();
    let mut last_sent_at = Instant::now() - Duration::from_secs(5);
    let mut last_hash: Option<u64> = None;

    #[cfg(windows)]
    let mut dxgi_retry_after = if wgc.is_some() || dxgi.is_some() {
        Instant::now()
    } else {
        Instant::now() + Duration::from_secs(4)
    };

    // Отдаём один начальный кадр сразу, чтобы клиент мгновенно увидел картинку
    if let Some(ref target) = initial_target {
        let (cfg_q, cfg_mw) = app
            .try_state::<PhonePanelState>()
            .map(|s| {
                let c = guard(&s.config);
                (c.screen_quality, c.screen_max_width)
            })
            .unwrap_or((72, 1024));
        let quality = override_quality.unwrap_or(cfg_q).clamp(35, 92);
        let max_width = override_max_width.unwrap_or(cfg_mw).clamp(480, 1920);
        if capture_monitor_jpeg_gdi(target, max_width, quality, &mut rgb_buf, &mut jpeg_buf)
            .is_some()
        {
            if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                return;
            }
            last_sent_at = Instant::now();
        }
    }

    let mut adaptive_q_penalty: u8 = 0;

    loop {
        let Some(state) = app.try_state::<PhonePanelState>() else {
            break;
        };
        if state.stop.load(Ordering::Relaxed) {
            break;
        }
        let (enabled, cfg_mon, cfg_fps, cfg_q, cfg_mw) = {
            let cfg = guard(&state.config);
            (
                cfg.enabled,
                cfg.screen_monitor_id.clone(),
                cfg.screen_fps,
                cfg.screen_quality,
                cfg.screen_max_width,
            )
        };
        if !enabled || !crate::core::catalog::enabled(app, "phone_panel") {
            break;
        }

        if last_mon_scan.elapsed() >= Duration::from_secs(3) {
            cached_monitors = list_monitors();
            last_mon_scan = Instant::now();
        }

        let pref_id = override_monitor
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cfg_mon);
        let Some(target) = pick_target_monitor(&cached_monitors, pref_id) else {
            thread::sleep(Duration::from_millis(400));
            continue;
        };

        let fps = override_fps.unwrap_or(cfg_fps).clamp(10, 60);
        let base_quality = override_quality.unwrap_or(cfg_q).clamp(35, 92);
        let quality = base_quality.saturating_sub(adaptive_q_penalty).max(40);
        let max_width = override_max_width.unwrap_or(cfg_mw).clamp(480, 1920);
        let frame_budget = Duration::from_millis((1000u64 / fps as u64).max(28));

        // Плавный пейсинг строго относительно времени последнего отправленного кадра
        let since_last = last_sent_at.elapsed();
        if since_last < frame_budget {
            let wait = (frame_budget - since_last).min(Duration::from_millis(16));
            thread::sleep(wait);
            continue;
        }

        let mut handled_by_gpu = false;
        let mut got_new_frame = false;

        #[cfg(windows)]
        {
            let needs_reopen = match (&wgc, &dxgi) {
                (Some(cap), _) => !cap.monitor_id.eq_ignore_ascii_case(&target.id),
                (None, Some(cap)) => !cap.monitor_id.eq_ignore_ascii_case(&target.id),
                (None, None) => true,
            };
            if needs_reopen && Instant::now() >= dxgi_retry_after {
                wgc = None;
                dxgi = None;
                match WgcMonitorCapturer::open(&target.id) {
                    Ok(cap) => {
                        wgc = Some(cap);
                    }
                    Err(_) => match DxgiMonitorCapturer::open(&target.id) {
                        Ok(cap) => {
                            dxgi = Some(cap);
                        }
                        Err(err) => {
                            crate::core::debug::note(
                                "warn",
                                format!("phone_panel: capture open {} failed: {err}", target.id),
                            );
                            dxgi_retry_after = Instant::now() + Duration::from_secs(4);
                        }
                    },
                }
            }

            if let Some(ref mut cap) = wgc {
                handled_by_gpu = true;
                match cap.capture_jpeg(max_width, quality, &mut rgb_buf, &mut jpeg_buf) {
                    DxgiCaptureOutcome::Frame => {
                        got_new_frame = true;
                        let send_t0 = Instant::now();
                        if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                            break;
                        }
                        let send_ms = send_t0.elapsed().as_millis();
                        if send_ms > 24 {
                            adaptive_q_penalty = (adaptive_q_penalty + 4).min(18);
                        } else if send_ms < 10 && adaptive_q_penalty > 0 {
                            adaptive_q_penalty = adaptive_q_penalty.saturating_sub(1);
                        }
                        last_sent_at = Instant::now();
                    }
                    DxgiCaptureOutcome::Unchanged => {
                        if last_sent_at.elapsed() >= Duration::from_millis(1500)
                            && !jpeg_buf.is_empty()
                        {
                            if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                                break;
                            }
                            last_sent_at = Instant::now();
                        }
                    }
                    DxgiCaptureOutcome::AccessLost => {
                        wgc = None;
                        dxgi_retry_after = Instant::now() + Duration::from_millis(500);
                    }
                }
            } else if let Some(ref mut cap) = dxgi {
                handled_by_gpu = true;
                let wait_ms = frame_budget.as_millis().clamp(12, 40) as u32;
                match cap.capture_jpeg(
                    &target,
                    max_width,
                    quality,
                    wait_ms,
                    &mut rgb_buf,
                    &mut jpeg_buf,
                ) {
                    DxgiCaptureOutcome::Frame => {
                        got_new_frame = true;
                        let send_t0 = Instant::now();
                        if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                            break;
                        }
                        let send_ms = send_t0.elapsed().as_millis();
                        if send_ms > 24 {
                            adaptive_q_penalty = (adaptive_q_penalty + 4).min(18);
                        } else if send_ms < 10 && adaptive_q_penalty > 0 {
                            adaptive_q_penalty = adaptive_q_penalty.saturating_sub(1);
                        }
                        last_sent_at = Instant::now();
                    }
                    DxgiCaptureOutcome::Unchanged => {
                        if last_sent_at.elapsed() >= Duration::from_millis(1500)
                            && !jpeg_buf.is_empty()
                        {
                            if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                                break;
                            }
                            last_sent_at = Instant::now();
                        }
                    }
                    DxgiCaptureOutcome::AccessLost => {
                        dxgi = None;
                        dxgi_retry_after = Instant::now() + Duration::from_millis(500);
                    }
                }
            }
        }

        if !handled_by_gpu {
            if let Some(hash) = capture_monitor_jpeg_gdi(
                &target,
                max_width,
                quality,
                &mut rgb_buf,
                &mut jpeg_buf,
            ) {
                let unchanged = last_hash == Some(hash);
                if !unchanged || last_sent_at.elapsed() >= Duration::from_millis(750) {
                    got_new_frame = !unchanged;
                    if !write_stream_frame(&mut stream, binary, &jpeg_buf) {
                        break;
                    }
                    last_hash = Some(hash);
                    last_sent_at = Instant::now();
                }
            }
        }

        // Если нового кадра ещё нет — короткий сон 5мс вместо целого frame_budget,
        // чтобы мгновенно поймать следующий кадр видео без микрофризов!
        if !got_new_frame {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Обрабатывает тач-клик с телефона по области 2-го монитора (например, Play/Pause в YouTube).
#[cfg(windows)]
pub fn perform_screen_input(
    app: &AppHandle,
    action: &str,
    nx: f32,
    ny: f32,
) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

    let pref_id = app
        .try_state::<PhonePanelState>()
        .map(|s| guard(&s.config).screen_monitor_id.clone())
        .unwrap_or_default();
    let monitors = list_monitors();
    let mon = pick_target_monitor(&monitors, &pref_id)
        .ok_or_else(|| "Монитор не найден".to_string())?;

    let cx = mon.x + ((nx.clamp(0.0, 1.0) * mon.width as f32).round() as i32);
    let cy = mon.y + ((ny.clamp(0.0, 1.0) * mon.height as f32).round() as i32);

    unsafe {
        let _ = SetCursorPos(cx, cy);
        let send_click = || {
            let inputs = [
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: MOUSEEVENTF_LEFTDOWN,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: MOUSEEVENTF_LEFTUP,
                            ..Default::default()
                        },
                    },
                },
            ];
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        };

        match action {
            "dblclick" => {
                send_click();
                thread::sleep(Duration::from_millis(45));
                send_click();
            }
            "move" => {}
            _ => {
                send_click();
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn perform_screen_input(
    _app: &AppHandle,
    _action: &str,
    _nx: f32,
    _ny: f32,
) -> Result<(), String> {
    Err("Недоступно на этой ОС".into())
}

/// Скачивает официальный подписанный Virtual Driver Control (`VirtualDrivers/Virtual-Display-Driver`)
/// и запускает его от имени администратора для установки виртуального 2-го монитора в 1 клик.
#[cfg(windows)]
pub fn install_virtual_display_driver(root: &Path) -> Result<String, String> {
    use std::fs;
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let tools_dir = root.join("tools");
    fs::create_dir_all(&tools_dir)
        .map_err(|e| format!("Не удалось создать папку tools: {e}"))?;
    let exe_path = tools_dir.join("VirtualDriverControl-x64.exe");

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("Lumen")
        .build()
        .map_err(|e| format!("HTTP клиент: {e}"))?;

    let mut download_url = String::from(
        "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/26.4.12.2300/VirtualDriverControl-2.0.1-x64.exe",
    );

    if let Ok(resp) = client
        .get("https://api.github.com/repos/VirtualDrivers/Virtual-Display-Driver/releases/latest")
        .send()
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>() {
                if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
                    for asset in assets {
                        let name = asset
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default();
                        let url = asset
                            .get("browser_download_url")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default();
                        if name.starts_with("VirtualDriverControl")
                            && name.ends_with("x64.exe")
                            && !url.is_empty()
                        {
                            download_url = url.to_string();
                            break;
                        }
                    }
                }
            }
        }
    }

    if !exe_path.is_file() || fs::metadata(&exe_path).map(|m| m.len()).unwrap_or(0) < 500_000 {
        let resp = client
            .get(&download_url)
            .send()
            .map_err(|e| format!("Не удалось скачать Virtual Display Driver: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "GitHub вернул HTTP {} при скачивании Virtual Display Driver",
                resp.status()
            ));
        }
        let bytes = resp
            .bytes()
            .map_err(|e| format!("Ошибка загрузки установщика: {e}"))?;
        if bytes.len() < 500_000 {
            return Err("Скачанный файл Virtual Driver Control неполный".into());
        }
        fs::write(&exe_path, &bytes)
            .map_err(|e| format!("Не удалось сохранить VirtualDriverControl: {e}"))?;
    }

    let file_h = HSTRING::from(exe_path.as_os_str());
    let dir_h = HSTRING::from(tools_dir.as_os_str());
    unsafe {
        let res = ShellExecuteW(
            None,
            w!("runas"),
            &file_h,
            None,
            &dir_h,
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            return Err("Запуск установщика отменён (нужно подтвердить UAC)".into());
        }
    }

    Ok(exe_path.to_string_lossy().into_owned())
}

#[cfg(not(windows))]
pub fn install_virtual_display_driver(_root: &Path) -> Result<String, String> {
    Err("Установка виртуального дисплея доступна только на Windows".into())
}

#[cfg(windows)]
pub fn open_windows_display_settings() -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let target = HSTRING::from("ms-settings:display");
    unsafe {
        let res = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
        if (res.0 as isize) <= 32 {
            return Err("Не удалось открыть параметры экрана Windows".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_windows_display_settings() -> Result<(), String> {
    Err("Доступно только на Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_virtual_secondary_monitor_before_primary() {
        let mons = vec![
            PanelMonitorInfo {
                id: r"\\.\DISPLAY1".into(),
                name: r"\\.\DISPLAY1".into(),
                friendly_name: "Samsung".into(),
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
                is_primary: true,
                is_virtual: false,
                scale_percent: 125,
                supported_scales: vec![100, 125, 150, 175],
            },
            PanelMonitorInfo {
                id: r"\\.\DISPLAY2".into(),
                name: r"\\.\DISPLAY2".into(),
                friendly_name: "Virtual Display Driver".into(),
                x: 2560,
                y: 0,
                width: 1280,
                height: 720,
                is_primary: false,
                is_virtual: true,
                scale_percent: 175,
                supported_scales: vec![100, 125, 150, 175, 200],
            },
        ];
        let auto = pick_target_monitor(&mons, "").unwrap();
        assert_eq!(auto.id, r"\\.\DISPLAY2");

        let explicit = pick_target_monitor(&mons, r"\\.\DISPLAY1").unwrap();
        assert_eq!(explicit.id, r"\\.\DISPLAY1");
    }

    #[test]
    fn detects_virtual_adapter_labels() {
        assert!(is_virtual_adapter_label("Virtual Display Driver"));
        assert!(is_virtual_adapter_label("MttVDD Indirect Display"));
        assert!(!is_virtual_adapter_label("NVIDIA GeForce RTX 4070"));
    }
}
