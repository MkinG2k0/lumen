//! Системный Snap Windows: `SPI_SETWINARRANGING` через `SystemParametersInfoW`.
//! Ключи `Explorer\Advanced` (`EnableSnapBar` и т.д.) не трогаем — `explorer.exe` их не
//! перечитывает без перезапуска. Несмотря на опечатку в документации MSDN (где указан `pvParam`),
//! реальный `win32k` в Windows читает флаг из `uiParam`, а `pvParam` игнорирует; поэтому ставим
//! через `uiParam`, сверяем через `SPI_GETWINARRANGING` и при расхождении делаем fallback на `pvParam`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETWINARRANGING,
    SPI_SETWINARRANGING, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use crate::shell::guardian::{self, BootPlan};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static OWNED_BY_ME: AtomicBool = AtomicBool::new(false);

fn marker_path(root: &Path) -> PathBuf {
    root.join("win-snap-disabled")
}

fn spi_ui_param(enabled: bool) -> u32 {
    u32::from(enabled)
}

fn spi_pv_param(enabled: bool) -> Option<*mut c_void> {
    enabled.then_some(1usize as *mut c_void)
}

pub fn is_windows_snap_enabled() -> Option<bool> {
    let mut val: i32 = 0;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWINARRANGING,
            0,
            Some((&mut val as *mut i32).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    Some(val != 0)
}

pub fn set_windows_snap_enabled(enabled: bool) -> Result<(), String> {
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    unsafe {
        SystemParametersInfoW(SPI_SETWINARRANGING, spi_ui_param(enabled), None, flags).map_err(
            |err| format!("SystemParametersInfoW(SPI_SETWINARRANGING) не сработал: {err}"),
        )?;
    }
    if is_windows_snap_enabled().is_some_and(|actual| actual != enabled) {
        unsafe {
            SystemParametersInfoW(SPI_SETWINARRANGING, 0, spi_pv_param(enabled), flags).map_err(
                |err| {
                    format!(
                        "SystemParametersInfoW(SPI_SETWINARRANGING fallback) не сработал: {err}"
                    )
                },
            )?;
        }
    }
    if is_windows_snap_enabled().is_some_and(|actual| actual != enabled) {
        return Err(format!(
            "SPI_SETWINARRANGING({enabled}) не изменил состояние системы"
        ));
    }
    Ok(())
}

fn set_disabled_inner(root: &Path, disabled: bool, force_own: bool) -> Result<(), String> {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    if !disabled {
        let owned = OWNED_BY_ME.load(Ordering::SeqCst);
        let marker_mine = guardian::read_owner(&path) == Some(std::process::id());
        if !owned && !marker_mine {
            return Ok(());
        }
        set_windows_snap_enabled(true)?;
        OWNED_BY_ME.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(&path);
        crate::core::debug::note("info", "windows snap: возвращён");
        return Ok(());
    }

    if !force_own && OWNED_BY_ME.load(Ordering::SeqCst) {
        return set_windows_snap_enabled(false);
    }
    if !force_own && is_windows_snap_enabled() == Some(false) {
        crate::core::debug::note("info", "windows snap: уже выключен системой, не трогаем");
        return Ok(());
    }
    if let Err(err) = std::fs::write(&path, std::process::id().to_string()) {
        return Err(format!("Не удалось запомнить состояние Snap Windows: {err}"));
    }
    OWNED_BY_ME.store(true, Ordering::SeqCst);
    if let Err(err) = set_windows_snap_enabled(false) {
        OWNED_BY_ME.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(&path);
        return Err(err);
    }
    crate::core::debug::note("info", "windows snap: выключен");
    guardian::ensure_guardian(root);
    Ok(())
}

pub fn set_disabled(root: &Path, disabled: bool) -> Result<(), String> {
    set_disabled_inner(root, disabled, false)
}

pub fn sync(root: &Path, zones_active: bool) {
    if let Err(err) = set_disabled(root, zones_active) {
        crate::core::debug::note("error", format!("windows snap: {err}"));
    }
}

pub fn boot(root: &Path, zones_active: bool) {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    let owner = guardian::read_owner(&path);
    let other_owns =
        owner.is_some_and(|pid| pid != std::process::id() && guardian::process_alive(pid));
    match guardian::boot_plan(other_owns, owner.is_some(), zones_active) {
        BootPlan::Leave => {}
        BootPlan::Restore => match set_windows_snap_enabled(true) {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                crate::core::debug::note("info", "windows snap: возвращён на старте");
            }
            Err(err) => crate::core::debug::note("error", format!("windows snap: {err}")),
        },
        BootPlan::Apply => sync(root, true),
        BootPlan::RestoreThenApply => {
            let _ = std::fs::remove_file(&path);
            if let Err(err) = set_disabled_inner(root, true, true) {
                crate::core::debug::note("error", format!("windows snap: {err}"));
            }
        }
    }
}

pub fn restore_on_exit() {
    let owned = OWNED_BY_ME.load(Ordering::SeqCst);
    let marker_mine = ROOT
        .get()
        .is_some_and(|root| guardian::read_owner(&marker_path(root)) == Some(std::process::id()));
    if !owned && !marker_mine {
        return;
    }
    if set_windows_snap_enabled(true).is_ok() {
        OWNED_BY_ME.store(false, Ordering::SeqCst);
        if let Some(root) = ROOT.get() {
            let _ = std::fs::remove_file(marker_path(root));
        }
    }
}

pub fn restore_for_dead_owner(root: &Path, pid: u32) {
    let path = marker_path(root);
    if guardian::read_owner(&path) == Some(pid) && set_windows_snap_enabled(true).is_ok() {
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod tests {
    use super::{spi_pv_param, spi_ui_param};

    #[test]
    fn spi_params_encode_boolean_for_ui_and_pv_fallback() {
        assert_eq!(spi_ui_param(false), 0);
        assert_eq!(spi_ui_param(true), 1);
        assert_eq!(spi_pv_param(false), None);
        assert_eq!(spi_pv_param(true), Some(1usize as *mut std::ffi::c_void));
    }
}
