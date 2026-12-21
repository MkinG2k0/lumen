use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use image::{GenericImageView, ImageEncoder};
use serde::{Deserialize, Serialize};
use windows::core::{Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL, PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_ALL,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Pictures, IApplicationActivationManager, IEnumShellItems,
    IShellItem, IShellItem2, IShellItemImageFactory, IShellLinkW, SHGetFileInfoW,
    SHGetKnownFolderItem, SHGetKnownFolderPath, ShellExecuteW, ShellLink, AO_NONE, KF_FLAG_DEFAULT,
    SHFILEINFOW, SHGFI_DISPLAYNAME, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL};

use super::icons::{expand_env_vars, file_icon_cached, icon_at, shell_icon};

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};

const PKEY_LINK_TARGET_PARSING_PATH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25),
    pid: 2,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EWX_LOGOFF: u32 = 0x0000_0000;

#[link(name = "secur32")]
extern "system" {
    fn GetUserNameExW(name_format: i32, buffer: *mut u16, size: *mut u32) -> u8;
}

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> i32;
    fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
}

#[link(name = "powrprof")]
extern "system" {
    fn SetSuspendState(hibernate: u8, force: u8, wakeup: u8) -> u8;
}

#[link(name = "netapi32")]
extern "system" {
    fn NetUserGetInfo(
        servername: *const u16,
        username: *const u16,
        level: u32,
        bufptr: *mut *mut u8,
    ) -> u32;
    fn NetApiBufferFree(buffer: *mut std::ffi::c_void) -> u32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(
        process_handle: HANDLE,
        desired_access: u32,
        token_handle: *mut HANDLE,
    ) -> i32;
    fn GetTokenInformation(
        token_handle: HANDLE,
        token_information_class: u32,
        token_information: *mut u8,
        token_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
    fn ConvertSidToStringSidW(sid: *const std::ffi::c_void, string_sid: *mut *mut u16) -> i32;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartMenuApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub category_id: String,
    pub category: String,
    pub can_run_as_admin: bool,
    pub can_open_location: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StartMenuPin {
    App {
        #[serde(rename = "appId")]
        app_id: String,
    },
    Folder {
        id: String,
        name: String,
        #[serde(rename = "appIds")]
        app_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartMenuRecent {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub icon: String,
    pub kind: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartMenuCatalogSnapshot {
    pub apps: Vec<StartMenuApp>,
    pub pins: Vec<StartMenuPin>,
    pub recent: Vec<StartMenuRecent>,
    pub user_name: String,
    pub user_avatar: String,
    pub user_avatar_color: String,
    pub loaded: bool,
}

#[derive(Debug, Clone)]
struct AppRecord {
    public: StartMenuApp,
    aumid: Option<String>,
    shortcut_path: Option<PathBuf>,
    target_path: Option<PathBuf>,
    lnk_filename: Option<String>,
}

#[derive(Debug, Clone)]
struct RecentRecord {
    public: StartMenuRecent,
    launch_app_id: Option<String>,
    open_path: Option<PathBuf>,
}

#[derive(Debug, Default)]
struct CatalogStore {
    loaded: bool,
    apps: Vec<AppRecord>,
    apps_by_id: HashMap<String, usize>,
    recent: Vec<RecentRecord>,
    recent_by_id: HashMap<String, usize>,
    pins: Vec<StartMenuPin>,
    pins_loaded: bool,
}

static CATALOG: OnceLock<Mutex<CatalogStore>> = OnceLock::new();

fn store() -> &'static Mutex<CatalogStore> {
    CATALOG.get_or_init(|| Mutex::new(CatalogStore::default()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchHistoryItem {
    app_id: String,
    timestamp: u64,
}

#[derive(Debug, Clone)]
struct LnkMeta {
    path: PathBuf,
    filename: String,
    display_name: String,
    target_path: Option<PathBuf>,
    icon_loc: Option<(String, i32)>,
    aumid: Option<String>,
    folder_hint: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AppSeedKey {
    pub(crate) id: String,
    pub(crate) aumid: Option<String>,
    pub(crate) lnk_filename: Option<String>,
}

#[repr(C)]
struct UserInfo10 {
    usri10_name: *mut u16,
    usri10_comment: *mut u16,
    usri10_usr_comment: *mut u16,
    usri10_full_name: *mut u16,
}

#[derive(Debug, Clone)]
struct CachedAvatar {
    path: PathBuf,
    mtime_secs: u64,
    len: u64,
    data_url: String,
}

static AVATAR_CACHE: OnceLock<Mutex<Option<CachedAvatar>>> = OnceLock::new();

pub(crate) fn cache_stats() -> (usize, usize) {
    let mut entries = 0usize;
    let mut bytes = 0usize;
    if let Ok(guard) = store().lock() {
        entries += guard.apps.len() + guard.recent.len();
        for app in &guard.apps {
            bytes += app.public.id.len()
                + app.public.name.len()
                + app.public.icon.len()
                + app.public.category.len();
        }
        for rec in &guard.recent {
            bytes += rec.public.id.len()
                + rec.public.name.len()
                + rec.public.detail.len()
                + rec.public.icon.len();
        }
    }
    if let Some(cache) = AVATAR_CACHE.get() {
        if let Ok(guard) = cache.lock() {
            if let Some(av) = guard.as_ref() {
                entries += 1;
                bytes += av.data_url.len();
            }
        }
    }
    (entries, bytes)
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_ptr_to_string(ptr: *const u16, max_units: usize) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut len = 0usize;
        while len < max_units && *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
            .trim()
            .to_string()
    }
}

fn read_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide_z(subkey);
    let value_w = to_wide_z(value_name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut size = 0u32;
        let ok_len = RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
        .is_ok();
        if !ok_len || (kind != REG_SZ && kind != REG_EXPAND_SZ) || size < 2 || size > 32_768 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok || size < 2 {
            return None;
        }
        let units: Vec<u16> = buf[..(size as usize).min(buf.len())]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

fn read_reg_dword(root: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = to_wide_z(subkey);
    let value_w = to_wide_z(value_name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut raw = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut kind),
            Some((&mut raw as *mut u32).cast()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        (ok && kind == REG_DWORD && size == 4).then_some(raw)
    }
}

pub(crate) fn abgr_to_hex(val: u32) -> Option<String> {
    if val & 0x00FF_FFFF == 0 {
        return None;
    }
    let r = val & 0xFF;
    let g = (val >> 8) & 0xFF;
    let b = (val >> 16) & 0xFF;
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

pub(crate) fn current_user_avatar_color() -> String {
    if let Some(val) = read_reg_dword(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\DWM",
        "AccentColor",
    ) {
        if let Some(hex) = abgr_to_hex(val) {
            return hex;
        }
    }
    if let Some(val) = read_reg_dword(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent",
        "AccentColorMenu",
    ) {
        if let Some(hex) = abgr_to_hex(val) {
            return hex;
        }
    }
    super::win32::system_accent()
}

pub(crate) fn current_user_name() -> String {
    let mut len = 256u32;
    let mut buf = vec![0u16; len as usize];
    let mut ok = unsafe { GetUserNameExW(3, buf.as_mut_ptr(), &mut len) };
    if ok == 0 && len > buf.len() as u32 && len <= 4096 {
        buf.resize(len as usize, 0);
        ok = unsafe { GetUserNameExW(3, buf.as_mut_ptr(), &mut len) };
    }
    if ok != 0 && len > 0 {
        let actual = (len as usize).min(buf.len());
        let end = buf[..actual].iter().position(|&c| c == 0).unwrap_or(actual);
        let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !text.is_empty() {
            return text;
        }
    }

    let env_username = std::env::var("USERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref uname) = env_username {
        let uname_w = to_wide_z(uname);
        let mut raw_ptr: *mut u8 = std::ptr::null_mut();
        let status = unsafe { NetUserGetInfo(std::ptr::null(), uname_w.as_ptr(), 10, &mut raw_ptr) };
        if status == 0 && !raw_ptr.is_null() {
            let full = unsafe {
                let info = &*(raw_ptr as *const UserInfo10);
                let text = wide_ptr_to_string(info.usri10_full_name, 512);
                NetApiBufferFree(raw_ptr as *mut _);
                text
            };
            if !full.is_empty() {
                return full;
            }
        }

        const LOGON_UI_KEY: &str =
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI";
        if let Some(last_user) = read_reg_string(HKEY_LOCAL_MACHINE, LOGON_UI_KEY, "LastLoggedOnUser")
        {
            let matched = last_user.eq_ignore_ascii_case(uname)
                || last_user
                    .rsplit('\\')
                    .next()
                    .is_some_and(|leaf| leaf.eq_ignore_ascii_case(uname));
            if matched {
                if let Some(display) =
                    read_reg_string(HKEY_LOCAL_MACHINE, LOGON_UI_KEY, "LastLoggedOnDisplayName")
                {
                    if !display.is_empty() {
                        return display;
                    }
                }
            }
        }

        return uname.clone();
    }

    "Пользователь".into()
}

fn current_user_sid() -> Option<String> {
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_invalid() {
            return None;
        }
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TOKEN_USER, std::ptr::null_mut(), 0, &mut needed);
        if needed == 0 || needed > 4096 {
            let _ = CloseHandle(token);
            return None;
        }
        let words = (needed as usize).div_ceil(8).max(16);
        let mut buf = vec![0u64; words];
        let ok = GetTokenInformation(
            token,
            TOKEN_USER,
            buf.as_mut_ptr() as *mut u8,
            (words * 8) as u32,
            &mut needed,
        );
        if ok == 0 {
            let _ = CloseHandle(token);
            return None;
        }
        let sid = *(buf.as_ptr() as *const *const std::ffi::c_void);
        if sid.is_null() {
            let _ = CloseHandle(token);
            return None;
        }
        let mut sid_ptr: *mut u16 = std::ptr::null_mut();
        let conv_ok = ConvertSidToStringSidW(sid, &mut sid_ptr);
        let sid_str = if conv_ok != 0 && !sid_ptr.is_null() {
            let text = wide_ptr_to_string(sid_ptr, 256);
            let _ = LocalFree(Some(HLOCAL(sid_ptr as *mut _)));
            (!text.is_empty()).then_some(text)
        } else {
            None
        };
        let _ = CloseHandle(token);
        sid_str
    }
}

pub(crate) fn is_default_windows_avatar_path(path: &Path) -> bool {
    let lower_full = path.to_string_lossy().to_ascii_lowercase();
    let in_default_dir = lower_full.contains("user account pictures");
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    in_default_dir && (fname.starts_with("user") || fname.starts_with("guest"))
}

pub(crate) fn encode_avatar_image(img: image::DynamicImage) -> Option<String> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    let resized = cropped.resize_exact(96, 96, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(rgba.as_raw(), 96, 96, image::ExtendedColorType::Rgba8)
        .ok()?;
    if png.is_empty() {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

pub(crate) fn extract_jpeg_from_accountpicture_ms(bytes: &[u8]) -> Option<String> {
    let mut best: Option<(u64, image::DynamicImage)> = None;
    let mut i = 0usize;
    let mut attempts = 0usize;
    while i + 3 <= bytes.len() {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            attempts += 1;
            if let Ok(img) =
                image::load_from_memory_with_format(&bytes[i..], image::ImageFormat::Jpeg)
            {
                let (w, h) = img.dimensions();
                if w >= 32 && h >= 32 {
                    let area = u64::from(w) * u64::from(h);
                    if best.as_ref().is_none_or(|(best_area, _)| area > *best_area) {
                        best = Some((area, img));
                    }
                }
            }
            if attempts >= 24 {
                break;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    best.and_then(|(_, img)| encode_avatar_image(img))
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 16 * 1024 * 1024 {
        return None;
    }
    let mtime_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((mtime_secs, meta.len()))
}

fn cached_avatar_or_load(
    path: &Path,
    loader: impl FnOnce(&[u8]) -> Option<String>,
) -> Option<String> {
    let (mtime_secs, len) = file_stamp(path)?;
    let cache = AVATAR_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.as_ref() {
            if entry.path == path && entry.mtime_secs == mtime_secs && entry.len == len {
                return Some(entry.data_url.clone());
            }
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let data_url = loader(&bytes)?;
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(CachedAvatar {
        path: path.to_path_buf(),
        mtime_secs,
        len,
        data_url: data_url.clone(),
    });
    Some(data_url)
}

fn load_avatar_image_file(path: &Path) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let format = match ext.as_str() {
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        _ => return None,
    };
    cached_avatar_or_load(path, |bytes| {
        let img = image::load_from_memory_with_format(bytes, format).ok()?;
        encode_avatar_image(img)
    })
}

pub(crate) fn current_user_avatar() -> String {
    if let Some(sid) = current_user_sid() {
        let reg_subkey = format!(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{sid}"
        );
        for value_name in [
            "Image192", "Image96", "Image240", "Image64", "Image448", "Image48", "Image40",
            "Image32",
        ] {
            if let Some(raw_path) = read_reg_string(HKEY_LOCAL_MACHINE, &reg_subkey, value_name) {
                let path = PathBuf::from(expand_env_vars(&raw_path));
                if !is_default_windows_avatar_path(&path) {
                    if let Some(url) = load_avatar_image_file(&path) {
                        return url;
                    }
                }
            }
        }

        let public_dir = PathBuf::from(format!("C:\\Users\\Public\\AccountPictures\\{sid}"));
        if let Ok(entries) = std::fs::read_dir(&public_dir) {
            let mut candidates: Vec<(usize, PathBuf)> = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if is_default_windows_avatar_path(&path) {
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let rank = if name.contains("192") {
                    0
                } else if name.contains("96") {
                    1
                } else if name.contains("240") {
                    2
                } else if name.contains("64") {
                    3
                } else if name.contains("448") {
                    4
                } else {
                    5
                };
                candidates.push((rank, path));
            }
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            for (_, path) in candidates {
                if let Some(url) = load_avatar_image_file(&path) {
                    return url;
                }
            }
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let roaming_dir = PathBuf::from(appdata).join("Microsoft\\Windows\\AccountPictures");
        if let Ok(entries) = std::fs::read_dir(&roaming_dir) {
            let mut files: Vec<(u64, PathBuf)> = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let is_ms = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("accountpicture-ms"));
                if !is_ms {
                    continue;
                }
                if let Some((mtime, _)) = file_stamp(&path) {
                    files.push((mtime, path));
                }
            }
            files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, path) in files {
                if let Some(url) = cached_avatar_or_load(&path, extract_jpeg_from_accountpicture_ms)
                {
                    return url;
                }
            }
        }
    }

    String::new()
}

fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let text = unsafe { ptr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(ptr.as_ptr() as *const _)) };
    text
}

fn ensure_com_apartment() {
    unsafe {
        // RPC_E_CHANGED_MODE означает, что COM уже инициализирован в этом потоке.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn local_offset_secs() -> i64 {
    let local = unsafe { GetLocalTime() };
    let local_days = days_from_civil(
        i64::from(local.wYear),
        i64::from(local.wMonth),
        i64::from(local.wDay),
    );
    let local_secs = local_days * 86_400
        + i64::from(local.wHour) * 3600
        + i64::from(local.wMinute) * 60
        + i64::from(local.wSecond);
    local_secs - (now_secs() as i64)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

pub(crate) fn format_relative_time_with_offset(ts_secs: u64, now_secs: u64, offset_secs: i64) -> String {
    if ts_secs == 0 {
        return "Недавно".into();
    }
    if now_secs <= ts_secs {
        return "Только что".into();
    }
    let diff = now_secs - ts_secs;
    if diff < 120 {
        return "Только что".into();
    }
    if diff < 3600 {
        return format!("{} мин назад", diff / 60);
    }

    let local_ts = (ts_secs as i64).saturating_add(offset_secs);
    let local_now = (now_secs as i64).saturating_add(offset_secs);
    let ts_day = local_ts.div_euclid(86_400);
    let now_day = local_now.div_euclid(86_400);
    let day_diff = now_day - ts_day;

    if day_diff == 0 {
        let secs_in_day = local_ts.rem_euclid(86_400);
        let hour = secs_in_day / 3600;
        let min = (secs_in_day % 3600) / 60;
        return format!("Сегодня, {hour:02}:{min:02}");
    }
    if day_diff == 1 {
        return "Вчера".into();
    }
    if (2..=6).contains(&day_diff) {
        let word = if (2..=4).contains(&day_diff) {
            "дня"
        } else {
            "дней"
        };
        return format!("{day_diff} {word} назад");
    }
    let (y, m, d) = civil_from_days(ts_day);
    format!("{d:02}.{m:02}.{y:04}")
}

pub(crate) fn is_noise_shortcut(name: &str, target: Option<&str>) -> bool {
    let lower = name.trim().to_lowercase();
    if lower.is_empty() {
        return true;
    }
    const BAD_NAME_PARTS: &[&str] = &[
        "uninstall",
        "удалить",
        "удаление",
        "деинсталлир",
        "readme",
        "license",
        "лицензи",
        "help",
        "справка",
        "manual",
        "руководство",
        "website",
        "сайт",
        "release notes",
        "changelog",
        "documentation",
        "документац",
        "visit ",
        "donate",
        "support",
    ];
    if BAD_NAME_PARTS.iter().any(|part| lower.contains(part)) {
        return true;
    }
    if let Some(target_raw) = target {
        let t = target_raw.trim().to_ascii_lowercase();
        if t.contains("unins000.exe") || t.contains("uninstall.exe") {
            return true;
        }
        const BAD_EXTS: &[&str] = &[".url", ".html", ".htm", ".txt", ".pdf", ".chm", ".hlp"];
        if BAD_EXTS.iter().any(|ext| t.ends_with(ext)) {
            return true;
        }
    }
    false
}

pub(crate) fn classify_app(
    name: &str,
    target: Option<&str>,
    aumid: Option<&str>,
    folder_hint: Option<&str>,
) -> (&'static str, &'static str) {
    let hay = format!(
        "{} {} {} {}",
        name.to_lowercase(),
        target.unwrap_or("").to_lowercase(),
        aumid.unwrap_or("").to_lowercase(),
        folder_hint.unwrap_or("").to_lowercase()
    );

    let has = |tokens: &[&str]| tokens.iter().any(|tok| hay.contains(tok));

    if has(&[
        "vscode",
        "vs code",
        "visual studio",
        "cursor",
        "antigravity",
        "jetbrains",
        "intellij",
        "pycharm",
        "webstorm",
        "clion",
        "rustrover",
        "rider",
        "android studio",
        "git",
        "terminal",
        "терминал",
        "powershell",
        "cmd.exe",
        "командная строка",
        "wsl",
        "docker",
        "postman",
        "insomnia",
        "sublime",
        "neovim",
        "node",
        "python",
        "lm studio",
        "ollama",
        "chatgpt",
        "claude",
        "github",
        "dbeaver",
        "pgadmin",
        "heidi",
        "windbg",
        "dev",
        "разработ",
    ]) {
        return ("dev", "Разработка");
    }

    if has(&[
        "chrome",
        "yandex",
        "яндекс",
        "edge",
        "firefox",
        "opera",
        "brave",
        "arc",
        "vivaldi",
        "tor browser",
        "browser",
        "браузер",
        "thunderbird",
        "outlook",
        "qbittorrent",
        "utorrent",
        "torrent",
        "filezilla",
        "winscp",
        "putty",
    ]) {
        return ("internet", "Интернет");
    }

    if has(&[
        "telegram",
        "whatsapp",
        "discord",
        "slack",
        "teams",
        "zoom",
        "skype",
        "viber",
        "vk",
        "signal",
        "element",
        "unigram",
        "связь со смартфоном",
        "phone link",
    ]) {
        return ("social", "Социальные сети");
    }

    if has(&[
        "steam",
        "epic games",
        "epicgames",
        "ea app",
        "ubisoft",
        "battle.net",
        "gog galaxy",
        "riot",
        "minecraft",
        "roblox",
        "xbox",
        "geforce now",
        "gearup",
        "solitaire",
        "пасьянс",
        "games",
        "игры",
    ]) {
        return ("games", "Игры");
    }

    if has(&[
        "blender",
        "photoshop",
        "illustrator",
        "premiere",
        "after effects",
        "lightroom",
        "figma",
        "gimp",
        "krita",
        "inkscape",
        "paint",
        "aseprite",
        "bambu",
        "prusaslicer",
        "orcaslicer",
        "cura",
        "fusion",
        "autocad",
        "solidworks",
        "comfy",
        "clipchamp",
        "davinci",
        "audacity",
        "fl studio",
        "ableton",
        "obs studio",
        "obs64",
        "3d",
    ]) {
        return ("creative", "Творчество");
    }

    if has(&[
        "spotify",
        "vlc",
        "mpc-",
        "potplayer",
        "mpv",
        "foobar",
        "aimp",
        "itunes",
        "apple music",
        "winamp",
        "kodi",
        "медиаплеер",
        "media player",
        "кино и тв",
        "movies",
        "фотографии",
        "photos",
        "камера",
        "camera",
        "звукозапись",
        "sound recorder",
    ]) {
        return ("media", "Медиа");
    }

    if has(&[
        "word",
        "excel",
        "powerpoint",
        "onenote",
        "libreoffice",
        "obsidian",
        "notion",
        "todoist",
        "блокнот",
        "notepad",
        "проводник",
        "file explorer",
        "explorer",
        "калькулятор",
        "calculator",
        "часы",
        "clock",
        "alarms",
        "календарь",
        "calendar",
        "почта",
        "mail",
        "погода",
        "weather",
        "карты",
        "maps",
        "ножницы",
        "snipping",
        "записки",
        "sticky notes",
        "microsoft 365",
        "office",
    ]) {
        return ("productivity", "Производительность");
    }

    if has(&[
        "параметры",
        "settings",
        "immersivecontrolpanel",
        "панель управления",
        "control panel",
        "диспетчер задач",
        "task manager",
        "монитор ресурсов",
        "просмотр событий",
        "управление дисками",
        "редактор реестра",
        "regedit",
        "безопасность windows",
        "windows security",
        "защитник",
        "служба компонентов",
        "архивация",
        "system",
        "система",
        "администрир",
        "administrative tools",
        "windows tools",
        "инструменты windows",
        "nvidia",
        "amd software",
        "intel",
        "realtek",
    ]) {
        return ("system", "Система");
    }

    if has(&[
        "powertoys",
        "7-zip",
        "7zfm",
        "winrar",
        "everything",
        "rufus",
        "cpuz",
        "cpu-z",
        "gpuz",
        "gpu-z",
        "hwinfo",
        "aida64",
        "crystaldisk",
        "equalizer",
        "v2ray",
        "nekobox",
        "nekoray",
        "clash",
        "mihomo",
        "wireguard",
        "openvpn",
        "tailscale",
        "anydesk",
        "teamviewer",
        "rustdesk",
        "sharex",
        "lightshot",
        "lumen",
        "screenlingo",
        "translucenttb",
        "windhawk",
    ]) {
        return ("utilities", "Утилиты");
    }

    ("other", "Другое")
}

pub(crate) fn hbitmap_bgra_to_rgba(bgra: &[u8]) -> Option<Vec<u8>> {
    if bgra.len() < 4 || bgra.len() % 4 != 0 {
        return None;
    }
    let mut has_rgb = false;
    let mut has_alpha = false;
    let mut premul_ok = true;
    for px in bgra.chunks_exact(4) {
        let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
        if r != 0 || g != 0 || b != 0 {
            has_rgb = true;
        }
        if a != 0 {
            has_alpha = true;
        }
        if a > 0 && a < 255 && (r > a || g > a || b > a) {
            premul_ok = false;
        }
    }
    if !has_rgb && !has_alpha {
        return None;
    }
    let mut rgba = Vec::with_capacity(bgra.len());
    if !has_alpha {
        for px in bgra.chunks_exact(4) {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
        return Some(rgba);
    }
    for px in bgra.chunks_exact(4) {
        let (mut b, mut g, mut r, a) = (px[0], px[1], px[2], px[3]);
        if premul_ok && a > 0 && a < 255 {
            let af = f32::from(a);
            r = ((f32::from(r) * 255.0) / af).round().clamp(0.0, 255.0) as u8;
            g = ((f32::from(g) * 255.0) / af).round().clamp(0.0, 255.0) as u8;
            b = ((f32::from(b) * 255.0) / af).round().clamp(0.0, 255.0) as u8;
        }
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    Some(rgba)
}

fn hbitmap_to_png(hbm: HBITMAP) -> Option<String> {
    if hbm.is_invalid() {
        return None;
    }
    unsafe {
        let mut bm = BITMAP::default();
        let wrote = GetObjectW(
            hbm.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut _),
        );
        if wrote == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
            return None;
        }
        let width = bm.bmWidth;
        let height = bm.bmHeight.abs();
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            dc,
            hbm,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        let rgba = hbitmap_bgra_to_rgba(&buf)?;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&rgba, width as u32, height as u32, image::ExtendedColorType::Rgba8)
            .ok()?;
        if png.is_empty() {
            return None;
        }
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        ))
    }
}

fn shell_item_icon(item: &IShellItem) -> Option<String> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let hbm = unsafe {
        factory
            .GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?
    };
    let res = hbitmap_to_png(hbm);
    unsafe {
        let _ = DeleteObject(hbm.into());
    }
    res
}

fn lnk_display_name(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        );
        if got == 0 {
            return None;
        }
        let end = info
            .szDisplayName
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(info.szDisplayName.len());
        let name = String::from_utf16_lossy(&info.szDisplayName[..end])
            .trim()
            .to_string();
        (!name.is_empty()).then_some(name)
    }
}

fn read_lnk_details(path: &Path) -> (Option<PathBuf>, Option<(String, i32)>, Option<String>) {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_ALL) else {
            return (None, None, None);
        };
        let Ok(file) = link.cast::<IPersistFile>() else {
            return (None, None, None);
        };
        if file.Load(PCWSTR(wide.as_ptr()), STGM_READ).is_err() {
            return (None, None, None);
        }
        let mut target_buf = [0u16; 1024];
        let target = link
            .GetPath(&mut target_buf, std::ptr::null_mut(), 0)
            .ok()
            .and_then(|_| {
                let end = target_buf
                    .iter()
                    .position(|&u| u == 0)
                    .unwrap_or(target_buf.len());
                let raw = String::from_utf16_lossy(&target_buf[..end]).trim().to_string();
                if raw.is_empty() {
                    None
                } else {
                    let expanded = expand_env_vars(&raw);
                    Some(PathBuf::from(expanded))
                }
            });

        let mut icon_buf = [0u16; 1024];
        let mut icon_idx = 0i32;
        let icon_loc = link
            .GetIconLocation(&mut icon_buf, &mut icon_idx)
            .ok()
            .and_then(|_| {
                let end = icon_buf
                    .iter()
                    .position(|&u| u == 0)
                    .unwrap_or(icon_buf.len());
                let raw = String::from_utf16_lossy(&icon_buf[..end]).trim().to_string();
                if raw.is_empty() {
                    None
                } else {
                    Some((expand_env_vars(&raw), icon_idx))
                }
            });

        let aumid = link.cast::<IPropertyStore>().ok().and_then(|store| {
            let Ok(mut val) = store.GetValue(&PKEY_APP_USER_MODEL_ID) else {
                return None;
            };
            let text = PropVariantToStringAlloc(&val)
                .ok()
                .map(take_pwstr)
                .unwrap_or_default();
            let _ = PropVariantClear(&mut val);
            let trimmed = text.trim().to_string();
            (!trimmed.is_empty()).then_some(trimmed)
        });

        (target, icon_loc, aumid)
    }
}

fn scan_programs_dir(
    root_dir: &Path,
    cur_dir: &Path,
    depth: usize,
    folder_hint: Option<&str>,
    out: &mut Vec<LnkMeta>,
) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(cur_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let next_hint = if depth == 0 {
                path.file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            } else {
                folder_hint.map(|s| s.to_string())
            };
            scan_programs_dir(root_dir, &path, depth + 1, next_hint.as_deref(), out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let display = lnk_display_name(&path).unwrap_or_else(|| stem.clone());
        let (target_path, icon_loc, aumid) = read_lnk_details(&path);
        let target_str = target_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        if is_noise_shortcut(&display, target_str.as_deref()) {
            continue;
        }
        out.push(LnkMeta {
            path,
            filename,
            display_name: display,
            target_path,
            icon_loc,
            aumid,
            folder_hint: folder_hint.map(|s| s.to_string()),
        });
    }
}

fn collect_start_menu_shortcuts() -> Vec<LnkMeta> {
    let mut dirs = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        let p = PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs");
        if p.is_dir() {
            dirs.push(p);
        }
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        let p = PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs");
        if p.is_dir() {
            dirs.push(p);
        }
    }
    let mut out = Vec::new();
    for dir in dirs {
        scan_programs_dir(&dir, &dir, 0, None, &mut out);
    }
    out
}

