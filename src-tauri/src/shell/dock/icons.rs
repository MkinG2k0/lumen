use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use image::ImageEncoder;
use windows::core::BOOL;
use windows::Win32::Foundation::{FreeLibrary, HMODULE, HRSRC, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetObjectW, ReleaseDC,
    SelectObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::LibraryLoader::{
    FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
    LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
};
use windows::Win32::UI::Shell::{
    SHDefExtractIconW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, DrawIconEx, EnumChildWindows, GetClassLongPtrW,
    GetIconInfo, GetIconInfoExW, GetWindowThreadProcessId, SendMessageTimeoutW, DI_MASK, DI_NORMAL,
    GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO, ICONINFOEXW, LR_DEFAULTCOLOR, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, WM_GETICON,
};

use super::icon_cache;
use super::win32::{hwnd_key, process_path};

const ICON_PX: i32 = 64;
const TRAY_MAX: i32 = 48;
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const ICON_VER: u32 = 0x0003_0000;

pub(crate) fn cache_stats() -> (usize, usize) {
    let mut count = 0usize;
    let mut bytes = 0usize;
    if let Ok(cache) = icon_cache().lock() {
        count += cache.len();
        bytes += cache.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>();
    }
    if let Ok(cache) = path_icons().lock() {
        count += cache.len();
        bytes += cache.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>();
    }
    (count, bytes)
}

pub(crate) fn clear_caches() {
    if let Ok(mut cache) = icon_cache().lock() {
        cache.clear();
        cache.shrink_to_fit();
    }
    if let Ok(mut cache) = path_icons().lock() {
        cache.clear();
        cache.shrink_to_fit();
    }
}

pub(crate) fn cached_icon(key: &str, build: impl FnOnce() -> String) -> String {
    {
        let cache = icon_cache().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(hit) = cache.get(key) {
            return hit.clone();
        }
    }
    let icon = build();
    let mut cache = icon_cache().lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() > 96 {
        cache.clear();
    }
    cache.insert(key.to_string(), icon.clone());
    icon
}

pub(crate) fn window_icon(hwnd: HWND, pid: u32) -> String {
    let mut path = process_path(pid);
    if path.as_deref().is_some_and(is_frame_host) {
        if let Some(hosted) = hosted_exe(hwnd, pid) {
            path = Some(hosted);
        }
    }
    if let Some(item) = path.as_deref().filter(|item| !is_frame_host(item)) {
        if let Some(png) = file_icon_cached(item) {
            return png;
        }
    }
    if let Some(png) = painted_icon(hwnd) {
        return png;
    }
    if let Some(item) = path.as_deref() {
        if let Some(png) = file_icon_cached(item) {
            return png;
        }
    }
    disc_icon(&hwnd_key(hwnd))
}

struct HostPick {
    host: u32,
    pid: u32,
}

unsafe extern "system" fn pick_hosted(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let pick = unsafe { &mut *(lparam.0 as *mut HostPick) };
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid != 0 && pid != pick.host {
        pick.pid = pid;
        return BOOL(0);
    }
    BOOL(1)
}

pub(crate) fn hosted_pid(frame: HWND, host: u32) -> Option<u32> {
    let mut pick = HostPick { host, pid: 0 };
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(pick_hosted),
            LPARAM(&mut pick as *mut HostPick as isize),
        );
    }
    (pick.pid != 0).then_some(pick.pid)
}

pub(crate) fn hosted_exe(frame: HWND, host: u32) -> Option<String> {
    let pid = hosted_pid(frame, host)?;
    let path = process_path(pid)?;
    (!is_frame_host(&path)).then_some(path)
}

pub(crate) fn is_frame_host(path: &str) -> bool {
    path.rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
}

fn painted_icon(hwnd: HWND) -> Option<String> {
    unsafe {
        for kind in [1usize, 0, 2] {
            if let Some(icon) = send_icon(hwnd, kind) {
                if let Some(png) = hicon_png(icon, false) {
                    return Some(png);
                }
            }
        }
        for index in [GCLP_HICON, GCLP_HICONSM] {
            let bits = GetClassLongPtrW(hwnd, index);
            if bits != 0 {
                let icon = HICON(bits as *mut _);
                if let Some(png) = hicon_png(icon, false) {
                    return Some(png);
                }
            }
        }
    }
    None
}

