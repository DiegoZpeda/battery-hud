use std::collections::HashMap;
use hidapi::HidApi;

use crate::models::{ChargeState, DeviceKind, PeripheralStatus};

const SONY_VID: u16 = 0x054C;
const DUALSENSE_PID: u16 = 0x0CE6;
const DUALSENSE_EDGE_PID: u16 = 0x0DF2;
const DUALSHOCK4_V1_PID: u16 = 0x05C4;
const DUALSHOCK4_V2_PID: u16 = 0x09CC;

fn is_sony_pad(vid: u16, pid: u16) -> Option<&'static str> {
    if vid != SONY_VID {
        return None;
    }
    match pid {
        DUALSENSE_PID => Some("DualSense Wireless Controller"),
        DUALSENSE_EDGE_PID => Some("DualSense Edge"),
        DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID => Some("DualShock 4"),
        _ => None,
    }
}

fn parse_dualsense_battery(buf: &[u8], len: usize) -> Option<(u8, ChargeState, &'static str)> {
    if len == 0 {
        return None;
    }

    // Report 0x31 (Bluetooth completo) o 0x01 (USB o BT básico)
    let (bat_byte, conn) = match buf[0] {
        0x31 if len >= 55 => (buf[54], "Bluetooth"),
        0x01 if len >= 54 => (buf[53], "USB"),
        _ => return None,
    };

    // En DualSense recién conectado por BT, buf[54] puede llegar en 0x00 hasta leer Feature 0x05
    if bat_byte == 0x00 {
        return None;
    }

    let level = bat_byte & 0x0F;
    let state_nibble = (bat_byte & 0xF0) >> 4;

    let pct = ((level.min(10) as u16) * 10).min(100) as u8;
    let charge_state = match state_nibble {
        0x0 => ChargeState::Discharging,
        0x1 => ChargeState::Charging,
        0x2 => ChargeState::Full,
        _ => ChargeState::Unknown,
    };

    let final_pct = if charge_state == ChargeState::Full {
        100
    } else {
        pct
    };

    Some((final_pct, charge_state, conn))
}

pub fn scan(api: &HidApi, cache: &mut HashMap<String, PeripheralStatus>) -> Vec<PeripheralStatus> {
    let mut found = Vec::new();
    let mut seen_ids = Vec::new();

    for dev in api.device_list() {
        let Some(default_name) = is_sony_pad(dev.vendor_id(), dev.product_id()) else {
            continue;
        };

        let id = format!(
            "sony:{:04x}:{:04x}:{}",
            dev.vendor_id(),
            dev.product_id(),
            dev.serial_number().unwrap_or("default")
        );
        if seen_ids.contains(&id) {
            continue;
        }
        seen_ids.push(id.clone());

        let name = dev
            .product_string()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_name)
            .to_string();

        let mut parsed = None;
        if let Ok(handle) = dev.open_device(api) {
            let mut buf = [0u8; 78];
            if let Ok(n) = handle.read_timeout(&mut buf, 120) {
                parsed = parse_dualsense_battery(&buf, n);
            }
            // Si aún no hay lectura válida (o llegó 0x00 sin inicializar), pedir Feature 0x05
            // para habilitar reportes extendidos 0x31 con batería real en Bluetooth
            if parsed.is_none() {
                let mut feat = [0u8; 64];
                feat[0] = 0x05;
                let _ = handle.get_feature_report(&mut feat);
                for _ in 0..3 {
                    if let Ok(n) = handle.read_timeout(&mut buf, 120) {
                        parsed = parse_dualsense_battery(&buf, n);
                        if parsed.is_some() {
                            break;
                        }
                    }
                }
            }
        }

        let status = if let Some((pct, charge_state, conn)) = parsed {
            let st = PeripheralStatus {
                id: id.clone(),
                name,
                kind: DeviceKind::Gamepad,
                battery_pct: Some(pct),
                charge_state,
                connection: conn.to_string(),
                source: "Sony HID".to_string(),
            };
            cache.insert(id, st.clone());
            st
        } else if let Some(cached) = cache.get(&id) {
            cached.clone()
        } else {
            PeripheralStatus {
                id,
                name,
                kind: DeviceKind::Gamepad,
                battery_pct: None,
                charge_state: ChargeState::Unknown,
                connection: "Bluetooth / HID".to_string(),
                source: "Sony HID (esperando reporte)".to_string(),
            }
        };

        found.push(status);
    }

    found
}