fn resolve_lnk_icon(
    shortcut: Option<&Path>,
    target: Option<&Path>,
    icon_loc: Option<&(String, i32)>,
) -> Option<String> {
    if let Some((raw, index)) = icon_loc {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && !trimmed.to_ascii_lowercase().ends_with(".lnk")
            && Path::new(trimmed).exists()
        {
            if let Some(png) = icon_at(trimmed, *index) {
                return Some(png);
            }
        }
    }
    if let Some(target_path) = target {
        if target_path.exists() {
            if let Some(png) = file_icon_cached(&target_path.to_string_lossy()) {
                return Some(png);
            }
        }
    }
    if let Some(lnk) = shortcut {
        if let Some(png) = shell_icon(&lnk.to_string_lossy()) {
            return Some(png);
        }
    }
    None
}

fn norm_id_path(path: &Path) -> String {
    path.to_string_lossy().trim().to_ascii_lowercase()
}

fn enumerate_apps() -> Vec<AppRecord> {
    ensure_com_apartment();
    let lnks = collect_start_menu_shortcuts();

    let mut by_aumid: HashMap<String, usize> = HashMap::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (idx, meta) in lnks.iter().enumerate() {
        if let Some(aumid) = &meta.aumid {
            by_aumid.entry(aumid.to_ascii_lowercase()).or_insert(idx);
        }
        by_name
            .entry(meta.display_name.trim().to_lowercase())
            .or_insert(idx);
    }

    let mut records: Vec<AppRecord> = Vec::new();
    let mut seen_aumid: HashSet<String> = HashSet::new();
    let mut seen_name: HashMap<String, usize> = HashMap::new();
    let mut matched_lnks: HashSet<usize> = HashSet::new();

    unsafe {
        if let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        {
            if let Ok(enum_items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
            {
                let mut batch = [None];
                while enum_items.Next(&mut batch, None).is_ok() {
                    let Some(item) = batch[0].take() else {
                        break;
                    };
                    let name = item
                        .GetDisplayName(SIGDN_NORMALDISPLAY)
                        .ok()
                        .map(take_pwstr)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    if name.is_empty() || is_noise_shortcut(&name, None) {
                        continue;
                    }

                    let item2 = item.cast::<IShellItem2>().ok();
                    let aumid_raw = item2
                        .as_ref()
                        .and_then(|i2| i2.GetString(&PKEY_APP_USER_MODEL_ID).ok())
                        .map(take_pwstr)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                                .ok()
                                .map(take_pwstr)
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                        });

                    let Some(aumid) = aumid_raw else {
                        continue;
                    };

                    let lnk_idx = by_aumid
                        .get(&aumid.to_ascii_lowercase())
                        .copied()
                        .or_else(|| by_name.get(&name.to_lowercase()).copied());
                    if let Some(idx) = lnk_idx {
                        matched_lnks.insert(idx);
                    }
                    let lnk = lnk_idx.map(|idx| &lnks[idx]);

                    let parsed_target = item2
                        .as_ref()
                        .and_then(|i2| i2.GetString(&PKEY_LINK_TARGET_PARSING_PATH).ok())
                        .map(take_pwstr)
                        .map(|s| PathBuf::from(expand_env_vars(s.trim())))
                        .filter(|p| !p.as_os_str().is_empty() && p.exists());

                    let target_path = parsed_target
                        .or_else(|| lnk.and_then(|m| m.target_path.clone()))
                        .filter(|p| p.exists());
                    let target_str = target_path.as_ref().map(|p| p.to_string_lossy().into_owned());
                    if is_noise_shortcut(&name, target_str.as_deref()) {
                        continue;
                    }

                    let shortcut_path = lnk.map(|m| m.path.clone());
                    let icon = shell_item_icon(&item)
                        .or_else(|| {
                            resolve_lnk_icon(
                                shortcut_path.as_deref(),
                                target_path.as_deref(),
                                lnk.and_then(|m| m.icon_loc.as_ref()),
                            )
                        })
                        .unwrap_or_default();

                    let (cat_id, cat_name) = classify_app(
                        &name,
                        target_str.as_deref(),
                        Some(&aumid),
                        lnk.and_then(|m| m.folder_hint.as_deref()),
                    );

                    let has_path = target_path.is_some() || shortcut_path.is_some();
                    let rec = AppRecord {
                        public: StartMenuApp {
                            id: format!("aumid:{aumid}"),
                            name: name.clone(),
                            icon,
                            category_id: cat_id.to_string(),
                            category: cat_name.to_string(),
                            can_run_as_admin: has_path,
                            can_open_location: has_path,
                        },
                        aumid: Some(aumid.clone()),
                        shortcut_path,
                        target_path,
                        lnk_filename: lnk.map(|m| m.filename.clone()),
                    };

                    let aumid_key = aumid.to_ascii_lowercase();
                    if !seen_aumid.insert(aumid_key) {
                        continue;
                    }
                    let name_key = name.to_lowercase();
                    if let Some(&existing_idx) = seen_name.get(&name_key) {
                        let existing = &records[existing_idx];
                        let better = (existing.public.icon.is_empty() && !rec.public.icon.is_empty())
                            || (existing.target_path.is_none() && rec.target_path.is_some());
                        if better {
                            records[existing_idx] = rec;
                        }
                        continue;
                    }
                    seen_name.insert(name_key, records.len());
                    records.push(rec);
                }
            }
        }
    }

    for (idx, meta) in lnks.into_iter().enumerate() {
        if matched_lnks.contains(&idx) {
            continue;
        }
        let name_key = meta.display_name.trim().to_lowercase();
        if seen_name.contains_key(&name_key) {
            continue;
        }
        let target_str = meta
            .target_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let icon = resolve_lnk_icon(
            Some(&meta.path),
            meta.target_path.as_deref(),
            meta.icon_loc.as_ref(),
        )
        .unwrap_or_default();
        let (cat_id, cat_name) = classify_app(
            &meta.display_name,
            target_str.as_deref(),
            meta.aumid.as_deref(),
            meta.folder_hint.as_deref(),
        );
        let id = format!("lnk:{}", norm_id_path(&meta.path));
        seen_name.insert(name_key, records.len());
        records.push(AppRecord {
            public: StartMenuApp {
                id,
                name: meta.display_name,
                icon,
                category_id: cat_id.to_string(),
                category: cat_name.to_string(),
                can_run_as_admin: true,
                can_open_location: true,
            },
            aumid: meta.aumid,
            shortcut_path: Some(meta.path),
            target_path: meta.target_path,
            lnk_filename: Some(meta.filename),
        });
    }

    records.sort_by(|a, b| a.public.name.to_lowercase().cmp(&b.public.name.to_lowercase()));
    records
}