fn send_icon(hwnd: HWND, kind: usize) -> Option<HICON> {
    let mut result = 0usize;
    let code = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(kind),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            80,
            Some(&mut result),
        )
    };
    if result == 0 || code == LRESULT(0) {
        return None;
    }
    Some(HICON(result as *mut _))
}

pub(crate) fn file_icon_cached(path: &str) -> Option<String> {
    let mut cache = path_icons().lock().unwrap_or_else(|err| err.into_inner());
    if let Some(hit) = cache.get(path) {
        return Some(hit.clone());
    }
    if cache.len() > 48 {
        cache.clear();
    }
    let icon = file_icon(path)?;
    cache.insert(path.to_string(), icon.clone());
    Some(icon)
}

fn path_icons() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn file_icon(path: &str) -> Option<String> {
    // У пакета Store знак в манифесте: у WhatsApp.Root.exe оболочка даёт чужую картинку.
    // Дальше оболочка, как у панели задач. Из exe часто вылезает не тот ресурс.
    package_icon(path)
        .or_else(|| shell_icon(path))
        .or_else(|| extract_icon(path))
}

fn package_icon(path: &str) -> Option<String> {
    let root = package_root(path)?;
    let manifest = std::fs::read_to_string(format!("{root}\\AppxManifest.xml")).ok()?;
    let logo = square_logo(&manifest)?;
    for rel in asset_candidates(logo) {
        if rel.split(['\\', '/']).any(|part| part == "..") {
            continue;
        }
        let full = format!("{root}\\{}", rel.replace('/', "\\"));
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if let Some(icon) = png_data_url(&bytes) {
            return Some(icon);
        }
    }
    None
}

fn package_root(path: &str) -> Option<String> {
    let marker = "\\windowsapps\\";
    let lower = path.to_ascii_lowercase();
    let at = lower.find(marker)?;
    let rest = &path[at + marker.len()..];
    let slash = rest.find('\\').or_else(|| rest.find('/'))?;
    if slash == 0 {
        return None;
    }
    Some(path[..at + marker.len() + slash].to_string())
}

fn square_logo(manifest: &str) -> Option<&str> {
    let key = "Square44x44Logo=\"";
    let start = manifest.find(key)? + key.len();
    let rest = manifest.get(start..)?;
    let end = rest.find('"')?;
    let value = rest.get(..end)?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn asset_candidates(logo: &str) -> Vec<String> {
    let logo = logo.replace('/', "\\");
    let Some((stem, ext)) = logo.rsplit_once('.') else {
        return vec![logo];
    };
    let mut files = Vec::new();
    for qual in [
        "scale-200",
        "scale-400",
        "scale-150",
        "scale-125",
        "scale-100",
        "targetsize-256",
        "targetsize-48",
        "targetsize-32",
        "targetsize-24",
    ] {
        files.push(format!("{stem}.{qual}.{ext}"));
    }
    files.push(logo);
    files
}

pub(crate) fn png_data_url(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn extract_icon(path: &str) -> Option<String> {
    extract_icon_index(path, 0)
}

fn extract_icon_index(path: &str, index: i32) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut icon = HICON::default();
        let got = SHDefExtractIconW(
            windows::core::PCWSTR(wide.as_ptr()),
            index,
            0,
            Some(&mut icon),
            None,
            ICON_PX as u32,
        );
        if got.is_err() || icon.0.is_null() {
            return None;
        }
        hicon_png(icon, true)
    }
}

pub(crate) fn expand_env_vars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push('%');
            out.push_str(after);
            return out;
        };
        let var_name = &after[..end];
        if var_name.is_empty() {
            out.push('%');
            rest = &after[end + 1..];
            continue;
        }
        if let Ok(val) = std::env::var(var_name) {
            out.push_str(&val);
        } else {
            out.push('%');
            out.push_str(var_name);
            out.push('%');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn icon_at(path: &str, index: i32) -> Option<String> {
    if index == 0 {
        file_icon(path)
    } else {
        extract_icon_index(path, index).or_else(|| file_icon(path))
    }
}

pub(crate) fn shell_icon(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if got == 0 || info.hIcon.0.is_null() {
            return None;
        }
        hicon_png(info.hIcon, true)
    }
}

pub(crate) fn sharp_tray_icon(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    let path = process_path(pid)?;
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    if name.eq_ignore_ascii_case("explorer.exe")
        || name.eq_ignore_ascii_case("shellexperiencehost.exe")
        || name.eq_ignore_ascii_case("startmenuexperiencehost.exe")
        || name.eq_ignore_ascii_case("searchhost.exe")
    {
        return None;
    }
    file_icon_cached(&path)
}

