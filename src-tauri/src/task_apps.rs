//! Кнопки своего тулбара повторяют панель Windows, а не все верхние окна.
//! Закреплённые без окна остаются на месте. У браузера на иконку садится знак профиля.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use fontdue::{Font, FontSettings};
use image::{ImageEncoder, Rgba, RgbaImage};
use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker};
use windows::Win32::UI::Shell::{IShellLinkW, SHGetFileInfoW, SHFILEINFOW, SHGFI_DISPLAYNAME, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};

use crate::dock::{shell_icon, DockApp};

pub struct OpenWindow {
    pub hwnd: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
    pub exe: String,
}

impl OpenWindow {
    fn to_app(&self) -> DockApp {
        DockApp {
            hwnd: self.hwnd.clone(),
            title: self.title.clone(),
            icon: self.icon.clone(),
            active: self.active,
            launch: String::new(),
        }
    }
}

pub struct TaskLabel {
    pub name: String,
    pub running: bool,
}

pub fn arrange(open: Vec<OpenWindow>) -> Vec<DockApp> {
    let open: Vec<OpenWindow> = open.into_iter().filter(|window| !is_find_exe(&window.exe)).collect();
    let blob = taskband_favorites();
    let pins = pinned_ordered(&blob);
    let buttons = taskbar_buttons();
    let mut used = vec![false; open.len()];
    let mut rows: Vec<(usize, usize, DockApp)> = Vec::new();
    for (index, pin) in pins.iter().enumerate() {
        let rank = pin.rank.unwrap_or(1_000_000 + index);
        let avoid = buttons.as_ref().map(|list| {
            list.iter()
                .filter(|button| !pin.matches(&button.name) && !is_find_name(&button.name))
                .map(|button| button.name.clone())
                .collect::<Vec<_>>()
        });
        let app = take_best(&pin.names, pin.target.as_deref(), avoid.as_deref().unwrap_or(&[]), &open, &mut used)
            .map(|slot| open[slot].to_app())
            .unwrap_or_else(|| pin.to_app());
        rows.push((rank, index, app));
    }
    if let Some(buttons) = buttons {
        for (index, button) in buttons.into_iter().enumerate() {
            if is_find_name(&button.name) || pins.iter().any(|pin| pin.matches(&button.name)) {
                continue;
            }
            if !button.running && pin_rank(&blob, &button.name).is_none() {
                continue;
            }
            let Some(slot) = take_best(&[button.name.clone()], None, &[], &open, &mut used) else {
                continue;
            };
            let rank = pin_rank(&blob, &button.name).unwrap_or(2_000_000 + index);
            rows.push((rank, 1_000 + index, open[slot].to_app()));
        }
    } else {
        for (index, window) in open.iter().enumerate() {
            if used[index] {
                continue;
            }
            rows.push((3_000_000 + index, index, window.to_app()));
        }
    }
    rows.sort_by_key(|row| (row.0, row.1));
    rows.into_iter().map(|row| row.2).collect()
}

fn take_best(
    names: &[String],
    target: Option<&str>,
    avoid: &[String],
    open: &[OpenWindow],
    used: &mut [bool],
) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (index, window) in open.iter().enumerate() {
        if used[index] {
            continue;
        }
        let score = bind_score(names, target, avoid, window);
        if score < 50 {
            continue;
        }
        if best.is_none_or(|current| score > current.0) {
            best = Some((score, index));
        }
    }
    let slot = best.map(|pair| pair.1)?;
    used[slot] = true;
    Some(slot)
}

fn bind_score(names: &[String], target: Option<&str>, avoid: &[String], window: &OpenWindow) -> i32 {
    let mut score = names
        .iter()
        .map(|name| match_score(name, &window.title, &window.exe))
        .max()
        .unwrap_or(0);
    if let Some(target) = target {
        if paths_eq(target, &window.exe) {
            score += 120;
        } else if stems_eq(target, &window.exe) {
            score += 70;
        }
    }
    if avoid
        .iter()
        .any(|label| match_score(label, &window.title, &window.exe) >= 100)
    {
        score -= 80;
    }
    score
}

fn paths_eq(left: &str, right: &str) -> bool {
    !left.is_empty() && left.eq_ignore_ascii_case(right)
}

fn stems_eq(left: &str, right: &str) -> bool {
    let left = stem_of(left);
    let right = stem_of(right);
    left.len() >= 4 && left == right
}

