use std::collections::BTreeSet;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::features::rgb::model::RgbConflictApp;

struct RgbConflictGroup {
    id: &'static str,
    name: &'static str,
    processes: &'static [&'static str],
}

const GROUPS: &[RgbConflictGroup] = &[
    RgbConflictGroup {
        id: "signalrgb",
        name: "SignalRGB",
        processes: &["signalrgb.exe", "signalrgbcore.exe", "signalrgbservice.exe"],
    },
    RgbConflictGroup {
        id: "armoury_crate",
        name: "ASUS Armoury Crate / Aura",
        processes: &["lightingservice.exe", "armourycrate.service.exe"],
    },
    RgbConflictGroup {
        id: "mystic_light",
        name: "MSI Mystic Light",
        processes: &["mystic_light_service.exe", "ledkeeper2.exe"],
    },
    RgbConflictGroup {
        id: "icue",
        name: "Corsair iCUE",
        processes: &["icue.exe", "corsair.service.exe"],
    },
    RgbConflictGroup {
        id: "razer_synapse",
        name: "Razer Synapse / Chroma",
        processes: &["razer synapse 3.exe", "rzsdkservice.exe", "chromasdkserver.exe"],
    },
    RgbConflictGroup {
        id: "lconnect",
        name: "Lian Li L-Connect 3",
        processes: &["l-connect 3.exe", "l-connect-service.exe"],
    },
    RgbConflictGroup {
        id: "lghub",
        name: "Logitech G HUB",
        processes: &["lghub_agent.exe", "lghub.exe"],
    },
];

pub fn detect_rgb_conflicts_from_names<S: AsRef<str>>(names: &[S]) -> Vec<RgbConflictApp> {
    let lower: Vec<String> = names
        .iter()
        .map(|s| s.as_ref().trim().to_ascii_lowercase())
        .collect();

    let mut out = Vec::new();
    for group in GROUPS {
        let mut matched = BTreeSet::new();
        for name in &lower {
            if let Some(&canon) = group.processes.iter().find(|c| **c == name.as_str()) {
                matched.insert(canon.to_string());
            }
        }
        if !matched.is_empty() {
            out.push(RgbConflictApp {
                id: group.id.to_string(),
                name: group.name.to_string(),
                processes: matched.into_iter().collect(),
            });
        }
    }
    out
}

pub fn detect_rgb_conflicts() -> Vec<RgbConflictApp> {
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
    detect_rgb_conflicts_from_names(&names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_signalrgb_icue_and_aura_case_insensitively() {
        let found = detect_rgb_conflicts_from_names(&[
            "SignalRgb.exe",
            "LightingService.exe",
            "explorer.exe",
        ]);
        let ids: Vec<&str> = found.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.contains(&"signalrgb"));
        assert!(ids.contains(&"armoury_crate"));
    }
}
