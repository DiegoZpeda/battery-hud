#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Headset,
    Gamepad,
    Keyboard,
    Mouse,
    Other,
}

impl DeviceKind {
    pub fn infer(name: &str) -> Self {
        let lower = name.to_lowercase();
        if lower.contains("buds")
            || lower.contains("headset")
            || lower.contains("sonar")
            || lower.contains("arctis")
            || lower.contains("nova")
            || lower.contains("v9")
            || lower.contains("audio")
        {
            DeviceKind::Headset
        } else if lower.contains("dualsense")
            || lower.contains("dualshock")
            || lower.contains("controller")
            || lower.contains("xbox")
            || lower.contains("gamepad")
        {
            DeviceKind::Gamepad
        } else if lower.contains("keyboard")
            || lower.contains("atom")
            || lower.contains("teclado")
            || lower.contains("aula")
            || lower.contains("s75")
        {
            DeviceKind::Keyboard
        } else if lower.contains("mouse")
            || lower.contains("ajazz")
            || lower.contains("rival")
            || lower.contains("aerox")
        {
            DeviceKind::Mouse
        } else {
            DeviceKind::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeState {
    Discharging,
    Charging,
    Full,
    Unknown,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PeripheralStatus {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub battery_pct: Option<u8>,
    pub charge_state: ChargeState,
    pub connection: String,
    pub source: String,
}