fn recent_history_path(root: &Path) -> PathBuf {
    root.join("start-menu-recent.json")
}

fn load_launch_history(root: &Path) -> Vec<LaunchHistoryItem> {
    let Ok(bytes) = std::fs::read(recent_history_path(root)) else {
        return Vec::new();
    };
    serde_json::from_slice::<Vec<LaunchHistoryItem>>(&bytes).unwrap_or_default()
}

fn save_launch_history(root: &Path, items: &[LaunchHistoryItem]) {
    if let Ok(bytes) = serde_json::to_vec_pretty(items) {
        let _ = std::fs::write(recent_history_path(root), bytes);
    }
}

fn record_app_launch(root: &Path, app_id: &str) {
    let mut items = load_launch_history(root);
    items.retain(|item| item.app_id != app_id);
    items.insert(
        0,
        LaunchHistoryItem {
            app_id: app_id.to_string(),
            timestamp: now_secs(),
        },
    );
    items.truncate(24);
    save_launch_history(root, &items);
}

fn fnv1a_hex(text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn collect_recent(
    root: &Path,
    apps: &[AppRecord],
    apps_by_id: &HashMap<String, usize>,
) -> Vec<RecentRecord> {
    ensure_com_apartment();
    let now = now_secs();
    let offset = local_offset_secs();
    let mut out: Vec<RecentRecord> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();

    for entry in load_launch_history(root) {
        let Some(&idx) = apps_by_id.get(&entry.app_id) else {
            continue;
        };
        let app = &apps[idx];
        let key = format!("app:{}", app.public.id);
        if !seen_keys.insert(key) {
            continue;
        }
        out.push(RecentRecord {
            public: StartMenuRecent {
                id: format!("rec-app:{}", app.public.id),
                name: app.public.name.clone(),
                detail: format_relative_time_with_offset(entry.timestamp, now, offset),
                icon: app.public.icon.clone(),
                kind: "app".into(),
                timestamp: entry.timestamp,
            },
            launch_app_id: Some(app.public.id.clone()),
            open_path: None,
        });
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let recent_dir = PathBuf::from(appdata).join("Microsoft\\Windows\\Recent");
        if let Ok(entries) = std::fs::read_dir(&recent_dir) {
            let mut files: Vec<(u64, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let path = e.path();
                    let is_lnk = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
                    if !is_lnk {
                        return None;
                    }
                    let ts = e
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    Some((ts, path))
                })
                .collect();
            files.sort_by(|a, b| b.0.cmp(&a.0));

            let mut ext_icon_cache: HashMap<String, String> = HashMap::new();
            let mut picked = 0usize;
            for (ts, lnk_path) in files {
                if picked >= 24 {
                    break;
                }
                let (target_opt, _, _) = read_lnk_details(&lnk_path);
                let Some(target) = target_opt else {
                    continue;
                };
                if !target.exists() {
                    continue;
                }
                let target_lower = target.to_string_lossy().to_ascii_lowercase();
                if target_lower.contains("\\appdata\\local\\temp\\")
                    || target_lower.contains("\\windows\\temp\\")
                {
                    continue;
                }
                let file_name = target
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if file_name.starts_with('~') || file_name.starts_with('.') || file_name.is_empty() {
                    continue;
                }
                if !seen_keys.insert(format!("path:{target_lower}")) {
                    continue;
                }

                let is_dir = target.is_dir();
                let ext_key = if is_dir {
                    "__dir__".to_string()
                } else {
                    target
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default()
                };
                let icon = if ext_key == "exe" {
                    file_icon_cached(&target.to_string_lossy()).unwrap_or_default()
                } else if let Some(cached) = ext_icon_cache.get(&ext_key) {
                    cached.clone()
                } else {
                    let loaded = shell_icon(&target.to_string_lossy()).unwrap_or_default();
                    ext_icon_cache.insert(ext_key, loaded.clone());
                    loaded
                };

                let display = lnk_display_name(&lnk_path).unwrap_or_else(|| file_name.to_string());
                let kind = if is_dir { "folder" } else { "file" };
                let id = format!("rec-file:{}", fnv1a_hex(&target_lower));
                out.push(RecentRecord {
                    public: StartMenuRecent {
                        id,
                        name: display,
                        detail: format_relative_time_with_offset(ts, now, offset),
                        icon,
                        kind: kind.into(),
                        timestamp: ts,
                    },
                    launch_app_id: None,
                    open_path: Some(target),
                });
                picked += 1;
            }
        }
    }

    out.sort_by(|a, b| b.public.timestamp.cmp(&a.public.timestamp));
    out.truncate(18);
    out
}