fn stem_of(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_lowercase()
}

pub fn with_profile_badge(icon: &str, title: &str) -> String {
    let Some(token) = profile_token(title) else {
        return icon.to_string();
    };
    let token_key = token.to_lowercase();
    let Some(profile) = profile_index()
        .into_iter()
        .find(|item| item.names.iter().any(|name| name == &token_key))
    else {
        return icon.to_string();
    };
    let key = format!("{token_key}:{}", icon.len());
    {
        let cache = badge_cache().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let stamped = draw_badge(icon, &token, profile.picture.as_deref()).unwrap_or_else(|| icon.to_string());
    let mut cache = badge_cache().lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() > 48 {
        cache.clear();
    }
    cache.insert(key, stamped.clone());
    stamped
}

pub fn is_find_name(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "поиск" | "search" | "find" | "найти" | "type here to search" | "введите здесь текст для поиска"
    )
}

fn is_find_exe(path: &str) -> bool {
    let path = path.to_lowercase();
    path.contains("searchhost") || path.contains("searchapp") || path.contains("searchui")
}

pub fn parse_task_button(raw: &str) -> TaskLabel {
    let raw = raw.trim();
    let running = raw.contains("запущен") || raw.to_lowercase().contains("running window");
    let mut name = raw.to_string();
    for prefix in ["Приложение ", "Application "] {
        if let Some(rest) = name.strip_prefix(prefix) {
            name = rest.to_string();
        }
    }
    for sep in [" —", " –", " - "] {
        if let Some(idx) = name.find(sep) {
            let tail = &name[idx..];
            let tail_l = tail.to_lowercase();
            if tail.contains("запущ")
                || tail.contains("закреп")
                || tail_l.contains("running")
                || tail_l.contains("pinned")
            {
                name = name[..idx].trim().to_string();
                break;
            }
        }
    }
    for suffix in [" закреплено", " pinned"] {
        if let Some(rest) = name.strip_suffix(suffix) {
            name = rest.trim().to_string();
        }
    }
    TaskLabel { name, running }
}

pub fn profile_token(title: &str) -> Option<String> {
    let lower = title.to_lowercase();
    let marker = ["профиль ", "profile "]
        .into_iter()
        .find_map(|item| lower.find(item).map(|idx| (idx, item.len())))?;
    let rest = title[marker.0 + marker.1..].trim();
    let end = rest
        .find(['—', '–', '-', ','])
        .unwrap_or(rest.len());
    let name = rest[..end].trim().trim_matches(|ch: char| ch == '"' || ch == '«' || ch == '»');
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

pub fn match_score(label: &str, title: &str, exe: &str) -> i32 {
    let label_l = label.to_lowercase();
    let title_l = title.to_lowercase();
    let stem = exe
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    let stem = stem.trim_end_matches(".exe").to_string();
    let mut score = 0;
    if !stem.is_empty() && stem.len() >= 4 && label_l.contains(&stem) {
        score += 50;
    }
    if shell_name(&label_l) && stem == "explorer" {
        score += 80;
    }
    if let Some(token) = profile_token(title) {
        if label_l.contains(&token.to_lowercase()) {
            score += 100;
        }
    }
    if !label_l.is_empty() && title_l.contains(&label_l) {
        score += 40;
    }
    if label_l.contains("yandex") && exe.to_lowercase().contains("yandex") {
        score += 20;
    }
    score
}

fn shell_name(label: &str) -> bool {
    matches!(label, "проводник" | "file explorer" | "explorer")
}

fn same_app(button: &str, candidate: &str) -> bool {
    let left = names_of(button);
    let right = names_of(candidate);
    left.iter().any(|item| right.iter().any(|other| item == other))
}

fn names_of(name: &str) -> Vec<String> {
    let name = name.to_lowercase();
    let mut out = vec![name.clone()];
    if shell_name(&name) {
        out.extend(["проводник".into(), "file explorer".into(), "explorer".into()]);
    }
    out
}

struct Pin {
    id: String,
    path: String,
    icon: String,
    title: String,
    names: Vec<String>,
    target: Option<String>,
    rank: Option<usize>,
}

impl Pin {
    fn matches(&self, button: &str) -> bool {
        self.names.iter().any(|name| same_app(button, name))
    }

    fn to_app(&self) -> DockApp {
        DockApp {
            hwnd: format!("pin:{}", self.id),
            title: self.title.clone(),
            icon: self.icon.clone(),
            active: false,
            launch: self.path.clone(),
        }
    }
}

/// Закреплённые ярлыки панели Windows. Порядок — как в реестре Taskband, не как в папке.
fn pinned_ordered(blob: &[u8]) -> Vec<Pin> {
    let mut dir = dirs_appdata();
    dir.push("Microsoft");
    dir.push("Internet Explorer");
    dir.push("Quick Launch");
    dir.push("User Pinned");
    dir.push("TaskBar");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut pins = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("lnk") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let display = display_name(&path).unwrap_or_else(|| id.to_string());
        let icon = shell_icon(&path.to_string_lossy()).unwrap_or_default();
        let names = {
            let mut names = names_of(&display);
            names.extend(names_of(id));
            names
        };
        let rank = pin_rank(blob, &display).or_else(|| pin_rank(blob, id));
        pins.push(Pin {
            title: display,
            names,
            id: id.to_string(),
            path: path.to_string_lossy().into_owned(),
            icon,
            target: link_target(&path),
            rank,
        });
    }
    pins.sort_by(|left, right| {
        left.rank
            .unwrap_or(usize::MAX)
            .cmp(&right.rank.unwrap_or(usize::MAX))
            .then(left.id.cmp(&right.id))
    });
    pins
}

