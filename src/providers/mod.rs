pub mod dualsense;
pub mod pnp_battery;
pub mod usb_hid;
pub mod xbox;

use std::collections::HashMap;
use hidapi::HidApi;
use crate::models::PeripheralStatus;

pub fn collect_all(
    api: Option<&mut HidApi>,
    cache: &mut HashMap<String, PeripheralStatus>,
) -> Vec<PeripheralStatus> {
    let mut results = Vec::new();

    // 1. Dispositivos Windows PnP / Bluetooth con batería nativa
    results.extend(pnp_battery::scan());

    if let Some(hid) = api {
        let _ = hid.refresh_devices();

        // 2. Controles Sony DualSense / DualShock por HID
        results.extend(dualsense::scan(hid, cache));

        // 3. Periféricos inalámbricos 2.4 GHz (AJAZZ AJ159 PRO, MCHOSE V9 PRO, AULA S75 PRO)
        results.extend(usb_hid::scan(hid, &results));
    }

    // 4. Mandos Xbox vía XInput (Adaptador inalámbrico 2.4 GHz, USB o BT)
    results.extend(xbox::scan(&results));

    // Ordenar: primero los que tienen porcentaje, luego alfabéticamente
    results.sort_by(|a, b| {
        b.battery_pct
            .is_some()
            .cmp(&a.battery_pct.is_some())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    results
}
