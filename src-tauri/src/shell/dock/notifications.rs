use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const FILETIME_TICKS_PER_SEC: i64 = 10_000_000;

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
static CLEARED_UNTIL_FILETIME: AtomicI64 = AtomicI64::new(0);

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
    if raw > FILETIME_UNIX_EPOCH_TICKS {
        (raw - FILETIME_UNIX_EPOCH_TICKS) / 10_000
    } else {
        raw
    }
}

fn now_filetime() -> i64 {
    let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return FILETIME_UNIX_EPOCH_TICKS;
    };
    let secs = i64::try_from(dur.as_secs()).unwrap_or(i64::MAX / FILETIME_TICKS_PER_SEC);
    let subsec_ticks = i64::from(dur.subsec_nanos() / 100);
    secs.saturating_mul(FILETIME_TICKS_PER_SEC)
        .saturating_add(subsec_ticks)
        .saturating_add(FILETIME_UNIX_EPOCH_TICKS)
}

fn next_cleared_until(prev: i64, now_ft: i64) -> i64 {
    prev.max(now_ft)
}

fn should_include_toast(
    id: &str,
    arrived_raw: i64,
    cleared_until: i64,
    dismissed: &HashSet<String>,
) -> bool {
    if dismissed.contains(id) {
        return false;
    }
    if cleared_until > 0 && arrived_raw <= cleared_until {
        return false;
    }
    true
}

fn open_wpn_readonly() -> Option<Connection> {
    let path = wpndatabase_path()?;
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(80));
    Some(conn)
}

