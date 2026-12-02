//! Brilho do monitor da barra clicada: monitor externo por DDC/CI (o código 0x10 direto, que
//! funciona até em monitores que não informam as capacidades) e tela do notebook pelo WMI.
//! As chamadas são lentas (dezenas de ms), então tudo roda em outra thread: a leitura avisa a
//! topbar com `control::WM_UPDATE` e a escrita aplica só o valor mais recente enquanto o
//! usuário arrasta.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR, SetMonitorBrightness,
    SetVCPFeature,
};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromPoint};
use windows::Win32::UI::ColorSystem::SetDeviceGammaRamp;
use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW};

/// Brilho atual em %; -1 = não lido ou sem suporte (o slider some).
static LEVEL: AtomicI32 = AtomicI32::new(-1);
/// Faixa do monitor: (mínimo, máximo).
static MIN: AtomicU32 = AtomicU32::new(0);
static MAX: AtomicU32 = AtomicU32::new(100);
/// Valor (%) esperando para ser aplicado; -1 = nada.
static TARGET: AtomicI32 = AtomicI32::new(-1);
static APPLYING: AtomicBool = AtomicBool::new(false);
/// Monitor (HMONITOR) cujo brilho a Central controla: o da barra onde ela foi aberta.
static MONITOR: AtomicIsize = AtomicIsize::new(0);
/// Como esse monitor aceita brilho: 0 = não aceita, 1 = DDC/CI (externo), 2 = WMI (notebook).
static WAY: AtomicU32 = AtomicU32::new(0);

const VCP_BRIGHTNESS: u8 = 0x10;

/// Monitores que aceitam o comando DDC/CI mas não mudam o brilho (o valor lido não acompanha):
/// (HMONITOR, nível de escurecimento em %). Neles o brilho vira escurecimento por software
/// (curva de gama), que funciona em qualquer tela.
static SOFT: Mutex<Vec<(isize, i32)>> = Mutex::new(Vec::new());

fn soft_level(mon: isize) -> Option<i32> {
    SOFT.lock().ok()?.iter().find(|(m, _)| *m == mon).map(|(_, l)| *l)
}

/// Aplica o escurecimento (30..100 %) na tela `mon`; 100 devolve a curva normal.
fn gamma(mon: isize, pct: i32) {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(HMONITOR(mon as _), &mut info as *mut _ as *mut _).as_bool() {
            return;
        }
        let dc = CreateDCW(windows::core::w!("DISPLAY"), PCWSTR(info.szDevice.as_ptr()), PCWSTR::null(), None);
        if dc.is_invalid() {
            return;
        }
        let f = (pct.clamp(30, 100) as f32) / 100.0;
        let mut ramp = [[0u16; 256]; 3];
        for ch in ramp.iter_mut() {
            for (i, v) in ch.iter_mut().enumerate() {
                *v = ((i as f32 * 257.0) * f).round().min(65535.0) as u16;
            }
        }
        let _ = SetDeviceGammaRamp(dc, ramp.as_ptr() as *const _);
        let _ = DeleteDC(dc);
    }
}

/// Ao sair: devolve a curva normal das telas que o dock escureceu.
pub fn restore_all() {
    let list = SOFT.lock().map(|l| l.clone()).unwrap_or_default();
    for (m, l) in list {
        if l < 100 {
            gamma(m, 100);
        }
    }
}