fn pins_path(root: &Path) -> PathBuf {
    root.join("start-menu-pins.json")
}

pub(crate) fn sanitize_pins(raw: Vec<StartMenuPin>) -> Vec<StartMenuPin> {
    let mut seen_apps: HashSet<String> = HashSet::new();
    let mut out: Vec<StartMenuPin> = Vec::new();
    for pin in raw {
        if out.len() >= 200 {
            break;
        }
        match pin {
            StartMenuPin::App { app_id } => {
                let clean = app_id.trim().to_string();
                if clean.is_empty() || !seen_apps.insert(clean.clone()) {
                    continue;
                }
                out.push(StartMenuPin::App { app_id: clean });
            }
            StartMenuPin::Folder { id, name, app_ids } => {
                let clean_id = id.trim().to_string();
                if clean_id.is_empty() {
                    continue;
                }
                let trimmed_name: String = name.trim().chars().take(40).collect();
                let clean_name = if trimmed_name.is_empty() {
                    "Папка".to_string()
                } else {
                    trimmed_name
                };
                let mut clean_children = Vec::new();
                for child_id in app_ids {
                    let clean_child = child_id.trim().to_string();
                    if clean_child.is_empty() || !seen_apps.insert(clean_child.clone()) {
                        continue;
                    }
                    clean_children.push(clean_child);
                }
                if clean_children.is_empty() {
                    continue;
                }
                out.push(StartMenuPin::Folder {
                    id: clean_id,
                    name: clean_name,
                    app_ids: clean_children,
                });
            }
        }
    }
    out
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.len() < 4 || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub(crate) fn seed_pins_from_blob(blob: &[u8], apps: &[AppSeedKey]) -> Vec<StartMenuPin> {
    let mut ranked: Vec<(usize, String)> = Vec::new();
    for app in apps {
        let mut best: Option<usize> = None;
        if let Some(aumid) = &app.aumid {
            let trimmed = aumid.trim();
            if trimmed.len() >= 4 {
                if let Some(pos) = find_subslice(blob, trimmed.as_bytes()) {
                    best = Some(best.map_or(pos, |cur| cur.min(pos)));
                }
                let utf16: Vec<u8> = trimmed.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
                if let Some(pos) = find_subslice(blob, &utf16) {
                    best = Some(best.map_or(pos, |cur| cur.min(pos)));
                }
            }
        }
        if let Some(lnk) = &app.lnk_filename {
            let trimmed = lnk.trim();
            if trimmed.chars().count() >= 4 {
                let utf16: Vec<u8> = trimmed.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
                if let Some(pos) = find_subslice(blob, &utf16) {
                    best = Some(best.map_or(pos, |cur| cur.min(pos)));
                }
            }
        }
        if let Some(pos) = best {
            ranked.push((pos, app.id.clone()));
        }
    }
    ranked.sort_by_key(|item| item.0);
    ranked
        .into_iter()
        .take(24)
        .map(|(_, app_id)| StartMenuPin::App { app_id })
        .collect()
}

fn seed_default_pins(apps: &[AppRecord]) -> Vec<StartMenuPin> {
    let seed_keys: Vec<AppSeedKey> = apps
        .iter()
        .map(|rec| AppSeedKey {
            id: rec.public.id.clone(),
            aumid: rec.aumid.clone(),
            lnk_filename: rec.lnk_filename.clone(),
        })
        .collect();

    let mut pins: Vec<StartMenuPin> = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let start2 = PathBuf::from(local).join(
            "Packages\\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\\LocalState\\start2.bin",
        );
        if let Ok(blob) = std::fs::read(&start2) {
            pins = seed_pins_from_blob(&blob, &seed_keys);
        }
    }

    if pins.len() < 6 {
        const PRIORITY: &[&str] = &[
            "проводник",
            "file explorer",
            "параметры",
            "settings",
            "калькулятор",
            "calculator",
            "терминал",
            "terminal",
            "блокнот",
            "notepad",
            "google chrome",
            "яндекс",
            "microsoft edge",
            "firefox",
            "vs code",
            "visual studio code",
            "cursor",
            "antigravity",
            "telegram",
            "whatsapp",
            "discord",
            "steam",
            "obs studio",
            "blender",
            "bambu studio",
            "chatgpt",
            "powertoys",
            "spotify",
            "lumen",
        ];
        let mut chosen: HashSet<String> = pins
            .iter()
            .filter_map(|p| match p {
                StartMenuPin::App { app_id } => Some(app_id.clone()),
                _ => None,
            })
            .collect();

        for token in PRIORITY {
            if pins.len() >= 18 {
                break;
            }
            if let Some(found) = apps.iter().find(|rec| {
                !chosen.contains(&rec.public.id)
                    && rec.public.name.to_lowercase().contains(token)
            }) {
                chosen.insert(found.public.id.clone());
                pins.push(StartMenuPin::App {
                    app_id: found.public.id.clone(),
                });
            }
        }
        if pins.len() < 12 {
            for rec in apps {
                if pins.len() >= 12 {
                    break;
                }
                if chosen.insert(rec.public.id.clone()) {
                    pins.push(StartMenuPin::App {
                        app_id: rec.public.id.clone(),
                    });
                }
            }
        }
    }

    sanitize_pins(pins)
}