fn read_wpn_toasts_from_conn(
    conn: &Connection,
    dismissed: &HashSet<String>,
    cleared_until: i64,
) -> Vec<DockNotification> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT CAST(n.Id AS TEXT), COALESCE(h.PrimaryId, ''), COALESCE(CAST(n.Payload AS TEXT), ''), COALESCE(n.ArrivalTime, 0)
         FROM Notification n
         LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId
         WHERE n.Type = 'toast' AND (?1 = 0 OR COALESCE(n.ArrivalTime, 0) > ?1)
         ORDER BY n.ArrivalTime DESC
         LIMIT 200",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([cleared_until], |row| {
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
        if !should_include_toast(&id, arrived, cleared_until, dismissed) {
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

fn collect_all_toast_ids_from_conn(conn: &Connection) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT CAST(Id AS TEXT)
         FROM Notification
         WHERE Type = 'toast'",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

fn clear_with_conn(
    conn: Option<&Connection>,
    now_ft: i64,
    cleared_until: &AtomicI64,
    dismissed: &Mutex<HashSet<String>>,
) {
    let ids = conn
        .map(collect_all_toast_ids_from_conn)
        .unwrap_or_default();
    if !ids.is_empty() {
        let mut set = dismissed.lock().unwrap_or_else(|err| err.into_inner());
        for id in ids {
            set.insert(id);
        }
    }
    let prev = cleared_until.load(Ordering::SeqCst);
    let next = next_cleared_until(prev, now_ft);
    let _ = cleared_until.fetch_max(next, Ordering::SeqCst);
}

fn read_wpn_toasts(dismissed: &HashSet<String>, cleared_until: i64) -> Vec<DockNotification> {
    let Some(conn) = open_wpn_readonly() else {
        return Vec::new();
    };
    read_wpn_toasts_from_conn(&conn, dismissed, cleared_until)
}

fn snapshot() -> DockNotificationsSnapshot {
    let dismissed = dismissed_ids()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    let cleared_until = CLEARED_UNTIL_FILETIME.load(Ordering::SeqCst);
    DockNotificationsSnapshot {
        dnd: DND.load(Ordering::SeqCst),
        items: read_wpn_toasts(&dismissed, cleared_until),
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
    let conn = open_wpn_readonly();
    clear_with_conn(
        conn.as_ref(),
        now_filetime(),
        &CLEARED_UNTIL_FILETIME,
        dismissed_ids(),
    );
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
    use super::{
        clean_app_name, clear_with_conn, parse_toast_xml, read_wpn_toasts_from_conn,
        FILETIME_TICKS_PER_SEC, FILETIME_UNIX_EPOCH_TICKS,
    };
    use rusqlite::Connection;
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Mutex;

    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE NotificationHandler (RecordId INTEGER PRIMARY KEY, PrimaryId TEXT);
             CREATE TABLE Notification (Id INTEGER PRIMARY KEY, HandlerId INTEGER, Type TEXT, Payload TEXT, ArrivalTime INTEGER);
             INSERT INTO NotificationHandler (RecordId, PrimaryId) VALUES (1, 'Telegram.Desktop');",
        )
        .unwrap();
        conn
    }

    fn insert_toast(conn: &Connection, id: i64, title: &str, arrival_ft: i64) {
        let xml = format!(r#"<toast><visual><binding><text>{title}</text></binding></visual></toast>"#);
        conn.execute(
            "INSERT INTO Notification (Id, HandlerId, Type, Payload, ArrivalTime) VALUES (?1, 1, 'toast', ?2, ?3)",
            (id, xml, arrival_ft),
        )
        .unwrap();
    }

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

    #[test]
    fn single_clear_removes_all_rows_beyond_display_limit_and_keeps_new_toasts() {
        let conn = setup_test_db();
        let base_ft = FILETIME_UNIX_EPOCH_TICKS + 1_766_300_000 * FILETIME_TICKS_PER_SEC;
        for i in 1..=50 {
            insert_toast(&conn, i, &format!("Msg {i}"), base_ft + i * FILETIME_TICKS_PER_SEC);
        }

        let cleared_until = AtomicI64::new(0);
        let dismissed = Mutex::new(HashSet::new());

        let initial = read_wpn_toasts_from_conn(&conn, &dismissed.lock().unwrap(), 0);
        assert_eq!(initial.len(), 20);

        let now_ft = base_ft + 55 * FILETIME_TICKS_PER_SEC;
        clear_with_conn(Some(&conn), now_ft, &cleared_until, &dismissed);

        let after_clear = read_wpn_toasts_from_conn(
            &conn,
            &dismissed.lock().unwrap(),
            cleared_until.load(Ordering::SeqCst),
        );
        assert!(after_clear.is_empty(), "expected 0 items after single clear, got {}", after_clear.len());

        // New toast after clear should still appear.
        insert_toast(&conn, 51, "Fresh", now_ft + 5 * FILETIME_TICKS_PER_SEC);
        let after_new = read_wpn_toasts_from_conn(
            &conn,
            &dismissed.lock().unwrap(),
            cleared_until.load(Ordering::SeqCst),
        );
        assert_eq!(after_new.len(), 1);
        assert_eq!(after_new[0].title, "Fresh");
    }

    #[test]
    fn corrupt_future_timestamp_is_dismissed_without_blocking_future_toasts() {
        let conn = setup_test_db();
        let now_ft = FILETIME_UNIX_EPOCH_TICKS + 1_766_300_000 * FILETIME_TICKS_PER_SEC;
        let far_future_ft = FILETIME_UNIX_EPOCH_TICKS + 4_000_000_000 * FILETIME_TICKS_PER_SEC;
        insert_toast(&conn, 1, "CorruptFuture", far_future_ft);
        insert_toast(&conn, 2, "NormalOld", now_ft - 10 * FILETIME_TICKS_PER_SEC);

        let cleared_until = AtomicI64::new(0);
        let dismissed = Mutex::new(HashSet::new());

        clear_with_conn(Some(&conn), now_ft, &cleared_until, &dismissed);
        assert!(read_wpn_toasts_from_conn(
            &conn,
            &dismissed.lock().unwrap(),
            cleared_until.load(Ordering::SeqCst),
        )
        .is_empty());

        insert_toast(&conn, 3, "NormalNew", now_ft + 5 * FILETIME_TICKS_PER_SEC);
        let after_new = read_wpn_toasts_from_conn(
            &conn,
            &dismissed.lock().unwrap(),
            cleared_until.load(Ordering::SeqCst),
        );
        assert_eq!(after_new.len(), 1);
        assert_eq!(after_new[0].title, "NormalNew");
    }
}