/// Brilho da tela do notebook pelo WMI: lê (`set` = None) ou muda (0..100).
fn wmi(set: Option<u8>) -> Option<u32> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, EOAC_NONE,
        RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
        WBEM_INFINITE, WbemLocator,
    };
    use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4, VT_UI1, VT_UI4};
    use windows::core::{BSTR, w};
    let num = |vt, val: u32| unsafe {
        let mut v = VARIANT::default();
        (*v.Anonymous.Anonymous).vt = vt;
        if vt == VT_UI1 {
            (*v.Anonymous.Anonymous).Anonymous.bVal = val as u8;
        } else {
            (*v.Anonymous.Anonymous).Anonymous.ulVal = val;
        }
        v
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc
            .ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)
            .ok()?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)
            .ok()?;
        let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
        let first = |class: &str| -> Option<IWbemClassObject> {
            let q = BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE"));
            let en = svc.ExecQuery(&BSTR::from("WQL"), &q, flags, None).ok()?;
            let mut objs = [None];
            let mut n = 0u32;
            let _ = en.Next(WBEM_INFINITE, &mut objs, &mut n);
            objs[0].take()
        };
        match set {
            None => {
                let obj = first("WmiMonitorBrightness")?;
                let mut v = VARIANT::default();
                obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
                let a = &v.Anonymous.Anonymous;
                match a.vt {
                    VT_UI1 => Some(a.Anonymous.bVal as u32),
                    VT_UI4 | VT_I4 => Some(a.Anonymous.ulVal),
                    _ => None,
                }
            }
            Some(level) => {
                let obj = first("WmiMonitorBrightnessMethods")?;
                let mut path = VARIANT::default();
                obj.Get(w!("__PATH"), 0, &mut path, None, None).ok()?;
                if path.Anonymous.Anonymous.vt != VT_BSTR {
                    return None;
                }
                let path: BSTR = (*path.Anonymous.Anonymous.Anonymous.bstrVal).clone();
                let mut class = None;
                svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None).ok()?;
                let class: IWbemClassObject = class?;
                let mut sig = None;
                class.GetMethod(w!("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut()).ok()?;
                let input = sig?.SpawnInstance(0).ok()?;
                let timeout = num(VT_I4, 0);
                let value = num(VT_UI1, level as u32);
                input.Put(w!("Timeout"), 0, &timeout, 0).ok()?;
                input.Put(w!("Brightness"), 0, &value, 0).ok()?;
                svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &input, None, None).ok()?;
                Some(level as u32)
            }
        }
    }
}

/// Brilho atual (0..1), se o monitor aceita DDC/CI.
pub fn level() -> Option<f32> {
    let v = LEVEL.load(Ordering::Acquire);
    (v >= 0).then(|| v as f32 / 100.0)
}

/// Chama `f` com o primeiro monitor físico do monitor escolhido em `refresh`.
fn with_monitor<R>(f: impl FnOnce(HANDLE) -> R) -> Option<R> {
    unsafe {
        let mon = HMONITOR(MONITOR.load(Ordering::Acquire) as _);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(mon, &mut n).ok()?;
        let mut list = vec![PHYSICAL_MONITOR::default(); n.max(1) as usize];
        GetPhysicalMonitorsFromHMONITOR(mon, &mut list).ok()?;
        let r = f(list[0].hPhysicalMonitor);
        let _ = DestroyPhysicalMonitors(&list);
        Some(r)
    }
}

fn mon_now() -> isize {
    MONITOR.load(Ordering::Acquire)
}