fn load_or_seed_pins(root: &Path, apps: &[AppRecord]) -> Vec<StartMenuPin> {
    let path = pins_path(root);
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(parsed) = serde_json::from_slice::<Vec<StartMenuPin>>(&bytes) {
            return sanitize_pins(parsed);
        }
    }
    let seeded = seed_default_pins(apps);
    let _ = write_pins(root, &seeded);
    seeded
}

pub(crate) fn write_pins(root: &Path, pins: &[StartMenuPin]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(pins).map_err(|err| err.to_string())?;
    std::fs::write(pins_path(root), bytes).map_err(|err| err.to_string())
}

fn rebuild_apps_index(apps: &[AppRecord]) -> HashMap<String, usize> {
    apps.iter()
        .enumerate()
        .map(|(i, r)| (r.public.id.clone(), i))
        .collect()
}

fn rebuild_recent_index(recent: &[RecentRecord]) -> HashMap<String, usize> {
    recent
        .iter()
        .enumerate()
        .map(|(i, r)| (r.public.id.clone(), i))
        .collect()
}

pub(crate) fn get_snapshot(root: &Path, refresh: bool) -> StartMenuCatalogSnapshot {
    let already_loaded = {
        let guard = store().lock().unwrap_or_else(|e| e.into_inner());
        guard.loaded && !refresh
    };

    if !already_loaded {
        let apps = enumerate_apps();
        let apps_by_id = rebuild_apps_index(&apps);
        let recent = collect_recent(root, &apps, &apps_by_id);
        let recent_by_id = rebuild_recent_index(&recent);
        let pins = {
            let guard = store().lock().unwrap_or_else(|e| e.into_inner());
            if guard.pins_loaded {
                guard.pins.clone()
            } else {
                drop(guard);
                load_or_seed_pins(root, &apps)
            }
        };
        let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
        guard.loaded = true;
        guard.apps = apps;
        guard.apps_by_id = apps_by_id;
        guard.recent = recent;
        guard.recent_by_id = recent_by_id;
        guard.pins = pins;
        guard.pins_loaded = true;
    } else {
        let (apps, apps_by_id) = {
            let guard = store().lock().unwrap_or_else(|e| e.into_inner());
            (guard.apps.clone(), guard.apps_by_id.clone())
        };
        let recent = collect_recent(root, &apps, &apps_by_id);
        let recent_by_id = rebuild_recent_index(&recent);
        let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
        guard.recent = recent;
        guard.recent_by_id = recent_by_id;
    }

    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    StartMenuCatalogSnapshot {
        apps: guard.apps.iter().map(|r| r.public.clone()).collect(),
        pins: guard.pins.clone(),
        recent: guard.recent.iter().map(|r| r.public.clone()).collect(),
        user_name: current_user_name(),
        user_avatar: current_user_avatar(),
        user_avatar_color: current_user_avatar_color(),
        loaded: guard.loaded,
    }
}

