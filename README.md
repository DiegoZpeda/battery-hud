# Battery HUD

Monitor minimalista de batería para periféricos inalámbricos en **Windows**, escrito en **Rust** con ventana nativa Win32 + GDI+.

Pensado para colocarse sobre la barra de tareas (por ejemplo, junto al reloj de un segundo monitor) mostrando únicamente íconos vectoriales y porcentajes con código de color, sin depender de las pesadas aplicaciones de cada fabricante ni ocupar lugar en la barra de tareas.

---

## Características

- **Ligero (~12 MB de RAM Working Set / ~2 MB privada):** Ventana nativa Win32 sin OpenGL/Chromium.
- **Siempre visible (`HWND_TOPMOST`):** Se mantiene por encima de la barra de tareas sin robar el foco de otras ventanas.
- **Oculto de la barra de tareas (`WS_EX_TOOLWINDOW`):** No agrega íconos ni pestañas extra en la barra de tareas ni en `Alt+Tab`.
- **Redimensionamiento automático y manual:** Se adapta dinámicamente al conectar o desconectar dispositivos (creciendo hacia la izquierda para no tapar el reloj) y también permite ajustar su tamaño desde los bordes.
- **Persistencia de posición:** Guarda automáticamente su última ubicación y tamaño en `%LOCALAPPDATA%\battery-hud\window_state.txt`.
- **Colores por nivel de carga:**
  - Verde: `> 50%`
  - Amarillo: `21% – 50%`
  - Rojo: `≤ 20%`
  - Sufijo `+` cuando el dispositivo está cargando (si el protocolo lo reporta).

---

## Compatibilidad actual

### 1. Bluetooth nativo de Windows (`Windows PnP`)
Detecta automáticamente cualquier periférico Bluetooth cuyo driver exponga `DEVPKEY_Device_BatteryPercentage` a Windows:
- Audífonos / TWS Bluetooth
- Teclados y mouses Bluetooth
- Controles Bluetooth compatibles con el perfil estándar de batería

### 2. Controles PlayStation (`Sony HID`)
Lectura directa por HID (Bluetooth o USB), incluyendo estado de carga:
- **PS5 DualSense** (`VID 054C : PID 0CE6`)
- **PS5 DualSense Edge** (`VID 054C : PID 0DF2`)
- **PS4 DualShock 4** (`VID 054C : PID 05C4` / `09CC`)

### 3. Mandos Xbox (`XInput`)
Lectura nativa mediante `xinput1_4.dll` (por Adaptador Inalámbrico Xbox 2.4 GHz, Bluetooth o USB):
- **Xbox One / Xbox Series X|S / Xbox 360** (reporta niveles aproximados: `10%`, `35%`, `70%`, `100%`, según los 4 tramos estándar de XInput).

### 4. Dongles 2.4 GHz propietarios soportados
- **AJAZZ AJ159 PRO** (`VID 3151 : PID 402D`, receptor 2.4 GHz 8K)
- **MCHOSE V9 PRO** (`VID 291D : PID 385D`, receptor 2.4 GHz)

---

## Limitaciones

1. **Solo Windows:** Utiliza APIs nativas de Windows (`SetupAPI`, `User32`, `GDI+`) y no es compatible con Linux ni macOS.
2. **Dongles 2.4 GHz propietarios de otras marcas:** Los receptores USB 2.4 GHz no usan un estándar de batería de Windows. Otros teclados, mouses o audífonos 2.4 GHz (Logitech, Razer, SteelSeries, etc.) **no** mostrarán porcentaje automáticamente a menos que se agregue su `VID/PID` y protocolo HID específico en `src/providers/usb_hid.rs`.
3. **Dispositivos en reposo profundo:** Si un periférico 2.4 GHz entra en modo suspensión/apagado, el dongle deja de reportar batería hasta que el dispositivo vuelve a activarse.
4. **Conflictos exclusivos de HID:** Si el software oficial del fabricante (ej. `MCHOSE HUB` o `AJAZZ Driver`) está abierto al mismo tiempo consultando el dongle, puede haber lecturas puntuales que tarden o fallen hasta el siguiente ciclo (cada 5 segundos).
5. **Estado de carga en Windows PnP:** Algunos dispositivos Bluetooth estándar solo reportan el porcentaje a Windows, sin indicar si están cargando o descargando.
6. **Precisión en mandos Xbox (`XInput`):** La API XInput de Windows solo expone 4 niveles de carga (*Empty, Low, Medium, Full*), por lo que en adaptador 2.4 GHz se muestran como `10%`, `35%`, `70%` o `100%` (por Bluetooth puede mostrar porcentaje exacto si el driver lo reporta a Windows).
7. **Juegos en pantalla completa exclusiva:** En modo *Fullscreen Exclusive* real, Windows prioriza la superficie del juego sobre ventanas flotantes `TOPMOST` (en *Borderless Windowed* sí permanece visible).

---

## Uso

- **Mover:** Arrastra desde cualquier parte del centro de la barra.
- **Redimensionar:** Arrastra desde el borde derecho, borde inferior o la esquina inferior derecha.
- **Menú:** Haz **clic derecho** sobre la barra para **Actualizar ahora** o **Cerrar**.

---

## Compilación desde cero (Windows)

### Requisitos
- [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-gnu` con MinGW-w64 / `windres`, o toolchain MSVC).

### Comandos
```powershell
git clone https://github.com/DiegoZpeda/battery-hud.git
cd battery-hud
cargo build --release
```

El ejecutable quedará generado en:
```text
target\release\battery-hud.exe
```

---

## Estructura del proyecto

```text
battery-hud/
├── assets/
│   ├── app.rc          # Recurso Windows para embeber el ícono
│   ├── icon.ico        # Ícono multi-resolución del ejecutable
│   └── icon.png        # Ícono fuente
├── src/
│   ├── main.rs         # Ventana Win32, GDI+, timer y estado persistente
│   ├── models.rs       # Tipos de dispositivos y estado de batería
│   └── providers/
│       ├── mod.rs          # Orquestador de lectores
│       ├── pnp_battery.rs  # Lector nativo Windows PnP / Bluetooth
│       ├── dualsense.rs    # Lector HID para DualSense / DualShock 4
│       ├── usb_hid.rs      # Lectores HID 2.4 GHz (AJAZZ AJ159 PRO, MCHOSE V9 PRO)
│       └── xbox.rs         # Lector XInput para mandos Xbox
├── build.rs            # Compila el recurso .rc con windres
├── Cargo.toml
├── LICENSE
└── README.md
```

---

## Licencia

Distribuido bajo la licencia [MIT](LICENSE).