pub(crate) fn hicon_png(icon: HICON, owned: bool) -> Option<String> {
    let png = unsafe { draw_icon(icon) };
    if owned {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
    png
}

pub(crate) fn tray_hicon_png(icon: HICON) -> Option<String> {
    if icon.0.is_null() {
        return None;
    }
    unsafe { draw_tray_icon(icon) }
}

unsafe fn draw_tray_icon(icon: HICON) -> Option<String> {
    // Значок трея часто 16px. Растягивать его до 48 и потом уменьшать в вёрстке даёт мыло.
    // Берём самый крупный кадр того же ресурса и рисуем его один к одному.
    let sharp = load_tray_resource(icon);
    let paint = sharp.unwrap_or(icon);
    let size = icon_edge(paint).unwrap_or(32).clamp(16, TRAY_MAX);
    let png = raster_tray(paint, size);
    if sharp.is_some() {
        let _ = DestroyIcon(paint);
    }
    png
}

fn load_tray_resource(icon: HICON) -> Option<HICON> {
    let current = icon_edge(icon).unwrap_or(16);
    if current >= TRAY_MAX {
        return None;
    }
    unsafe { resource_icon(icon, current) }
}

unsafe fn resource_icon(icon: HICON, current: i32) -> Option<HICON> {
    let mut info = ICONINFOEXW {
        cbSize: std::mem::size_of::<ICONINFOEXW>() as u32,
        ..ICONINFOEXW::default()
    };
    if !unsafe { GetIconInfoExW(icon, &mut info).as_bool() } {
        return None;
    }
    let mask = info.hbmMask;
    let color = info.hbmColor;
    let result = unsafe { resource_icon_from(&info, current) };
    drop_bitmap(mask);
    drop_bitmap(color);
    result
}

unsafe fn resource_icon_from(info: &ICONINFOEXW, current: i32) -> Option<HICON> {
    if info.szModName[0] == 0 {
        return None;
    }
    let name = if info.wResID != 0 {
        int_resource(info.wResID)
    } else if info.szResName[0] != 0 {
        windows::core::PCWSTR(info.szResName.as_ptr())
    } else {
        return None;
    };
    let module = unsafe {
        LoadLibraryExW(
            windows::core::PCWSTR(info.szModName.as_ptr()),
            None,
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )
        .ok()?
    };
    let icon = unsafe { read_best_icon(module, name, current) };
    let _ = unsafe { FreeLibrary(module) };
    icon
}

unsafe fn read_best_icon(module: HMODULE, name: windows::core::PCWSTR, current: i32) -> Option<HICON> {
    unsafe {
        let group = FindResourceW(Some(module), name, int_resource(RT_GROUP_ICON));
        if !group.is_invalid() {
            let bytes = resource_bytes(module, group)?;
            let (id, edge) = largest_icon(&bytes)?;
            if edge <= current {
                return None;
            }
            return icon_from_image(module, int_resource(id), edge);
        }
        let found = FindResourceW(Some(module), name, int_resource(RT_ICON));
        let bits = resource_bytes(module, found)?;
        let edge = icon_image_edge(&bits);
        if edge <= current {
            return None;
        }
        icon_from_image(module, name, edge)
    }
}

unsafe fn icon_from_image(module: HMODULE, name: windows::core::PCWSTR, edge: i32) -> Option<HICON> {
    let found = unsafe { FindResourceW(Some(module), name, int_resource(RT_ICON)) };
    if found.is_invalid() {
        return None;
    }
    let bits = unsafe { resource_bytes(module, found)? };
    let draw = edge.min(TRAY_MAX).max(16);
    unsafe { CreateIconFromResourceEx(&bits, true, ICON_VER, draw, draw, LR_DEFAULTCOLOR).ok() }
}

unsafe fn resource_bytes(module: HMODULE, found: HRSRC) -> Option<Vec<u8>> {
    if found.is_invalid() {
        return None;
    }
    unsafe {
        let data = LoadResource(Some(module), found).ok()?;
        let ptr = LockResource(data);
        if ptr.is_null() {
            return None;
        }
        let len = SizeofResource(Some(module), found) as usize;
        if len == 0 {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr as *const u8, len).to_vec())
    }
}