/// Первое вхождение имени в бинарном списке закреплений Windows. Меньше — левее на панели.
pub fn pin_rank(blob: &[u8], name: &str) -> Option<usize> {
    let name = name.trim();
    if name.chars().count() < 3 {
        return None;
    }
    let needle: Vec<u8> = name.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
    if needle.len() < 6 || blob.len() < needle.len() {
        return None;
    }
    blob.windows(needle.len()).position(|window| window == needle.as_slice())
}

fn taskband_favorites() -> Vec<u8> {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband"),
            Some(0),
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return Vec::new();
        }
        let mut size = 0u32;
        let _ = RegQueryValueExW(
            key,
            windows::core::w!("Favorites"),
            None,
            None,
            None,
            Some(&mut size),
        );
        let mut buf = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            windows::core::w!("Favorites"),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if status.is_err() {
            return Vec::new();
        }
        buf.truncate(size as usize);
        buf
    }
}

fn link_target(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(windows::core::PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let end = buf.iter().position(|unit| *unit == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

fn dirs_appdata() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn display_name(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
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
            .position(|unit| *unit == 0)
            .unwrap_or(info.szDisplayName.len());
        let name = String::from_utf16_lossy(&info.szDisplayName[..end]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

/// Сырое дерево: кнопки XAML-панели не видны в обычном обходе.
fn taskbar_buttons() -> Option<Vec<TaskLabel>> {
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        let tray = FindWindowW(windows::core::w!("Shell_TrayWnd"), None).ok()?;
        let walker = uia.RawViewWalker().ok()?;
        let mut buttons = Vec::new();
        if let Ok(root) = uia.ElementFromHandle(tray) {
            collect_buttons(&walker, &root, 0, &mut buttons);
        }
        if buttons.is_empty() {
            if let Ok(host) = FindWindowExW(
                Some(tray),
                None,
                windows::core::w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                None,
            ) {
                if let Ok(root) = uia.ElementFromHandle(host) {
                    collect_buttons(&walker, &root, 0, &mut buttons);
                }
            }
        }
        (!buttons.is_empty()).then_some(buttons)
    }
}

fn collect_buttons(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    depth: u32,
    buttons: &mut Vec<TaskLabel>,
) {
    if depth > 8 || buttons.len() >= 32 {
        return;
    }
    unsafe {
        let mut child = walker.GetFirstChildElement(element).ok();
        let mut seen = 0u32;
        while let Some(node) = child {
            seen += 1;
            if seen > 80 {
                break;
            }
            let class = node
                .CurrentClassName()
                .map(|value| value.to_string())
                .unwrap_or_default();
            if class == "Taskbar.TaskListButtonAutomationPeer" {
                if let Ok(name) = node.CurrentName() {
                    let text = name.to_string();
                    if !text.trim().is_empty() {
                        buttons.push(parse_task_button(&text));
                    }
                }
            } else {
                collect_buttons(walker, &node, depth + 1, buttons);
            }
            child = walker.GetNextSiblingElement(&node).ok();
        }
    }
}

#[derive(Clone)]
struct ProfileHit {
    names: Vec<String>,
    picture: Option<PathBuf>,
}

fn profile_index() -> Vec<ProfileHit> {
    let slot = profile_slot();
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    let fresh = guard
        .1
        .is_some_and(|at| at.elapsed() < Duration::from_secs(120));
    if !fresh {
        guard.0 = load_profiles();
        guard.1 = Some(Instant::now());
    }
    guard.0.clone()
}

fn profile_slot() -> &'static Mutex<(Vec<ProfileHit>, Option<Instant>)> {
    static SLOT: OnceLock<Mutex<(Vec<ProfileHit>, Option<Instant>)>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new((Vec::new(), None)))
}

fn load_profiles() -> Vec<ProfileHit> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let local = PathBuf::from(local);
    let roots = [
        local.join(r"Yandex\YandexBrowser\User Data"),
        local.join(r"Google\Chrome\User Data"),
        local.join(r"Microsoft\Edge\User Data"),
    ];
    let mut hits = Vec::new();
    for root in roots {
        let Ok(text) = std::fs::read_to_string(root.join("Local State")) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(cache) = value
            .get("profile")
            .and_then(|item| item.get("info_cache"))
            .and_then(|item| item.as_object())
        else {
            continue;
        };
        for (folder, info) in cache {
            let mut names = Vec::new();
            for key in ["name", "shortcut_name", "gaia_given_name", "gaia_name"] {
                if let Some(name) = info.get(key).and_then(|item| item.as_str()) {
                    let name = name.trim().to_lowercase();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            if names.is_empty() {
                continue;
            }
            let named = info
                .get("gaia_picture_file_name")
                .and_then(|item| item.as_str())
                .unwrap_or("")
                .trim();
            let mut picture = None;
            let folder_path = root.join(folder);
            if !named.is_empty() {
                let path = folder_path.join(named);
                if path.is_file() {
                    picture = Some(path);
                }
            }
            if picture.is_none() {
                for file in ["Yandex Profile Picture.png", "Google Profile Picture.png"] {
                    let path = folder_path.join(file);
                    if path.is_file() {
                        picture = Some(path);
                        break;
                    }
                }
            }
            hits.push(ProfileHit { names, picture });
        }
    }
    hits
}

fn badge_cache() -> &'static Mutex<std::collections::HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn draw_badge(icon: &str, token: &str, picture: Option<&Path>) -> Option<String> {
    let mut canvas = decode_png_url(icon)?;
    let size = canvas.width().min(canvas.height());
    if size < 16 {
        return None;
    }
    let badge = (size * 36 / 100).clamp(12, size / 2);
    let margin = (size / 28).max(1);
    let left = size - badge - margin;
    let top = size - badge - margin;
    let photo = picture.and_then(|path| {
        let bytes = std::fs::read(path).ok()?;
        image::load_from_memory(&bytes).ok().map(|image| image.to_rgba8())
    });
    paint_badge(&mut canvas, left, top, badge, photo.as_ref(), token);
    encode_png(&canvas)
}

fn paint_badge(
    canvas: &mut RgbaImage,
    left: u32,
    top: u32,
    badge: u32,
    photo: Option<&RgbaImage>,
    token: &str,
) {
    let radius = badge as f32 / 2.0;
    let center = radius - 0.5;
    let color = badge_color(token);
    let letter = token.chars().next().unwrap_or('•');
    let glyph = raster_letter(letter, (badge as f32 * 0.62).max(8.0));
    for y in 0..badge {
        for x in 0..badge {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > radius {
                continue;
            }
            let px = left + x;
            let py = top + y;
            if px >= canvas.width() || py >= canvas.height() {
                continue;
            }
            let pixel = if dist > radius - 1.6 {
                Rgba([255, 255, 255, 230])
            } else if let Some(photo) = photo {
                sample_circle(photo, x, y, badge)
            } else if let Some((gw, gh, _xmin, ymin, bitmap)) = glyph.as_ref() {
                let lx = x as i32 - (badge as i32 - *gw as i32) / 2;
                let ly = y as i32 - (badge as i32 - *gh as i32) / 2 - *ymin / 2;
                let cover = if lx >= 0 && ly >= 0 && (lx as u32) < *gw && (ly as u32) < *gh {
                    bitmap[(ly as u32 * *gw + lx as u32) as usize]
                } else {
                    0
                };
                if cover > 40 {
                    Rgba([255, 255, 255, 255])
                } else {
                    Rgba([color[0], color[1], color[2], 255])
                }
            } else {
                Rgba([color[0], color[1], color[2], 255])
            };
            canvas.put_pixel(px, py, pixel);
        }
    }
}

fn sample_circle(photo: &RgbaImage, x: u32, y: u32, badge: u32) -> Rgba<u8> {
    let sx = (x as u64 * photo.width() as u64 / badge as u64).min(photo.width().saturating_sub(1) as u64);
    let sy = (y as u64 * photo.height() as u64 / badge as u64).min(photo.height().saturating_sub(1) as u64);
    *photo.get_pixel(sx as u32, sy as u32)
}

fn badge_color(token: &str) -> [u8; 3] {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in token.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    [
        70 + (hash as u8 % 140),
        70 + ((hash >> 8) as u8 % 140),
        70 + ((hash >> 16) as u8 % 140),
    ]
}

fn raster_letter(letter: char, px: f32) -> Option<(u32, u32, i32, i32, Vec<u8>)> {
    let font = ui_font()?;
    let (metrics, bitmap) = font.rasterize(letter, px);
    if metrics.width == 0 || bitmap.is_empty() {
        return None;
    }
    Some((
        metrics.width as u32,
        metrics.height as u32,
        metrics.xmin,
        metrics.ymin,
        bitmap,
    ))
}

fn ui_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"))
            .ok()?;
        Font::from_bytes(bytes, FontSettings::default()).ok()
    })
    .as_ref()
}

