//! Детектор конфликтующих программ периферии (G HUB, Logi Options+, Logitech Options).

use std::collections::BTreeSet;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use super::types::ConflictingApp;

struct ConflictGroup {
    id: &'static str,
    name: &'static str,
    process_names: &'static [&'static str],
}

const GROUPS: &[ConflictGroup] = &[
    ConflictGroup {
        id: "lghub",
        name: "Logitech G HUB",
        process_names: &[
            "lghub.exe",
            "lghub_agent.exe",
            "lghub_system_tray.exe",
            "lghub_updater.exe",
        ],
    },
    ConflictGroup {
        id: "logioptionsplus",
        name: "Logi Options+",
        process_names: &[
            "logioptionsplus.exe",
            "logioptionsplus_agent.exe",
            "logioptionsplus_appbroker.exe",
            "logioptionsplus_updater.exe",
        ],
    },
    ConflictGroup {
        id: "logioptions",
        name: "Logitech Options",
        process_names: &["logioptions.exe", "logioptionsmgr.exe"],
    },
];

pub fn detect_from_names<S: AsRef<str>>(names: &[S]) -> Vec<ConflictingApp> {
    let lower_names: Vec<String> = names
        .iter()
        .map(|s| s.as_ref().trim().to_ascii_lowercase())
        .collect();

    let mut out = Vec::new();
    for group in GROUPS {
        let mut matched = BTreeSet::new();
        for name in &lower_names {
            if let Some(&canon) = group
                .process_names
                .iter()
                .find(|candidate| **candidate == name.as_str())
            {
                matched.insert(canon.to_string());
            }
        }
        if !matched.is_empty() {
            out.push(ConflictingApp {
                id: group.id.to_string(),
                name: group.name.to_string(),
                processes: matched.into_iter().collect(),
            });
        }
    }
    out
}

pub fn detect() -> Vec<ConflictingApp> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    let names: Vec<String> = sys
        .processes()
        .values()
        .map(|proc| proc.name().to_string_lossy().into_owned())
        .collect();
    detect_from_names(&names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_none_when_clean() {
        let found = detect_from_names(&["explorer.exe", "lumen.exe", "cursor.exe"]);
        assert!(found.is_empty());
    }

    #[test]
    fn detects_lghub_only() {
        let found = detect_from_names(&["lghub_agent.exe", "lghub.exe", "lghub_agent.exe"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "lghub");
        assert_eq!(found[0].name, "Logitech G HUB");
        assert_eq!(found[0].processes, vec!["lghub.exe", "lghub_agent.exe"]);
    }

    #[test]
    fn detects_options_plus_only() {
        let found = detect_from_names(&["LogiOptionsPlus_Agent.exe"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "logioptionsplus");
        assert_eq!(found[0].processes, vec!["logioptionsplus_agent.exe"]);
    }

    #[test]
    fn detects_both_case_insensitively() {
        let found = detect_from_names(&[
            "LGHUB_AGENT.EXE",
            "logioptionsplus_appbroker.exe",
            "LogiOptionsMgr.EXE",
        ]);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].id, "lghub");
        assert_eq!(found[1].id, "logioptionsplus");
        assert_eq!(found[2].id, "logioptions");
    }
}