fn largest_icon(bytes: &[u8]) -> Option<(u16, i32)> {
    if bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || bytes.len() < 6 + count * 14 {
        return None;
    }
    let mut best_id = 0u16;
    let mut best = 0i32;
    for index in 0..count {
        let at = 6 + index * 14;
        let width = bytes[at];
        let id = u16::from_le_bytes([bytes[at + 12], bytes[at + 13]]);
        let edge = if width == 0 { 256 } else { i32::from(width) };
        if edge > best {
            best = edge;
            best_id = id;
        }
    }
    (best > 0).then_some((best_id, best))
}

fn icon_image_edge(bytes: &[u8]) -> i32 {
    if bytes.len() >= 24 && bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return i32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]).max(1);
    }
    if bytes.len() >= 8 {
        return i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
            .abs()
            .max(1);
    }
    0
}

fn icon_edge(icon: HICON) -> Option<i32> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let edge = bitmap_edge(info.hbmColor).or_else(|| bitmap_edge(info.hbmMask));
        drop_bitmap(info.hbmColor);
        drop_bitmap(info.hbmMask);
        edge.filter(|px| *px > 0)
    }
}

fn bitmap_edge(bitmap: HBITMAP) -> Option<i32> {
    if bitmap.is_invalid() {
        return None;
    }
    unsafe {
        let mut bm = BITMAP::default();
        let wrote = GetObjectW(
            bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut _),
        );
        if wrote == 0 {
            return None;
        }
        Some(bm.bmWidth.abs())
    }
}

fn drop_bitmap(bitmap: HBITMAP) {
    if bitmap.is_invalid() {
        return;
    }
    unsafe {
        let _ = DeleteObject(bitmap.into());
    }
}

fn int_resource(id: u16) -> windows::core::PCWSTR {
    windows::core::PCWSTR(id as usize as *const u16)
}

unsafe fn raster_tray(icon: HICON, size: i32) -> Option<String> {
    let byte_len = (size * size * 4) as usize;
    let mut color = unsafe { draw_icon_layer(icon, size, 0x00, DI_NORMAL)? };
    let has_alpha = color.chunks_exact(4).any(|px| px[3] != 0);
    if !has_alpha {
        let Some(mask) = (unsafe { draw_icon_layer(icon, size, 0xFF, DI_MASK) }) else {
            return None;
        };
        if color.len() == byte_len && mask.len() == byte_len {
            for (c_px, m_px) in color.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                if m_px[0] < 128 {
                    c_px[3] = 255;
                }
            }
        }
    }
    if !color.chunks_exact(4).any(|px| px[3] != 0) {
        return None;
    }
    bgra_png(&color, size as u32, size as u32).filter(|image| !image.is_empty())
}

unsafe fn draw_icon_layer(
    icon: HICON,
    size: i32,
    fill: u8,
    flags: windows::Win32::UI::WindowsAndMessaging::DI_FLAGS,
) -> Option<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            return None;
        };
        let old = SelectObject(mem, bitmap.into());
        let byte_len = (size * size * 4) as usize;
        std::ptr::write_bytes(bits as *mut u8, fill, byte_len);
        let ok = DrawIconEx(mem, 0, 0, icon, size, size, 0, None, flags).is_ok();
        let out = if ok {
            Some(std::slice::from_raw_parts(bits as *const u8, byte_len).to_vec())
        } else {
            None
        };
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);
        out
    }
}

unsafe fn draw_icon(icon: HICON) -> Option<String> {
    let sharp = load_tray_resource(icon);
    let paint = sharp.unwrap_or(icon);
    let size = icon_edge(paint).unwrap_or(ICON_PX).clamp(16, ICON_PX);
    let png = unsafe { paint_icon(paint, size) };
    if let Some(extra) = sharp {
        let _ = DestroyIcon(extra);
    }
    png
}

unsafe fn paint_icon(icon: HICON, size: i32) -> Option<String> {
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(mem, bitmap.into());
        std::ptr::write_bytes(bits as *mut u8, 0, (size * size * 4) as usize);
        let _ = DrawIconEx(mem, 0, 0, icon, size, size, 0, None, DI_NORMAL);
        let bytes = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize);
        let png = bgra_png(bytes, size as u32, size as u32);
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);
        png.filter(|image| !image.is_empty())
    }
}

pub(crate) fn bgra_png(bgra: &[u8], width: u32, height: u32) -> Option<String> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for chunk in bgra.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        rgba.extend_from_slice(&[chunk[2], chunk[1], chunk[0], chunk[3]]);
    }
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    ))
}

