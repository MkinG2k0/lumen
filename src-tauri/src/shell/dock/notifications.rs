use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockNotification {
    pub id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub arrived_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockNotificationsSnapshot {
    pub dnd: bool,
    pub items: Vec<DockNotification>,
}

static DND: AtomicBool = AtomicBool::new(false);

fn dismissed_ids() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn wpndatabase_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications")
            .join("wpndatabase.db"),
    )
}

fn unescape_xml(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
}

pub(crate) fn parse_toast_xml(xml: &str) -> (String, String) {
    let mut parts: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<text") {
        let after_tag = &rest[start + 5..];
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        if after_tag[..gt].ends_with('/') {
            rest = &after_tag[gt + 1..];
            continue;
        }
        let body = &after_tag[gt + 1..];
        let Some(end) = body.find("</text>") else {
            break;
        };
        let text = unescape_xml(body[..end].trim())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            parts.push(text);
        }
        rest = &body[end + 7..];
    }
    let title = parts.first().cloned().unwrap_or_default();
    let body = if parts.len() > 1 {
        parts[1..].join(" ")
    } else {
        String::new()
    };
    (title, body)
}

pub(crate) fn clean_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Windows".into();
    }
    let head = trimmed.split('!').next().unwrap_or(trimmed);
    let no_pfn = head.split('_').next().unwrap_or(head);
    let tail = no_pfn
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(no_pfn)
        .rsplit('.')
        .next()
        .unwrap_or(no_pfn);
    let clean = tail.trim();
    if clean.is_empty() {
        "Windows".into()
    } else {
        clean.to_string()
    }
}

fn filetime_to_unix_ms(raw: i64) -> i64 {
    // Windows FILETIME: 100ns ticks since 1601-01-01
    if raw > 116_444_736_000_000_000 {
        (raw - 116_444_736_000_000_000) / 10_000
    } else {
        raw
    }
}

fn read_wpn_toasts(dismissed: &HashSet<String>) -> Vec<DockNotification> {
    let Some(path) = wpndatabase_path() else {
        return Vec::new();
    };
    if !path.is_file() {
        return Vec::new();
    }
    let Ok(conn) = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return Vec::new();
    };
    let _ = conn.busy_timeout(Duration::from_millis(80));
    let Ok(mut stmt) = conn.prepare(
        "SELECT CAST(n.Id AS TEXT), COALESCE(h.PrimaryId, ''), COALESCE(CAST(n.Payload AS TEXT), ''), COALESCE(n.ArrivalTime, 0)
         FROM Notification n
         LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId
         WHERE n.Type = 'toast'
         ORDER BY n.ArrivalTime DESC
         LIMIT 40",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
        ))
    }) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for row in rows.flatten() {
        let (id, handler, payload, arrived) = row;
        if dismissed.contains(&id) {
            continue;
        }
        let (title, body) = parse_toast_xml(&payload);
        if title.is_empty() && body.is_empty() {
            continue;
        }
        items.push(DockNotification {
            id,
            app: clean_app_name(&handler),
            title,
            body,
            arrived_at: filetime_to_unix_ms(arrived),
        });
        if items.len() >= 20 {
            break;
        }
    }
    items
}

fn snapshot() -> DockNotificationsSnapshot {
    let dismissed = dismissed_ids()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    DockNotificationsSnapshot {
        dnd: DND.load(Ordering::SeqCst),
        items: read_wpn_toasts(&dismissed),
    }
}

#[tauri::command]
pub fn dock_notifications_list() -> DockNotificationsSnapshot {
    snapshot()
}

#[tauri::command]
pub fn dock_notification_dismiss(id: String) -> DockNotificationsSnapshot {
    {
        let mut set = dismissed_ids().lock().unwrap_or_else(|err| err.into_inner());
        set.insert(id);
    }
    snapshot()
}

#[tauri::command]
pub fn dock_notifications_clear() -> DockNotificationsSnapshot {
    let current = snapshot();
    {
        let mut set = dismissed_ids().lock().unwrap_or_else(|err| err.into_inner());
        for item in current.items {
            set.insert(item.id);
        }
    }
    DockNotificationsSnapshot {
        dnd: DND.load(Ordering::SeqCst),
        items: Vec::new(),
    }
}

#[tauri::command]
pub fn dock_dnd_set(value: bool) -> DockNotificationsSnapshot {
    DND.store(value, Ordering::SeqCst);
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::{clean_app_name, parse_toast_xml};

    #[test]
    fn parses_standard_toast_xml_and_unescapes_entities() {
        let xml = r#"<toast><visual><binding template="ToastGeneric"><text id="1">Lumen &amp; System</text><text id="2">Line &lt;1&gt;</text><text id="3">&quot;Done&quot;</text></binding></visual></toast>"#;
        let (title, body) = parse_toast_xml(xml);
        assert_eq!(title, "Lumen & System");
        assert_eq!(body, r#"Line <1> "Done""#);
    }

    #[test]
    fn handles_empty_or_malformed_toast_xml() {
        assert_eq!(parse_toast_xml(""), (String::new(), String::new()));
        assert_eq!(parse_toast_xml("<toast><visual/></toast>"), (String::new(), String::new()));
        assert_eq!(parse_toast_xml("<text>Unclosed"), (String::new(), String::new()));
    }

    #[test]
    fn cleans_notification_handler_primary_id() {
        assert_eq!(clean_app_name("Microsoft.WindowsStore_8wekyb3d8bbwe!App"), "WindowsStore");
        assert_eq!(clean_app_name("Telegram.Desktop"), "Desktop");
        assert_eq!(clean_app_name(""), "Windows");
    }
}