/// Relê o brilho em segundo plano e avisa a topbar.
/// O monitor é o que está sob o mouse: a Central acabou de ser aberta pela barra dele.
pub fn refresh() {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST).0 as isize;
        // Outro monitor: o valor guardado não vale para ele.
        if MONITOR.swap(mon, Ordering::AcqRel) != mon {
            LEVEL.store(-1, Ordering::Release);
        }
    }
    let hwnd = crate::topbar::hwnd().0 as isize;
    std::thread::spawn(move || {
        if let Some(l) = soft_level(mon_now()) {
            WAY.store(3, Ordering::Release);
            LEVEL.store(l, Ordering::Release);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), crate::control::WM_UPDATE, WPARAM(0), LPARAM(0));
            }
            return;
        }
        // DDC/CI pelo código 0x10; sem ele, a leitura de alto nível; sem as duas, o WMI
        // (tela do notebook).
        let ddc = with_monitor(|h| {
            let (mut cur, mut max) = (0u32, 0u32);
            if unsafe { GetVCPFeatureAndVCPFeatureReply(h, VCP_BRIGHTNESS, None, &mut cur, Some(&mut max)) } != 0 && max > 0 {
                return Some((0, cur, max));
            }
            let (mut min, mut cur, mut max) = (0, 0, 0);
            (unsafe { GetMonitorBrightness(h, &mut min, &mut cur, &mut max) } != 0 && max > min).then_some((min, cur, max))
        })
        .flatten();
        let pct = match ddc {
            Some((min, cur, max)) => {
                WAY.store(1, Ordering::Release);
                MIN.store(min, Ordering::Release);
                MAX.store(max, Ordering::Release);
                ((cur.saturating_sub(min) * 100) / (max - min)).min(100) as i32
            }
            None => match wmi(None) {
                Some(v) => {
                    WAY.store(2, Ordering::Release);
                    v.min(100) as i32
                }
                None => {
                    WAY.store(0, Ordering::Release);
                    -1
                }
            },
        };
        LEVEL.store(pct, Ordering::Release);
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as _)), crate::control::WM_UPDATE, WPARAM(0), LPARAM(0));
        }
    });
}

/// Novo brilho (0..1): aparece na hora; a thread aplica o último valor pedido.
pub fn set(v: f32) {
    let pct = (v.clamp(0.0, 1.0) * 100.0).round() as i32;
    LEVEL.store(pct, Ordering::Release);
    TARGET.store(pct, Ordering::Release);
    if APPLYING.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        loop {
            let t = TARGET.swap(-1, Ordering::AcqRel);
            if t < 0 {
                APPLYING.store(false, Ordering::Release);
                // Pedido que chegou depois de soltar a vez: continua se ninguém pegou.
                if TARGET.load(Ordering::Acquire) < 0 || APPLYING.swap(true, Ordering::AcqRel) {
                    break;
                }
                continue;
            }
            let mon = mon_now();
            match WAY.load(Ordering::Acquire) {
                2 => {
                    let _ = wmi(Some(t as u8));
                    continue;
                }
                3 => {
                    gamma(mon, t);
                    if let Ok(mut l) = SOFT.lock()
                        && let Some(e) = l.iter_mut().find(|(m, _)| *m == mon)
                    {
                        e.1 = t;
                    }
                    continue;
                }
                _ => {}
            }
            let (min, max) = (MIN.load(Ordering::Acquire), MAX.load(Ordering::Acquire));
            let value = min + (max - min) * t as u32 / 100;
            // Aplica e confere: se o monitor aceita o comando mas o valor lido não muda, o
            // DDC/CI dele não serve para brilho e passa para o escurecimento por software.
            let worked = with_monitor(|h| unsafe {
                if SetVCPFeature(h, VCP_BRIGHTNESS, value) == 0 {
                    SetMonitorBrightness(h, value);
                }
                if TARGET.load(Ordering::Acquire) >= 0 {
                    return true; // já veio outro valor: confere só no último
                }
                std::thread::sleep(std::time::Duration::from_millis(350));
                let (mut cur, mut mx) = (0u32, 0u32);
                if GetVCPFeatureAndVCPFeatureReply(h, VCP_BRIGHTNESS, None, &mut cur, Some(&mut mx)) == 0 {
                    return true;
                }
                (cur as i64 - value as i64).abs() * 100 <= 8 * (max - min).max(1) as i64
            })
            .unwrap_or(true);
            if !worked {
                if let Ok(mut l) = SOFT.lock() {
                    l.push((mon, 100));
                }
                WAY.store(3, Ordering::Release);
                if let Ok(mut l) = SOFT.lock()
                    && let Some(e) = l.iter_mut().find(|(m, _)| *m == mon)
                {
                    e.1 = t;
                }
                gamma(mon, t);
            }
        }
    });
}