pub(crate) fn disc_icon(seed: &str) -> String {
    const COLORS: [[u8; 3]; 8] = [
        [0, 120, 215],
        [16, 137, 62],
        [216, 59, 1],
        [135, 100, 184],
        [0, 153, 188],
        [227, 162, 26],
        [232, 17, 35],
        [92, 107, 192],
    ];
    let mut hash = 0xcbf29ce484222325u64;
    for byte in seed.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let [r, g, b] = COLORS[(hash as usize) % COLORS.len()];
    let size = ICON_PX as usize;
    let mut raw = vec![0u8; size * size * 4];
    let center = ICON_PX / 2;
    let radius = ICON_PX * 14 / 32;
    let limit = radius * radius;
    for y in 0..ICON_PX {
        for x in 0..ICON_PX {
            let dx = x - center;
            let dy = y - center;
            if dx * dx + dy * dy <= limit {
                let i = ((y as usize) * size + x as usize) * 4;
                raw[i] = r;
                raw[i + 1] = g;
                raw[i + 2] = b;
                raw[i + 3] = 255;
            }
        }
    }
    let mut buf = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut buf).write_image(
        &raw,
        size as u32,
        size as u32,
        image::ExtendedColorType::Rgba8,
    );
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn expands_windows_env_vars_and_keeps_unknown_tokens() {
        std::env::set_var("LUMEN_TEST_ROOT", r"C:\TestDir");
        assert_eq!(
            super::expand_env_vars(r"%LUMEN_TEST_ROOT%\app.exe"),
            r"C:\TestDir\app.exe"
        );
        assert_eq!(
            super::expand_env_vars(r"%NO_SUCH_LUMEN_VAR%\x"),
            r"%NO_SUCH_LUMEN_VAR%\x"
        );
        std::env::remove_var("LUMEN_TEST_ROOT");
    }

    #[test]
    fn package_root_stops_at_the_store_folder() {
        let path = r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm\WhatsApp.Root.exe";
        assert_eq!(
            super::package_root(path).as_deref(),
            Some(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm")
        );
        assert!(super::package_root(r"C:\Program Files\Yandex\browser.exe").is_none());
    }

    #[test]
    fn store_logo_prefers_the_scaled_app_list() {
        let manifest = r#"<uap:VisualElements Square150x150Logo="Assets\MedTile.png" Square44x44Logo="Assets\AppList.png">"#;
        assert_eq!(super::square_logo(manifest), Some(r"Assets\AppList.png"));
        let files = super::asset_candidates(r"Assets\AppList.png");
        assert_eq!(files[0], r"Assets\AppList.scale-200.png");
        assert_eq!(files.last().map(String::as_str), Some(r"Assets\AppList.png"));
    }

    #[test]
    fn package_icon_reads_the_scaled_png() {
        use base64::Engine;
        use image::ImageEncoder;

        let dir = std::env::temp_dir().join(format!("lumen-pkg-{}", std::process::id()));
        let root = dir.join("WindowsApps").join("Pkg");
        let assets = root.join("Assets");
        std::fs::create_dir_all(&assets).expect("dir");
        std::fs::write(
            root.join("AppxManifest.xml"),
            r#"<Application><uap:VisualElements Square44x44Logo="Assets\AppList.png" /></Application>"#,
        )
        .expect("manifest");
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[37, 211, 102, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .expect("png");
        std::fs::write(assets.join("AppList.scale-200.png"), &png).expect("logo");
        let exe = root.join("WhatsApp.Root.exe");
        let icon = super::package_icon(exe.to_str().expect("utf8")).expect("icon");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(icon.starts_with("data:image/png;base64,"));
        assert!(icon.contains(&base64::engine::general_purpose::STANDARD.encode(&png)));
        assert!(super::package_icon(r"C:\Program Files\Yandex\browser.exe").is_none());
    }

    #[test]
    fn installed_whatsapp_logo_is_a_png() {
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-AppxPackage *WhatsAppDesktop).InstallLocation",
            ])
            .output();
        let Ok(output) = output else {
            return;
        };
        if !output.status.success() {
            return;
        }
        let loc = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if loc.is_empty() {
            return;
        }
        let exe = format!("{loc}\\WhatsApp.Root.exe");
        if !std::path::Path::new(&exe).exists() {
            return;
        }
        let Some(icon) = super::package_icon(&exe) else {
            return;
        };
        assert!(icon.starts_with("data:image/png;base64,"));
        assert!(icon.len() > 500);
    }
}
