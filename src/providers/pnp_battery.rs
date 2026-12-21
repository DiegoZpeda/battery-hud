use std::collections::HashMap;
use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    HDEVINFO, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPKEY_NAME, DEVPROPKEY, DEVPROP_TYPE_BYTE,
};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER, INVALID_HANDLE_VALUE};
use windows_sys::core::GUID;

use crate::models::{ChargeState, DeviceKind, PeripheralStatus};

// DEVPKEY_Device_BatteryPercentage: {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, pid 2
const DEVPKEY_BATTERY_PERCENTAGE: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID {
        data1: 0x104EA319,
        data2: 0x6EE2,
        data3: 0x4701,
        data4: [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
    },
    pid: 2,
};

fn clean_bt_name(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free AG",
        " Hands-Free",
        " Stereo",
        " Avrcp Transport",
        " Transporte AVRCP",
    ] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            name = stripped.trim().to_string();
        }
    }
    name
}

unsafe fn get_string_prop(
    dev_info: HDEVINFO,
    dev_data: *const SP_DEVINFO_DATA,
    key: *const DEVPROPKEY,
) -> Option<String> {
    let mut prop_type = 0u32;
    let mut req_size = 0u32;
    SetupDiGetDevicePropertyW(
        dev_info,
        dev_data,
        key,
        &mut prop_type,
        ptr::null_mut(),
        0,
        &mut req_size,
        0,
    );
    if GetLastError() != ERROR_INSUFFICIENT_BUFFER || req_size < 2 {
        return None;
    }

    let mut buf = vec![0u8; req_size as usize];
    let ok = SetupDiGetDevicePropertyW(
        dev_info,
        dev_data,
        key,
        &mut prop_type,
        buf.as_mut_ptr(),
        req_size,
        &mut req_size,
        0,
    );
    if ok == 0 {
        return None;
    }

    let u16_slice: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    let s = String::from_utf16_lossy(&u16_slice).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn scan() -> Vec<PeripheralStatus> {
    let mut by_name: HashMap<String, PeripheralStatus> = HashMap::new();

    unsafe {
        let dev_info = SetupDiGetClassDevsW(
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if dev_info == INVALID_HANDLE_VALUE as isize {
            return Vec::new();
        }

        let mut idx = 0u32;
        loop {
            let mut dev_data: SP_DEVINFO_DATA = std::mem::zeroed();
            dev_data.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;

            if SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data) == 0 {
                break;
            }
            idx += 1;

            let mut prop_type = 0u32;
            let mut pct_buf = [0u8; 4];
            let mut req_size = 0u32;

            let ok = SetupDiGetDevicePropertyW(
                dev_info,
                &dev_data,
                &DEVPKEY_BATTERY_PERCENTAGE,
                &mut prop_type,
                pct_buf.as_mut_ptr(),
                pct_buf.len() as u32,
                &mut req_size,
                0,
            );
            if ok == 0 || req_size == 0 {
                continue;
            }

            let pct = if prop_type == DEVPROP_TYPE_BYTE || req_size == 1 {
                pct_buf[0]
            } else {
                u32::from_le_bytes(pct_buf).min(100) as u8
            };
            if pct > 100 {
                continue;
            }

            let raw_name = get_string_prop(dev_info, &dev_data, &DEVPKEY_Device_FriendlyName)
                .or_else(|| get_string_prop(dev_info, &dev_data, &DEVPKEY_NAME))
                .unwrap_or_else(|| "Dispositivo Bluetooth".to_string());

            let name = clean_bt_name(&raw_name);
            let kind = DeviceKind::infer(&name);

            by_name
                .entry(name.clone())
                .and_modify(|existing| {
                    existing.battery_pct = Some(pct);
                })
                .or_insert_with(|| PeripheralStatus {
                    id: format!("pnp:{}", name),
                    name,
                    kind,
                    battery_pct: Some(pct),
                    charge_state: ChargeState::Unknown,
                    connection: "Bluetooth".to_string(),
                    source: "Windows PnP".to_string(),
                });
        }

        SetupDiDestroyDeviceInfoList(dev_info);
    }

    by_name.into_values().collect()
}