pub(crate) fn is_loaded() -> bool {
    store().lock().unwrap_or_else(|e| e.into_inner()).loaded
}

pub(crate) fn refresh_recent_only(root: &Path) -> Vec<StartMenuRecent> {
    let (loaded, apps, apps_by_id) = {
        let guard = store().lock().unwrap_or_else(|e| e.into_inner());
        (guard.loaded, guard.apps.clone(), guard.apps_by_id.clone())
    };
    if !loaded {
        return Vec::new();
    }
    let recent = collect_recent(root, &apps, &apps_by_id);
    let recent_by_id = rebuild_recent_index(&recent);
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    guard.recent = recent;
    guard.recent_by_id = recent_by_id;
    guard.recent.iter().map(|r| r.public.clone()).collect()
}

pub(crate) fn set_pins(root: &Path, pins: Vec<StartMenuPin>) -> Result<Vec<StartMenuPin>, String> {
    let clean = sanitize_pins(pins);
    write_pins(root, &clean)?;
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    guard.pins = clean.clone();
    guard.pins_loaded = true;
    Ok(clean)
}

pub(crate) fn reset_pins(root: &Path) -> Result<Vec<StartMenuPin>, String> {
    let loaded = is_loaded();
    let apps = if loaded {
        store().lock().unwrap_or_else(|e| e.into_inner()).apps.clone()
    } else {
        get_snapshot(root, false);
        store().lock().unwrap_or_else(|e| e.into_inner()).apps.clone()
    };
    let seeded = seed_default_pins(&apps);
    write_pins(root, &seeded)?;
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    guard.pins = seeded.clone();
    guard.pins_loaded = true;
    Ok(seeded)
}