fn decode_png_url(url: &str) -> Option<RgbaImage> {
    let (_, data) = url.split_once(',')?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    image::load_from_memory(&bytes).ok().map(|image| image.to_rgba8())
}

fn encode_png(image: &RgbaImage) -> Option<String> {
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    ))
}

#[cfg(test)]
mod tests {
    use super::{is_find_name, match_score, parse_task_button, pin_rank, profile_token, same_app};

    #[test]
    fn taskbar_caption_keeps_the_app_name() {
        let alice = parse_task_button(
            "Приложение Yandex with voice assistant Alice —1 запущенное окно закреплено",
        );
        assert_eq!(alice.name, "Yandex with voice assistant Alice");
        assert!(alice.running);
        let explorer = parse_task_button("Приложение Проводник закреплено");
        assert_eq!(explorer.name, "Проводник");
        assert!(!explorer.running);
        let mut blob = Vec::new();
        for name in ["Yandex", "File Explorer", "Obsidian"] {
            blob.extend_from_slice(&[0, 0, 0, 0]);
            blob.extend(name.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
        }
        let mut ranked = ["Obsidian", "Yandex", "File Explorer", "Новая папка"];
        ranked.sort_by_key(|name| pin_rank(&blob, name).unwrap_or(usize::MAX));
        assert_eq!(ranked, ["Yandex", "File Explorer", "Obsidian", "Новая папка"]);
        assert!(is_find_name(&parse_task_button("Поиск").name));
        assert!(is_find_name("Search"));
        assert!(!is_find_name("Yandex"));
        let user = parse_task_button("Пользователь - Yandex —1 запущенное окно");
        assert_eq!(user.name, "Пользователь - Yandex");
        assert!(user.running);
    }

    #[test]
    fn profile_name_comes_from_the_window_title() {
        assert_eq!(
            profile_token("Usage · Grok Dashboard, профиль Пользователь — Яндекс Браузер").as_deref(),
            Some("Пользователь")
        );
        assert_eq!(
            profile_token("YouTube, группа 🏠, профиль МК — Яндекс Браузер").as_deref(),
            Some("МК")
        );
        assert!(profile_token("Telegram").is_none());
    }

    #[test]
    fn running_buttons_prefer_the_matching_window() {
        let user = match_score(
            "Пользователь - Yandex",
            "Usage, профиль Пользователь — Яндекс Браузер",
            r"C:\Yandex\YandexBrowser\Application\browser.exe",
        );
        let other = match_score(
            "Пользователь - Yandex",
            "YouTube, профиль МК — Яндекс Браузер",
            r"C:\Yandex\YandexBrowser\Application\browser.exe",
        );
        assert!(user > other);
        assert!(
            match_score("Проводник", "Этот компьютер", r"C:\Windows\explorer.exe") >= 80
        );
        assert!(same_app("Проводник", "File Explorer"));
        assert!(match_score("Cursor", "Grok Build Agents", r"C:\cursor\Cursor.exe") >= 50);
    }
}
