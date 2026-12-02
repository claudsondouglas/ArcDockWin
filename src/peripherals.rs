//! Bateria dos periféricos Bluetooth conectados (mouse, fones, teclado), para o módulo
//! "Periféricos" da barra do topo. Ideia do fork de GustavoFFranco, refeita mais enxuta:
//! a leitura roda numa thread, a cada 2 minutos e só com o módulo ligado.
//!
//! A porcentagem vem da propriedade que a pilha Bluetooth do Windows mantém (inclusive para
//! fones clássicos, pelo HFP) e, nos aparelhos LE, do serviço de bateria (GATT 0x180F).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Devices::Bluetooth::GenericAttributeProfile::GattCommunicationStatus;
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{DEVPROP_TYPE_BYTE, DEVPROPTYPE};
use windows::Win32::Foundation::{DEVPROPKEY, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{GUID, PCWSTR, w};

use crate::bluetooth::{self, G_HEADPHONE, G_KEYBOARD, G_MOUSE, uuid16};
use crate::i18n::tr;
use crate::panel::{Event, PanelContent, Widget};

/// Leitura nova pronta (a topbar refaz as barras).
pub const WM_PERIPHERALS: u32 = WM_APP + 33;

const BATTERY_SERVICE: GUID = uuid16(0x180F);
const BATTERY_LEVEL: GUID = uuid16(0x2A19);
/// Propriedade da pilha Bluetooth do Windows com a carga (0..100).
const WINDOWS_BATTERY: DEVPROPKEY =
    DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// Glifo da Segoe Fluent Icons (mouse, fone, teclado ou Bluetooth).
    pub glyph: u16,
    pub percent: Option<u8>,
}

static BUSY: AtomicBool = AtomicBool::new(false);
static DEVICES: Mutex<Vec<Device>> = Mutex::new(Vec::new());

/// Última leitura: só os aparelhos que informam a bateria.
pub fn devices() -> Vec<Device> {
    DEVICES.lock().map(|d| d.clone()).unwrap_or_default()
}

/// Lê de novo numa thread; ao terminar, avisa `hwnd` com [`WM_PERIPHERALS`] se mudou algo.
pub fn refresh(hwnd: HWND) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let hwnd = hwnd.0 as isize;
    let spawned = std::thread::Builder::new().name("perifericos".into()).spawn(move || {
        bluetooth::mta();
        let now: Vec<Device> = load().into_iter().filter(|d| d.percent.is_some()).collect();
        let changed = DEVICES.lock().map(|mut d| std::mem::replace(&mut *d, now.clone()) != now).unwrap_or(false);
        BUSY.store(false, Ordering::Release);
        if changed {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_PERIPHERALS, WPARAM(0), LPARAM(0));
            }
        }
    });
    if spawned.is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

/// Módulo desligado: esquece a leitura (nada fica na memória nem na barra).
pub fn clear() {
    if let Ok(mut d) = DEVICES.lock() {
        d.clear();
    }
}

fn kind_glyph(g: u16) -> u16 {
    if [G_MOUSE, G_HEADPHONE, G_KEYBOARD].contains(&g) { g } else { 0xE702 }
}

fn load() -> Vec<Device> {
    let connected = BluetoothConnectionStatus::Connected;
    let mut found: BTreeMap<u64, Device> = BTreeMap::new();
    let mut le = Vec::new();
    for info in bluetooth::find_all(BluetoothDevice::GetDeviceSelectorFromConnectionStatus(connected)) {
        let Ok(d) = info.Id().and_then(|id| BluetoothDevice::FromIdAsync(&id)).and_then(|op| op.join()) else { continue };
        let Ok(addr) = d.BluetoothAddress() else { continue };
        if addr == 0 || d.ConnectionStatus() != Ok(connected) {
            continue;
        }
        let name = d.Name().or_else(|_| info.Name()).map(|n| n.to_string()).unwrap_or_default();
        let (g, _) = bluetooth::classic_glyph(d.ClassOfDevice().and_then(|c| c.RawValue()).unwrap_or(0));
        found.insert(addr, Device { name, glyph: kind_glyph(g), percent: None });
    }
    for info in bluetooth::find_all(BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(connected)) {
        let Ok(d) = info.Id().and_then(|id| BluetoothLEDevice::FromIdAsync(&id)).and_then(|op| op.join()) else { continue };
        let Ok(addr) = d.BluetoothAddress() else { continue };
        if addr == 0 || d.ConnectionStatus() != Ok(connected) {
            continue;
        }
        let g = kind_glyph(bluetooth::le_glyph(d.Appearance().and_then(|a| a.RawValue()).unwrap_or(0)));
        let name = d.Name().or_else(|_| info.Name()).map(|n| n.to_string()).unwrap_or_default();
        let e = found.entry(addr).or_insert_with(|| Device { name: name.clone(), glyph: g, percent: None });
        if e.name.is_empty() {
            e.name = name;
        }
        if e.glyph == 0xE702 {
            e.glyph = g;
        }
        le.push((addr, d));
    }
    if found.is_empty() {
        return Vec::new();
    }
    for enumerator in [w!("BTHENUM"), w!("BTHLE")] {
        for (addr, p) in pnp_levels(enumerator) {
            if let Some(d) = found.get_mut(&addr) {
                d.percent.get_or_insert(p);
            }
        }
    }
    // GATT só para quem o Windows não informou (é a parte lenta).
    for (addr, d) in le {
        if let Some(dev) = found.get_mut(&addr)
            && dev.percent.is_none()
        {
            dev.percent = le_level(&d);
        }
    }
    found.into_values().collect()
}