fn shell_execute(verb: &str, file: &str, params: Option<&str>) -> Result<(), String> {
    let v: Vec<u16> = verb.encode_utf16().chain(std::iter::once(0)).collect();
    let f: Vec<u16> = file.encode_utf16().chain(std::iter::once(0)).collect();
    let p: Option<Vec<u16>> = params.map(|s| s.encode_utf16().chain(std::iter::once(0)).collect());
    let p_ptr = p.as_ref().map_or(PCWSTR::null(), |buf| PCWSTR(buf.as_ptr()));
    let code = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(v.as_ptr()),
            PCWSTR(f.as_ptr()),
            p_ptr,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (code.0 as isize) <= 32 {
        return Err("Не удалось запустить приложение".into());
    }
    Ok(())
}

fn activate_aumid(aumid: &str) -> Result<(), String> {
    ensure_com_apartment();
    let wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mgr: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| e.to_string())?;
        let _pid = mgr
            .ActivateApplication(PCWSTR(wide.as_ptr()), PCWSTR::null(), AO_NONE)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn launch_app_record(root: &Path, rec: &AppRecord, as_admin: bool) -> Result<(), String> {
    unsafe {
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
    if as_admin {
        let path = rec
            .target_path
            .as_deref()
            .filter(|p| p.exists())
            .or(rec.shortcut_path.as_deref())
            .ok_or_else(|| "Это приложение нельзя запустить от имени администратора".to_string())?;
        shell_execute("runas", &path.to_string_lossy(), None)?;
        record_app_launch(root, &rec.public.id);
        return Ok(());
    }

    if let Some(aumid) = &rec.aumid {
        if activate_aumid(aumid).is_ok() {
            record_app_launch(root, &rec.public.id);
            return Ok(());
        }
    }
    if let Some(lnk) = &rec.shortcut_path {
        if shell_execute("open", &lnk.to_string_lossy(), None).is_ok() {
            record_app_launch(root, &rec.public.id);
            return Ok(());
        }
    }
    if let Some(target) = &rec.target_path {
        if shell_execute("open", &target.to_string_lossy(), None).is_ok() {
            record_app_launch(root, &rec.public.id);
            return Ok(());
        }
    }
    if let Some(aumid) = &rec.aumid {
        shell_execute(
            "open",
            "explorer.exe",
            Some(&format!("shell:AppsFolder\\{aumid}")),
        )?;
        record_app_launch(root, &rec.public.id);
        return Ok(());
    }
    Err("Не удалось запустить приложение".into())
}

pub(crate) fn launch_entry(root: &Path, id: &str, as_admin: bool) -> Result<(), String> {
    enum Target {
        App(AppRecord),
        RecentFile(PathBuf),
    }

    let target = {
        let guard = store().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&idx) = guard.apps_by_id.get(id) {
            Target::App(guard.apps[idx].clone())
        } else if let Some(&ridx) = guard.recent_by_id.get(id) {
            let rec = &guard.recent[ridx];
            if let Some(app_id) = &rec.launch_app_id {
                let &idx = guard
                    .apps_by_id
                    .get(app_id)
                    .ok_or_else(|| "Приложение не найдено".to_string())?;
                Target::App(guard.apps[idx].clone())
            } else if let Some(path) = &rec.open_path {
                Target::RecentFile(path.clone())
            } else {
                return Err("Элемент недоступен".into());
            }
        } else {
            return Err("Приложение не найдено в каталоге".into());
        }
    };

    match target {
        Target::App(rec) => launch_app_record(root, &rec, as_admin),
        Target::RecentFile(path) => {
            unsafe {
                let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
            }
            if !path.exists() {
                return Err("Файл или папка больше не существуют".into());
            }
            shell_execute("open", &path.to_string_lossy(), None)
        }
    }
}

pub(crate) fn open_location(id: &str) -> Result<(), String> {
    let path = {
        let guard = store().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&idx) = guard.apps_by_id.get(id) {
            let rec = &guard.apps[idx];
            rec.target_path
                .clone()
                .filter(|p| p.exists())
                .or_else(|| rec.shortcut_path.clone().filter(|p| p.exists()))
        } else if let Some(&ridx) = guard.recent_by_id.get(id) {
            guard.recent[ridx].open_path.clone().filter(|p| p.exists())
        } else {
            None
        }
    }
    .ok_or_else(|| "Расположение файла недоступно".to_string())?;

    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map_err(|_| "Не удалось открыть Проводник".to_string())?;
    Ok(())
}

pub(crate) fn is_allowed_quick_action(action: &str) -> bool {
    matches!(
        action,
        "explorer"
            | "downloads"
            | "documents"
            | "pictures"
            | "settings"
            | "account-settings"
            | "lock"
            | "signout"
            | "sleep"
            | "shutdown"
            | "restart"
    )
}

fn known_folder_path(folder_id: &GUID) -> Result<String, String> {
    unsafe {
        let ptr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None)
            .map_err(|_| "Папка пользователя не найдена".to_string())?;
        let text = take_pwstr(ptr);
        if text.is_empty() {
            Err("Папка пользователя не найдена".into())
        } else {
            Ok(text)
        }
    }
}

