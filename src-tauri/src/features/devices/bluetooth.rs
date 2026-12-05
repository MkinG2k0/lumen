//! PnP Bluetooth (SetupDi) сканер устройств и их заряда.

use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;

/// Same property Settings › Bluetooth shows for Hands-Free battery reports.
const BATTERY_LEVEL_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104e_a319_6ee2_4701_bd47_8ddb_f425_bbe5),
    pid: 2,
};
const CONNECTED_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da_6326_97a6_4088_9453_a192_3f57_3b29),
    pid: 15,
};
const CLASS_OF_DEVICE_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x2bd6_7d8b_8beb_48d5_87e0_6cda_3428_040a),
    pid: 4,
};
const FRIENDLY_NAME_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c_254e_df1c_4efd_8020_67d1_46a8_50e0),
    pid: 14,
};
const CATEGORY_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x78c3_4fc8_104a_4aca_9ea4_524d_5299_6e57),
    pid: 90,
};

pub(crate) struct BtNode {
    pub id: String,
    pub level: Option<u8>,
    pub connected: Option<bool>,
    pub name: Option<String>,
    pub class: Option<u32>,
    pub category: Option<String>,
}

pub(crate) fn bluetooth_nodes() -> Vec<BtNode> {
    let mut out = Vec::new();
    // Classic profiles (HFP battery) + LE devices (GATT battery, e.g. some mice).
    for enumerator in ["BTHENUM", "BTHLE"] {
        out.extend(enumerate_bt_nodes(enumerator));
    }
    out
}

fn enumerate_bt_nodes(enumerator: &str) -> Vec<BtNode> {
    let mut out = Vec::new();
    unsafe {
        let wide: Vec<u16> = format!("{enumerator}\0").encode_utf16().collect();
        let set = SetupDiGetClassDevsW(
            None,
            PCWSTR(wide.as_ptr()),
            None,
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        );
        let Ok(set) = set else {
            return out;
        };
        let mut index = 0u32;
        loop {
            let mut data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ClassGuid: GUID::zeroed(),
                DevInst: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInfo(set, index, &mut data).is_err() {
                break;
            }
            index += 1;
            let mut id = [0u16; 512];
            let mut needed = 0u32;
            if SetupDiGetDeviceInstanceIdW(set, &data, Some(&mut id), Some(&mut needed)).is_err() {
                continue;
            }
            let level =
                property_bytes(set, &data, &BATTERY_LEVEL_KEY).and_then(|b| b.first().copied());
            let connected = property_bytes(set, &data, &CONNECTED_KEY)
                .and_then(|b| b.first().map(|value| *value != 0));
            let class = property_bytes(set, &data, &CLASS_OF_DEVICE_KEY)
                .and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
            let name = property_bytes(set, &data, &FRIENDLY_NAME_KEY).map(|bytes| {
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
                    .take_while(|unit| *unit != 0)
                    .collect();
                String::from_utf16_lossy(&units)
            });
            let category = property_bytes(set, &data, &CATEGORY_KEY).and_then(|bytes| {
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|chunk| {
                        let u = u16::from_le_bytes([chunk[0], chunk[1]]);
                        if u == 0 {
                            b' ' as u16
                        } else {
                            u
                        }
                    })
                    .collect();
                let joined = String::from_utf16_lossy(&units);
                let normalized = joined.split_whitespace().collect::<Vec<_>>().join(" ");
                (!normalized.is_empty()).then_some(normalized)
            });
            let end = id.iter().position(|unit| *unit == 0).unwrap_or(id.len());
            out.push(BtNode {
                id: String::from_utf16_lossy(&id[..end]),
                level,
                connected,
                name,
                class,
                category,
            });
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

unsafe fn property_bytes(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<Vec<u8>> {
    let mut buffer = [0u8; 512];
    let mut property_type = DEVPROPTYPE(0);
    let mut size = 0u32;
    SetupDiGetDevicePropertyW(
        set,
        data,
        key,
        &mut property_type,
        Some(&mut buffer),
        Some(&mut size),
        0,
    )
    .ok()?;
    Some(buffer[..(size as usize).min(buffer.len())].to_vec())
}

pub(crate) fn node_address(id: &str) -> Option<u64> {
    device_address(id).or_else(|| address_from_profile(id))
}

pub(crate) fn device_address(id: &str) -> Option<u64> {
    let part = id.split('\\').nth(1)?;
    if part.len() != 16 || !part[..4].eq_ignore_ascii_case("DEV_") {
        return None;
    }
    u64::from_str_radix(&part[4..], 16).ok()
}

pub(crate) fn address_from_profile(id: &str) -> Option<u64> {
    let last = id.rsplit('\\').next()?;
    let mac = last.rsplit('&').next()?.split('_').next()?;
    (mac.len() == 12)
        .then(|| u64::from_str_radix(mac, 16).ok())
        .flatten()
}
