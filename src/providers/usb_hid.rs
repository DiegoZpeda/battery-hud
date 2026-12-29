use std::collections::HashSet;
use std::thread;
use std::time::Duration;
use hidapi::HidApi;

use crate::models::{ChargeState, DeviceKind, PeripheralStatus};

const AJAZZ_VID: u16 = 0x3151;
const AJAZZ_PID: u16 = 0x402D;

const MCHOSE_VID: u16 = 0x291D;
const MCHOSE_PID: u16 = 0x385D;

const AULA_VID: u16 = 0x05AC;
const AULA_PID: u16 = 0x024F;

fn read_ajazz_aj159_pro(api: &HidApi) -> Option<PeripheralStatus> {
    let mut found_dongle = false;

    for dev in api.device_list() {
        if dev.vendor_id() != AJAZZ_VID || dev.product_id() != AJAZZ_PID {
            continue;
        }
        found_dongle = true;

        if dev.usage_page() == 0xFFFF && dev.interface_number() == 2 {
            if let Ok(handle) = dev.open_device(api) {
                let mut req = [0u8; 65];
                req[0] = 0x00;
                req[1] = 0xF7;
                if handle.send_feature_report(&req).is_ok() {
                    thread::sleep(Duration::from_millis(20));
                    let mut resp = [0u8; 65];
                    resp[0] = 0x00;
                    if let Ok(n) = handle.get_feature_report(&mut resp) {
                        if n >= 5 && resp[3] <= 100 && resp[4] == 1 {
                            return Some(PeripheralStatus {
                                id: "usb:3151:402d".to_string(),
                                name: "AJAZZ AJ159 PRO".to_string(),
                                kind: DeviceKind::Mouse,
                                battery_pct: Some(resp[3]),
                                charge_state: ChargeState::Discharging,
                                connection: "2.4 GHz 8K".to_string(),
                                source: "AJAZZ HID (0xF7)".to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    if found_dongle {
        Some(PeripheralStatus {
            id: "usb:3151:402d".to_string(),
            name: "AJAZZ AJ159 PRO".to_string(),
            kind: DeviceKind::Mouse,
            battery_pct: None,
            charge_state: ChargeState::Unknown,
            connection: "2.4 GHz 8K".to_string(),
            source: "En reposo / esperando señal".to_string(),
        })
    } else {
        None
    }
}

fn read_mchose_v9_pro(api: &HidApi) -> Option<PeripheralStatus> {
    let mut found_dongle = false;

    for dev in api.device_list() {
        if dev.vendor_id() != MCHOSE_VID || dev.product_id() != MCHOSE_PID {
            continue;
        }
        found_dongle = true;

        if dev.usage_page() == 0xFF90 {
            if let Ok(handle) = dev.open_device(api) {
                let mut req = [0u8; 64];
                req[0] = 0x55;
                req[1] = 0x65;
                req[2] = 0x01;
                if handle.write(&req).is_ok() {
                    let mut resp = [0u8; 65];
                    if let Ok(n) = handle.read_timeout(&mut resp, 200) {
                        if n >= 4 && resp[0] == 0x55 && resp[1] == 0x65 && resp[2] <= 100 {
                            let charge_state = match resp[3] {
                                0x00 | 0x01 => ChargeState::Charging,
                                0x02 => ChargeState::Discharging,
                                _ => ChargeState::Unknown,
                            };
                            return Some(PeripheralStatus {
                                id: "usb:291d:385d".to_string(),
                                name: "MCHOSE V9 PRO".to_string(),
                                kind: DeviceKind::Headset,
                                battery_pct: Some(resp[2]),
                                charge_state,
                                connection: "2.4 GHz".to_string(),
                                source: "MCHOSE HID (0x55 0x65)".to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    if found_dongle {
        Some(PeripheralStatus {
            id: "usb:291d:385d".to_string(),
            name: "MCHOSE V9 PRO".to_string(),
            kind: DeviceKind::Headset,
            battery_pct: None,
            charge_state: ChargeState::Unknown,
            connection: "2.4 GHz".to_string(),
            source: "Apagado / fuera de rango".to_string(),
        })
    } else {
        None
    }
}

fn read_aula_s75_pro(api: &HidApi) -> Option<PeripheralStatus> {
    let mut found_dongle = false;

    for dev in api.device_list() {
        if dev.vendor_id() != AULA_VID
            || dev.product_id() != AULA_PID
            || dev.usage_page() != 0xFF60
        {
            continue;
        }
        found_dongle = true;

        if let Ok(handle) = dev.open_device(api) {
            let mut req = [0u8; 33];
            req[0] = 0x00;
            req[1] = 0x20;
            req[2] = 0x01;
            req[3] = 0x00;
            req[32] = req[1..32].iter().fold(0u8, |a, &b| a.wrapping_add(b));

            if handle.write(&req).is_ok() {
                let mut resp = [0u8; 64];
                if let Ok(n) = handle.read_timeout(&mut resp, 200) {
                    if n >= 32 && resp[0] == 0x20 && resp[1] == 0x01 && resp[3] <= 100 {
                        let checksum = resp[..31].iter().fold(0u8, |a, &b| a.wrapping_add(b));
                        if resp[31] == checksum {
                            return Some(PeripheralStatus {
                                id: "usb:05ac:024f".to_string(),
                                name: "AULA S75 PRO".to_string(),
                                kind: DeviceKind::Keyboard,
                                battery_pct: Some(resp[3]),
                                charge_state: ChargeState::Discharging,
                                connection: "2.4 GHz".to_string(),
                                source: "AULA HID (0x20 0x01)".to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    if found_dongle {
        Some(PeripheralStatus {
            id: "usb:05ac:024f".to_string(),
            name: "AULA S75 PRO".to_string(),
            kind: DeviceKind::Keyboard,
            battery_pct: None,
            charge_state: ChargeState::Unknown,
            connection: "2.4 GHz".to_string(),
            source: "En reposo / esperando señal".to_string(),
        })
    } else {
        None
    }
}

pub fn scan(api: &HidApi, already_found: &[PeripheralStatus]) -> Vec<PeripheralStatus> {
    let existing_names: HashSet<String> = already_found
        .iter()
        .map(|d| d.name.to_lowercase())
        .collect();

    let mut results = Vec::new();

    if let Some(ajazz) = read_ajazz_aj159_pro(api) {
        if !existing_names.contains(&ajazz.name.to_lowercase()) {
            results.push(ajazz);
        }
    }

    if let Some(mchose) = read_mchose_v9_pro(api) {
        if !existing_names.contains(&mchose.name.to_lowercase()) {
            results.push(mchose);
        }
    }

    if let Some(aula) = read_aula_s75_pro(api) {
        if !existing_names.contains(&aula.name.to_lowercase()) {
            results.push(aula);
        }
    }

    results
}