/// Carga guardada pelo Windows nos nós Bluetooth, pelo endereço que vem no ID do nó.
fn pnp_levels(enumerator: PCWSTR) -> Vec<(u64, u8)> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut out = Vec::new();
    unsafe {
        let mut len = 0;
        if CM_Get_Device_ID_List_SizeW(&mut len, enumerator, flags) != CR_SUCCESS {
            return out;
        }
        let mut ids = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(enumerator, &mut ids, flags) != CR_SUCCESS {
            return out;
        }
        let mut start = 0;
        for end in ids.iter().enumerate().filter_map(|(i, &c)| (c == 0).then_some(i)) {
            if start == end {
                break;
            }
            let id_text = String::from_utf16_lossy(&ids[start..end]).to_ascii_uppercase();
            let id = PCWSTR(ids[start..].as_ptr());
            start = end + 1;
            let Some(addr) = id_text
                .split('\\')
                .nth(1)
                .and_then(|p| p.split('_').find(|s| s.len() == 12 && s.chars().all(|c| c.is_ascii_hexdigit())))
                .and_then(|p| u64::from_str_radix(p, 16).ok())
            else {
                continue;
            };
            let mut node = 0;
            if CM_Locate_DevNodeW(&mut node, id, CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
                continue;
            }
            let (mut ty, mut value, mut size) = (DEVPROPTYPE::default(), 0u8, 1u32);
            if CM_Get_DevNode_PropertyW(node, &WINDOWS_BATTERY, &mut ty, Some(&mut value), &mut size, 0) == CR_SUCCESS
                && ty == DEVPROP_TYPE_BYTE
                && value <= 100
            {
                out.push((addr, value));
            }
        }
    }
    out
}

fn le_level(device: &BluetoothLEDevice) -> Option<u8> {
    let r = device.GetGattServicesForUuidWithCacheModeAsync(BATTERY_SERVICE, BluetoothCacheMode::Cached).ok()?.join().ok()?;
    if r.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let mut level = None;
    for service in r.Services().ok()? {
        let read = || -> Option<u8> {
            let c = service.GetCharacteristicsForUuidWithCacheModeAsync(BATTERY_LEVEL, BluetoothCacheMode::Cached).ok()?.join().ok()?;
            if c.Status().ok()? != GattCommunicationStatus::Success {
                return None;
            }
            let v = c.Characteristics().ok()?.GetAt(0).ok()?.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached).ok()?.join().ok()?;
            if v.Status().ok()? != GattCommunicationStatus::Success {
                return None;
            }
            DataReader::FromBuffer(&v.Value().ok()?).ok()?.ReadByte().ok().filter(|&p| p <= 100)
        };
        if let Some(p) = read() {
            level = Some(level.map_or(p, |l: u8| l.min(p)));
        }
        let _ = service.Close();
    }
    level
}

/// Painel do módulo: cada aparelho com a carga.
pub struct PeripheralsPanel;

impl PanelContent for PeripheralsPanel {
    fn width(&self) -> f32 {
        280.0
    }
    fn build(&mut self) -> Vec<Widget> {
        let list = devices();
        let mut out = vec![Widget::Title(tr("Periféricos"))];
        if list.is_empty() {
            out.push(Widget::Text(tr("Nenhum aparelho Bluetooth conectado informa a bateria.")));
        }
        for d in list {
            let p = d.percent.unwrap_or(0);
            out.push(Widget::Meter {
                glyph: d.glyph,
                label: if d.name.is_empty() { tr("Dispositivo Bluetooth") } else { d.name },
                value: format!("{p}%"),
                detail: None,
                frac: Some(p as f32 / 100.0),
                level: if p <= 10 { 2 } else if p <= 20 { 1 } else { 0 },
            });
        }
        out
    }
    fn event(&mut self, _: Event) -> bool {
        false
    }
    fn notify(&mut self, msg: u32, _: usize) -> bool {
        msg == WM_PERIPHERALS
    }
}