pub(crate) fn run_quick_action(action: &str) -> Result<(), String> {
    if !is_allowed_quick_action(action) {
        return Err("Неизвестное действие".into());
    }
    unsafe {
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
    match action {
        "explorer" => shell_execute("open", "explorer.exe", None),
        "downloads" => {
            let path = known_folder_path(&FOLDERID_Downloads)?;
            shell_execute("open", &path, None)
        }
        "documents" => {
            let path = known_folder_path(&FOLDERID_Documents)?;
            shell_execute("open", &path, None)
        }
        "pictures" => {
            let path = known_folder_path(&FOLDERID_Pictures)?;
            shell_execute("open", &path, None)
        }
        "settings" => shell_execute("open", "ms-settings:", None),
        "account-settings" => shell_execute("open", "ms-settings:yourinfo", None),
        "lock" => {
            if unsafe { LockWorkStation() } == 0 {
                return Err("Не удалось заблокировать экран".into());
            }
            Ok(())
        }
        "signout" => {
            if unsafe { ExitWindowsEx(EWX_LOGOFF, 0) } == 0 {
                return Err("Не удалось завершить сеанс".into());
            }
            Ok(())
        }
        "sleep" => {
            if unsafe { SetSuspendState(0, 0, 0) } == 0 {
                return Err("Не удалось перевести ПК в спящий режим".into());
            }
            Ok(())
        }
        "shutdown" => {
            std::process::Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|_| "Не удалось выключить компьютер".to_string())?;
            Ok(())
        }
        "restart" => {
            std::process::Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|_| "Не удалось перезагрузить компьютер".to_string())?;
            Ok(())
        }
        _ => Err("Неизвестное действие".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_app, format_relative_time_with_offset, hbitmap_bgra_to_rgba,
        is_allowed_quick_action, is_noise_shortcut, sanitize_pins, seed_pins_from_blob,
        AppSeedKey, StartMenuPin,
    };

    #[test]
    fn noise_filter_drops_uninstallers_docs_and_urls() {
        assert!(is_noise_shortcut("Uninstall VS Code", None));
        assert!(is_noise_shortcut("Удалить программу", None));
        assert!(is_noise_shortcut("Readme", None));
        assert!(is_noise_shortcut("Справка и поддержка", None));
        assert!(is_noise_shortcut(
            "App",
            Some(r"C:\Program Files\App\unins000.exe")
        ));
        assert!(is_noise_shortcut("Сайт проекта", Some(r"C:\app\site.url")));
        assert!(!is_noise_shortcut("Visual Studio Code", Some(r"C:\Code.exe")));
        assert!(!is_noise_shortcut("Калькулятор", None));
    }

    #[test]
    fn app_classifier_assigns_expected_categories() {
        assert_eq!(classify_app("VS Code", None, None, None).0, "dev");
        assert_eq!(classify_app("Google Chrome", None, None, None).0, "internet");
        assert_eq!(classify_app("Telegram Desktop", None, None, None).0, "social");
        assert_eq!(classify_app("Steam", None, None, None).0, "games");
        assert_eq!(classify_app("Blender", None, None, None).0, "creative");
        assert_eq!(classify_app("Spotify", None, None, None).0, "media");
        assert_eq!(classify_app("Проводник", None, None, None).0, "productivity");
        assert_eq!(classify_app("Параметры", None, None, None).0, "system");
        assert_eq!(classify_app("PowerToys", None, None, None).0, "utilities");
        assert_eq!(classify_app("Неизвестная штука", None, None, None).0, "other");
    }

    #[test]
    fn quick_action_allowlist_blocks_arbitrary_commands() {
        for ok in [
            "explorer",
            "downloads",
            "documents",
            "pictures",
            "settings",
            "account-settings",
            "lock",
            "signout",
            "sleep",
            "shutdown",
            "restart",
        ] {
            assert!(is_allowed_quick_action(ok), "{ok} should be allowed");
        }
        assert!(!is_allowed_quick_action("cmd.exe"));
        assert!(!is_allowed_quick_action("powershell"));
        assert!(!is_allowed_quick_action(""));
    }

    #[test]
    fn relative_time_formats_russian_labels() {
        let offset = 3 * 3600;
        // 2026-12-07 12:00:00 UTC => 15:00 local
        let now = 1_796_644_800u64;
        assert_eq!(
            format_relative_time_with_offset(now - 30, now, offset),
            "Только что"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 900, now, offset),
            "15 мин назад"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 7200, now, offset),
            "Сегодня, 13:00"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 86_400, now, offset),
            "Вчера"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 3 * 86_400, now, offset),
            "3 дня назад"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 5 * 86_400, now, offset),
            "5 дней назад"
        );
        assert_eq!(
            format_relative_time_with_offset(now - 14 * 86_400, now, offset),
            "23.11.2026"
        );
    }

    #[test]
    fn sanitize_pins_deduplicates_and_drops_empty_folders() {
        let raw = vec![
            StartMenuPin::App {
                app_id: "a".into(),
            },
            StartMenuPin::App {
                app_id: "a".into(),
            },
            StartMenuPin::Folder {
                id: "f1".into(),
                name: "   ".into(),
                app_ids: vec!["a".into(), "b".into(), "b".into()],
            },
            StartMenuPin::Folder {
                id: "f2".into(),
                name: "Empty".into(),
                app_ids: vec!["a".into()],
            },
        ];
        let clean = sanitize_pins(raw);
        assert_eq!(
            clean,
            vec![
                StartMenuPin::App {
                    app_id: "a".into()
                },
                StartMenuPin::Folder {
                    id: "f1".into(),
                    name: "Папка".into(),
                    app_ids: vec!["b".into()],
                },
            ]
        );
    }

    #[test]
    fn hbitmap_bgra_converter_handles_zero_alpha_and_premultiplied_alpha() {
        assert!(hbitmap_bgra_to_rgba(&[0, 0, 0, 0]).is_none());
        assert_eq!(
            hbitmap_bgra_to_rgba(&[10, 20, 30, 0]),
            Some(vec![30, 20, 10, 255])
        );
        // premultiplied 50% (a=128, rgb=(64, 32, 0)) -> (128, 64, 0, 128)
        let rgba = hbitmap_bgra_to_rgba(&[0, 32, 64, 128]).unwrap();
        assert_eq!(rgba[3], 128);
        assert!((i32::from(rgba[0]) - 128).abs() <= 1);
        assert!((i32::from(rgba[1]) - 64).abs() <= 1);
    }

    #[test]
    fn start2_blob_seeding_orders_matching_apps() {
        let mut blob = Vec::new();
        blob.extend_from_slice(b"header");
        blob.extend_from_slice(b"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
        blob.extend_from_slice(b"pad");
        let code: Vec<u8> = "Visual Studio Code.lnk"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        blob.extend_from_slice(&code);

        let apps = vec![
            AppSeedKey {
                id: "lnk:vscode".into(),
                aumid: None,
                lnk_filename: Some("Visual Studio Code.lnk".into()),
            },
            AppSeedKey {
                id: "aumid:calc".into(),
                aumid: Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()),
                lnk_filename: None,
            },
            AppSeedKey {
                id: "aumid:other".into(),
                aumid: Some("Other.App!Id".into()),
                lnk_filename: None,
            },
        ];

        let seeded = seed_pins_from_blob(&blob, &apps);
        assert_eq!(
            seeded,
            vec![
                StartMenuPin::App {
                    app_id: "aumid:calc".into()
                },
                StartMenuPin::App {
                    app_id: "lnk:vscode".into()
                },
            ]
        );
    }

    #[test]
    fn abgr_to_hex_converts_windows_accent_dword() {
        assert_eq!(super::abgr_to_hex(0xFF5C_1BD9).as_deref(), Some("#D91B5C"));
        assert_eq!(super::abgr_to_hex(0xFF76_7676).as_deref(), Some("#767676"));
        assert_eq!(super::abgr_to_hex(0x0000_0000), None);
        assert_eq!(super::abgr_to_hex(0xFF00_0000), None);
    }

    #[test]
    fn default_windows_avatar_paths_are_filtered_out() {
        assert!(super::is_default_windows_avatar_path(std::path::Path::new(
            r"C:\ProgramData\Microsoft\User Account Pictures\user-192.png"
        )));
        assert!(super::is_default_windows_avatar_path(std::path::Path::new(
            r"C:\ProgramData\Microsoft\User Account Pictures\guest.bmp"
        )));
        assert!(!super::is_default_windows_avatar_path(std::path::Path::new(
            r"C:\Users\Public\AccountPictures\S-1-5-21-1000\Image192.jpg"
        )));
    }

    #[test]
    fn accountpicture_ms_extracts_embedded_jpeg_as_png_data_url() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            64,
            48,
            image::Rgb([217, 27, 92]),
        ));
        let mut jpeg_bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg_bytes)
            .encode_image(&img)
            .expect("jpeg encode");

        let mut blob = Vec::new();
        blob.extend_from_slice(b"MSACCOUNTPICTURE_HEADER\x00\x01\x02");
        blob.extend_from_slice(&jpeg_bytes);
        blob.extend_from_slice(b"TRAILING_JUNK_0000");

        let data_url =
            super::extract_jpeg_from_accountpicture_ms(&blob).expect("extracted avatar");
        assert!(data_url.starts_with("data:image/png;base64,"));
    }
}
