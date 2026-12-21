use crate::models::{ChargeState, DeviceKind, PeripheralStatus};

const BATTERY_DEVTYPE_GAMEPAD: u8 = 0x00;
const BATTERY_TYPE_DISCONNECTED: u8 = 0x00;
const BATTERY_TYPE_WIRED: u8 = 0x01;
const BATTERY_TYPE_UNKNOWN: u8 = 0xFF;

const BATTERY_LEVEL_EMPTY: u8 = 0;
const BATTERY_LEVEL_LOW: u8 = 1;
const BATTERY_LEVEL_MEDIUM: u8 = 2;
const BATTERY_LEVEL_FULL: u8 = 3;

#[repr(C)]
#[derive(Default)]
struct XInputBatteryInformation {
    battery_type: u8,
    battery_level: u8,
}

#[link(name = "xinput1_4")]
extern "system" {
    fn XInputGetBatteryInformation(
        dw_user_index: u32,
        dev_type: u8,
        p_battery_information: *mut XInputBatteryInformation,
    ) -> u32;
}

pub fn scan(already_found: &[PeripheralStatus]) -> Vec<PeripheralStatus> {
    let has_bt_xbox = already_found.iter().any(|d| {
        d.kind == DeviceKind::Gamepad && d.name.to_lowercase().contains("xbox")
    });
    if has_bt_xbox {
        return Vec::new();
    }

    let mut results = Vec::new();

    for idx in 0..4u32 {
        let mut info = XInputBatteryInformation::default();
        let res = unsafe {
            XInputGetBatteryInformation(idx, BATTERY_DEVTYPE_GAMEPAD, &mut info)
        };
        if res != 0 {
            continue;
        }
        if info.battery_type == BATTERY_TYPE_DISCONNECTED
            || info.battery_type == BATTERY_TYPE_UNKNOWN
        {
            continue;
        }

        if info.battery_type == BATTERY_TYPE_WIRED {
            results.push(PeripheralStatus {
                id: format!("xinput:{idx}"),
                name: format!("Xbox Controller #{}", idx + 1),
                kind: DeviceKind::Gamepad,
                battery_pct: Some(100),
                charge_state: ChargeState::Full,
                connection: "USB".to_string(),
                source: "XInput".to_string(),
            });
            continue;
        }

        let pct = match info.battery_level {
            BATTERY_LEVEL_EMPTY => 10,
            BATTERY_LEVEL_LOW => 35,
            BATTERY_LEVEL_MEDIUM => 70,
            BATTERY_LEVEL_FULL => 100,
            _ => continue,
        };

        results.push(PeripheralStatus {
            id: format!("xinput:{idx}"),
            name: format!("Xbox Controller #{}", idx + 1),
            kind: DeviceKind::Gamepad,
            battery_pct: Some(pct),
            charge_state: ChargeState::Discharging,
            connection: "Xbox Wireless / BT".to_string(),
            source: "XInput".to_string(),
        });
    }

    results
}
