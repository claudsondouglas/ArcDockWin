#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod animcfg;
mod lifelog;
mod apps;
mod attention;
mod colordb;
mod config;
mod control;
mod drag;
mod droptarget;
mod extras;
mod heal;
mod musicbar;
mod peek;
mod progress;
mod shake;
mod picker;
mod tools;
mod clipboard;
mod zones;
mod quicklook;
mod bluetooth;
mod brightness;
mod calendar;
mod usage;
mod glass;
mod guard;
mod i18n;
mod keyboard;
mod launcher;
mod log;
mod media;
mod minimize;
mod panel;
mod perf;
mod power;
mod preview;
mod render;
mod settings;
mod stacks;
mod status;
mod taskbar;
mod tint;
mod tooltip;
mod topbar;
mod topextra;
mod peripherals;
mod toolbox;
mod tray;
mod update;
mod overflow;
mod volume;
mod wallpaper;
mod wifi;
mod winkey;

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW,
    HDC, HGDIOBJ, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromWindow,
    ScreenToClient, SelectObject,
};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::core::BOOL;
use windows::Win32::Foundation::{FALSE, TRUE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::core::{HSTRING, PCWSTR, w};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABN_POSCHANGED, APPBARDATA, SHAppBarMessage,
    ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use apps::App;
use render::{Metrics, Theme};

const TIMER_REFRESH: usize = 2;
const TIMER_EDGE: usize = 3;
const TIMER_GLASS: usize = 4;
const TIMER_MONITORS: usize = 5;
/// Quanto tempo o dock continua visível depois que o motivo para ficar visível acabou.
const HIDE_DELAY: Duration = Duration::from_millis(500);
/// Tempo de subida e descida do dock ao aparecer/sumir (segundos).
const SLIDE_TIME: f32 = 0.18;
/// Tempo de entrada/saída do zoom (segundos).
const HOVER_TIME: f32 = 0.14;
const MENU_QUIT: usize = 1;
const MENU_PIN: usize = 2;
const MENU_CLOSE: usize = 3;
const MENU_SETTINGS: usize = 4;
const MENU_NEW: usize = 5;
const MENU_ADMIN: usize = 6;
const MENU_LOCATION: usize = 7;
const MENU_MORE: usize = 8;
const MENU_UPDATE: usize = 9;
const MENU_SEP: usize = 10;
const MENU_EDIT: usize = 11;
const MENU_NEW_GROUP: usize = 12;
const MENU_NEW_MODE: usize = 13;
const MENU_UNGROUP: usize = 14;
const MENU_RUN: usize = 15;
/// Submenu "Ferramentas no dock" (opção e nome).
const MENU_TOOLS: usize = 300;
const MENU_TOOL_KEYS: [(&str, &str); 5] = [
    ("tool_shelf", "Prateleira (ao soltar arquivos)"),
    ("tool_clip", "Área de transferência"),
    ("tool_picker", "Coletor de cores"),
    ("tool_timer", "Timer de foco"),
    ("tool_music", "Música (quadro ao lado do dock)"),
];
/// Grupos e modos existentes no submenu "Adicionar a…".
const MENU_TO_GROUP: usize = 200;
/// Itens das janelas do app: MENU_WINDOW + índice.
const MENU_WINDOW: usize = 100;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Abre/fecha o lançador. Mandada de fora (atalho do AutoHotkey) para a janela do dock
/// (classe `ArcDockWin`): `PostMessage 0x8032`.
pub const WM_LAUNCHER: u32 = WM_APP + 50;
/// Aviso do shell: a Lixeira mudou (stacks::watch_trash).
const WM_TRASH: u32 = WM_APP + 51;
/// Avisos do sistema de AppBars para o dock no modo barra de tarefas.
const WM_DOCK_APPBAR: u32 = WM_APP + 53;

thread_local! {
    static DOCKS: RefCell<Vec<Dock>> = const { RefCell::new(Vec::new()) };
}

struct Dock {
    hwnd: HWND,
    /// Janela atrás dos ícones que só fornece o desfoque (vidro).
    glass: HWND,
    monitor: HMONITOR,
    monitor_bounds: RECT,
    primary: bool,
    scale: f32,
    /// Último retângulo aplicado ao vidro (com o deslocamento vertical), para não repetir.
    glass_rect: Option<(i32, i32, i32, i32)>,
    glass_fx: Option<glass::Glass>,
    m: Metrics,
    theme: Theme,
    icon_size: i32,
    /// Data do arquivo de ícones trocados, para recarregar quando ele mudar.
    icons_mtime: Option<std::time::SystemTime>,
    apps: Vec<App>,
    /// Downloads e Lixeira, na ponta direita depois de um separador (stacks.rs).
    stacks: stacks::Stacks,
    pixmap: Pixmap,
    memdc: HDC,
    dib: HGDIOBJ,
    bits: *mut u8,
    pos: POINT,
    /// Posição x do mouse usada no zoom.
    mx: f32,
    /// Alvo real do cursor; a posição usada no zoom acompanha este alvo com suavização.
    mx_target: f32,
    mouse_step: Instant,
    /// Intensidade do zoom (0..1), animada de `hover_from` até `target`.
    hover: f32,
    target: f32,
    hover_from: f32,
    hover_start: Instant,
    animating: bool,
    tracking: bool,
    /// 0 = visível, 1 = escondido abaixo da tela.
    slide: f32,
    slide_target: f32,
    slide_from: f32,
    slide_start: Instant,
    /// Janelas do dock mostradas (escondidas de vez quando slide chega a 1).
    shown: bool,
    /// Última vez que havia motivo para o dock ficar visível.
    last_inside: Option<Instant>,
    /// Último resultado de `covered` e o retângulo testado; vale até um evento de janela
    /// ou o retângulo mudar.
    cover: Option<(RECT, bool)>,
    cover_dirty: bool,
    apps_dirty: bool,
    trash_dirty: bool,
    /// Tiques do TIMER_REFRESH (varredura completa a cada 5).
    ticks: u32,
    /// Arrastar ícones para reordenar/fixar/desafixar (drag.rs).
    drag: drag::Drag,
    /// Balão com o nome do ícone sob o mouse (tooltip.rs): ligado no movimento, desligado ao
    /// sair, clicar ou rolar.
    tip: bool,
    /// Registrado como AppBar na borda de baixo (modo barra de tarefas sem ocultar).
    appbar: bool,
}

impl Dock {
    unsafe fn new(hwnd: HWND, glass: HWND, monitor: HMONITOR, bounds: RECT, primary: bool) -> Self {
        unsafe {
            let scale = monitor_scale(monitor);
            let w = bounds.right - bounds.left;
            let m = Metrics::new(scale);
            let h = m.window_height();
            let (dib, bits) = dib(w, h);
            let memdc = CreateCompatibleDC(None);
            SelectObject(memdc, dib);

            let icon_size = m.max.ceil() as i32;
            Self {
                hwnd,
                glass,
                monitor,
                monitor_bounds: bounds,
                primary,
                scale,
                glass_rect: None,
                glass_fx: glass::Glass::new(glass, m.radius).ok(),
                apps: apps::load_pinned(icon_size),
                stacks: stacks::Stacks::new(icon_size),
                icon_size,
                icons_mtime: icons_mtime(),
                m,
                theme: Theme::new(light_theme(), accent_color()),
                pixmap: Pixmap::new(w as u32, h as u32).expect("pixmap"),
                memdc,
                dib,
                bits,
                pos: POINT { x: bounds.left, y: bounds.bottom - h },
                mx: 0.0,
                mx_target: 0.0,
                mouse_step: Instant::now(),
                hover: 0.0,
                target: 0.0,
                hover_from: 0.0,
                hover_start: Instant::now(),
                animating: false,
                tracking: false,
                slide: 0.0,
                slide_target: 0.0,
                slide_from: 0.0,
                slide_start: Instant::now(),
                shown: true,
                last_inside: None,
                cover: None,
                cover_dirty: true,
                apps_dirty: true,
                trash_dirty: true,
                ticks: 0,
                drag: drag::Drag::default(),
                tip: false,
                appbar: false,
            }
        }
    }

    /// Índice do último fixado (o Iniciar conta quando está entre eles), se houver apps
    /// abertos não fixados depois dele.
    fn sep_after(&self) -> Option<usize> {
        let open = self.apps.iter().any(|a| !a.pinned && a.source != apps::START);
        let last_pinned = self.apps.iter().rposition(|a| a.pinned)?;
        open.then_some(last_pinned)
    }

    /// Separadores: Iniciar | fixados | abertos | pilhas (sem repetir quando um grupo está vazio).
    /// Com o Iniciar na ponta direita: fixados | abertos | Iniciar | pilhas; no meio dos
    /// fixados, só os separadores escolhidos pelo usuário em volta dele.
    fn seps(&self) -> Vec<usize> {
        let more = self.apps.len() > 1 || !self.stack_items().is_empty();
        let start = self.apps.iter().position(|a| a.source == apps::START).filter(|_| more).and_then(|i| {
            if i == 0 {
                Some(0)
            } else if !self.apps[i].pinned {
                Some(i - 1)
            } else {
                None
            }
        });
        let stacks = self.apps.len().checked_sub(1).filter(|_| !self.stack_items().is_empty());
        // Separadores escolhidos pelo usuário (`---` no pinned.txt), menos depois do último item.
        let custom = self
            .apps
            .iter()
            .enumerate()
            .filter(|(i, a)| a.pinned && a.sep_after && i + 1 < self.apps.len())
            .map(|(i, _)| i);
        let mut seps: Vec<usize> = start.into_iter().chain(self.sep_after()).chain(custom).chain(stacks).collect();
        seps.sort_unstable();
        seps.dedup();
        seps
    }

    /// Quantos itens o dock desenha (apps e pilhas).
    fn count(&self) -> usize {
        self.apps.len() + self.stack_items().len()
    }

    /// Pilhas da ponta direita: Downloads e depois a Lixeira, sempre a última
    /// (cada uma pode ser desligada nas Configurações).
    fn stack_items(&self) -> &[App] {
        visible_stacks(&self.stacks.items)
    }
}

/// Downloads e Lixeira conforme as opções (separado do `Dock` para não emprestá-lo inteiro).
fn visible_stacks(items: &[App]) -> &[App] {
    // A lista já vem só com os itens ligados (stacks::wanted).
    items
}

impl Dock {

    /// Opções do dock mudaram (Configurações): refaz métricas, superfície e layout.
    /// `reload`: recarrega os ícones no tamanho novo (no fim do arrasto do controle).
    fn apply_settings(&mut self, reload: bool) {
        self.scale = monitor_scale(self.monitor);
        let w = self.monitor_bounds.right - self.monitor_bounds.left;
        self.m = Metrics::new(self.scale);
        self.theme = Theme::new(light_theme(), accent_color());
        if let Some(fx) = &self.glass_fx {
            fx.set_radius(self.m.radius);
        }
        let h = self.m.window_height();
        if h as u32 != self.pixmap.height() {
            let (dib, bits) = dib(w, h);
            unsafe {
                let old = SelectObject(self.memdc, dib);
                let _ = DeleteObject(old);
            }
            self.dib = dib;
            self.bits = bits;
            self.pixmap = Pixmap::new(w as u32, h as u32).expect("pixmap");
            self.pos.y = self.monitor_bounds.bottom - h;
        }
        let size = self.m.max.ceil() as i32;
        if reload && size != self.icon_size {
            self.icon_size = size;
            apps::reload_icons(&mut self.apps, size);
            self.stacks = stacks::Stacks::new(size);
        } else if self.stacks.wanted != stacks::wanted() {
            self.stacks = stacks::Stacks::new(self.icon_size);
        }
        drop_target(self.hwnd);
        self.glass_rect = None;
        self.appbar_sync();
        self.edge_tick();
        self.redraw();
    }

    /// Modo barra de tarefas: reserva a faixa de baixo do monitor até o topo do dock em
    /// repouso (janelas maximizadas terminam logo acima dele). Fora dele, devolve a área.
    fn appbar_sync(&mut self) {
        let want = config::taskbar_mode();
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: WM_DOCK_APPBAR,
            uEdge: ABE_BOTTOM,
            ..Default::default()
        };
        unsafe {
            if !want {
                if std::mem::take(&mut self.appbar) {
                    SHAppBarMessage(ABM_REMOVE, &mut abd);
                }
                return;
            }
            if !self.appbar {
                SHAppBarMessage(ABM_NEW, &mut abd);
                self.appbar = true;
            }
            let b = self.monitor_bounds;
            // Dock em repouso (sem o espaço livre do zoom) mais a distância até a borda.
            let h = (self.m.margin + self.m.base + 2.0 * self.m.pad).ceil() as i32;
            abd.rc = RECT { left: b.left, top: b.bottom - h, right: b.right, bottom: b.bottom };
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.top = abd.rc.bottom - h;
            SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
    }

    /// Tira o dock do sistema de AppBars (ao sair, desligar o modo ou recriar o dock).
    fn appbar_remove(&mut self) {
        if std::mem::take(&mut self.appbar) {
            let mut abd = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, ..Default::default() };
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut abd);
            }
        }
    }

    fn slots(&self) -> Vec<render::Slot> {
        let w = self.pixmap.width() as f32;
        render::layout(self.count(), &self.seps(), w, &self.m, self.mx, self.hover)
    }

    /// Pilha (source) sob o índice `i` e o ponto acima do ícone, se `i` for uma pilha.
    fn stack_at(&self, i: usize) -> Option<(String, POINT)> {
        let s = self.stack_items().get(i.checked_sub(self.apps.len())?)?;
        Some((s.source.clone(), self.menu_anchor(i)?))
    }

    /// Item da ponta sob o mouse; na grade de ferramentas, a ferramenta do quadrante.
    fn stack_pick(&self, x: f32, y: f32) -> Option<(String, POINT)> {
        let i = self.hit(x)?;
        let (src, anchor) = self.stack_at(i)?;
        if src != tools::GRID {
            return Some((src, anchor));
        }
        let slots = self.slots();
        let slot = slots.get(i)?;
        let (_, _, _, b) = render::box_rect(&slots, &self.m, self.pixmap.height() as f32)?;
        let top = b as f32 - self.m.pad - slot.size;
        let (rx, ry) = ((x - slot.x) / slot.size, (y - top) / slot.size);
        let list = tools::grid_tools();
        let k = if list.len() <= 2 { (ry >= 0.5) as usize } else { (ry >= 0.5) as usize * 2 + (rx >= 0.5) as usize };
        Some((list.get(k)?.to_string(), anchor))
    }

    fn refresh(&mut self) -> bool {
        self.refresh_some(true, true)
    }

    /// Refresh do timer de 1 s: apps só depois de um evento de janela, Lixeira só depois de
    /// um aviso do shell; a cada 5 s tudo, por segurança.
    fn refresh_tick(&mut self) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        let sweep = self.ticks % 5 == 0;
        let apps = std::mem::replace(&mut self.apps_dirty, false) || sweep;
        let trash = std::mem::replace(&mut self.trash_dirty, false) || sweep;
        self.refresh_some(apps, trash)
    }

    fn refresh_some(&mut self, apps: bool, trash: bool) -> bool {
        // Durante o arrasto a lista é do arrasto (drag.rs).
        if self.drag.busy() {
            return false;
        }
        let mtime = icons_mtime();
        let icons_changed = mtime != self.icons_mtime;
        if icons_changed {
            self.icons_mtime = mtime;
            apps::reload_icons(&mut self.apps, self.icon_size);
        }
        let stacks = self.stacks.refresh(icons_changed, trash);
        (apps && apps::refresh(&mut self.apps, self.icon_size)) || icons_changed || stacks
    }

    /// Deslocamento vertical atual da animação de esconder.
    fn offset(&self) -> i32 {
        (self.slide * self.pixmap.height() as f32).round() as i32
    }

    fn redraw(&mut self) {
        if !self.shown {
            return;
        }
        let slots = self.shown_slots();
        let seps = self.seps();
        // App em foco: dono da última janela em primeiro plano fora do dock (o menu do dock
        // toma o foco, mas o destaque continua no app).
        let fg = unsafe { GetForegroundWindow() };
        if fg != self.hwnd && fg != self.glass {
            LAST_FG.store(fg.0 as isize, Ordering::Relaxed);
        }
        let fg = HWND(LAST_FG.load(Ordering::Relaxed) as *mut c_void);
        let focus = self.apps.iter().position(|a| a.windows.contains(&fg));
        let items: Vec<&App> = self.apps.iter().chain(visible_stacks(&self.stacks.items)).collect();
        render::draw(&mut self.pixmap, &slots, &seps, &items, &self.m, &self.theme, self.hover, focus, self.animating);
        let rect = render::box_rect(&slots, &self.m, self.pixmap.height() as f32);
        self.update_glass(if self.theme.minimal { None } else { rect });
        // Ilhas: vidros separados, em coordenadas da janela de vidro.
        if let (Some(fx), Some((bl, _, _, _))) = (&self.glass_fx, rect) {
            let isl = render::islands(&slots, &seps, &self.m, self.pixmap.height() as f32);
            let parts: Vec<(i32, i32)> = isl.iter().map(|&(l, _, r, _)| (l - bl, r - l)).collect();
            let h = isl.first().map(|&(_, t, _, b)| (b - t) as f32).unwrap_or(0.0);
            fx.set_islands(&parts, h, self.m.radius);
        }

        // RGBA (tiny-skia) -> BGRA (GDI), ambos com alfa pré-multiplicado.
        let src = self.pixmap.data();
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, src.len()) };
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
        }

        let size = SIZE { cx: self.pixmap.width() as i32, cy: self.pixmap.height() as i32 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let pos = POINT { x: self.pos.x, y: self.pos.y + self.offset() };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pos),
                Some(&size),
                Some(self.memdc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    /// O DWM nem sempre re-amostra o fundo do vidro quando um app minimiza/fecha por trás
    /// (fica com a cor do app). Esconder o vidro por um quadro e mostrar de novo força a releitura.
    fn nudge_glass(&mut self) {
        if self.glass_rect.is_none() {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.glass, SW_HIDE);
            let _ = DwmFlush();
        }
        if let Some(fx) = &self.glass_fx {
            fx.refresh();
        }
        self.glass_rect = None;
        self.redraw();
    }

    /// Move a janela de vidro para trás do fundo do dock.
    fn update_glass(&mut self, rect: Option<(i32, i32, i32, i32)>) {
        let off = self.offset();
        let key = rect.map(|(l, t, r, b)| (l, t + off, r, b + off));
        if key == self.glass_rect {
            return;
        }
        self.glass_rect = key;
        let Some((l, t, r, b)) = rect else {
            unsafe {
                let _ = ShowWindow(self.glass, SW_HIDE);
            }
            if self.primary {
                musicbar::anchor(None, self.scale, false);
            }
            return;
        };
        // Quadro da música ao lado do dock principal: acompanha o dock aparecendo e sumindo.
        if self.primary {
            let off = self.offset();
            let r = RECT { left: self.pos.x + l, top: self.pos.y + t + off, right: self.pos.x + r, bottom: self.pos.y + b + off };
            musicbar::anchor(Some(r), self.scale, !self.animating);
        }
        let (w, h) = (r - l, b - t);
        if let Some(fx) = &self.glass_fx {
            fx.resize(w as f32, h as f32);
        }
        unsafe {
            let _ = SetWindowPos(
                self.glass,
                None,
                self.pos.x + l,
                self.pos.y + t + off,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            );
        }
    }

    /// Liga o laço de animação (sincronizado com a tela em `main`).
    fn start_anim(&mut self) {
        self.animating = true;
    }

    /// Um quadro de animação, com passo proporcional ao tempo real (independe da taxa da tela).
    fn step(&mut self) {
        let now = Instant::now();

        // Suaviza os pequenos saltos dos eventos de mouse sem introduzir atraso acumulado.
        let dt = now.saturating_duration_since(self.mouse_step).as_secs_f32().min(0.05);
        self.mouse_step = now;
        let follow = 1.0 - (-dt / 0.045).exp();
        self.mx += (self.mx_target - self.mx) * follow;
        let mouse_settling = (self.mx_target - self.mx).abs() > 0.25;

        // Entrada/saída do zoom: duração fixa, recomeça do ponto atual se o alvo mudar no meio.
        let th = ((now - self.hover_start).as_secs_f32() / HOVER_TIME).min(1.0);
        self.hover = self.hover_from + (self.target - self.hover_from) * ease_out_quad(th);

        // Subir/descer: curva com duração fixa; recomeça do ponto atual se o alvo mudar no meio.
        let ease: fn(f32) -> f32 =
            if self.slide_target < self.slide_from { ease_out_cubic } else { ease_in_out_cubic };
        let t = ((now - self.slide_start).as_secs_f32() / SLIDE_TIME).min(1.0);
        self.slide = self.slide_from + (self.slide_target - self.slide_from) * ease(t);

        let settling = self.drag_step() || mouse_settling;
        if th >= 1.0 && t >= 1.0 && !attention::bouncing() && !settling {
            self.animating = false;
        }
        self.apply_shown();
        self.redraw();
        if self.tip {
            self.update_tip();
        }
    }

    /// Muda o alvo do zoom (0 ou 1) e começa a animação a partir do valor atual.
    fn set_hover(&mut self, target: f32) {
        if target != self.target {
            self.hover_from = self.hover;
            self.hover_start = Instant::now();
            self.target = target;
            self.start_anim();
        }
    }

    /// Esconde as janelas quando o dock termina de descer e mostra de novo ao subir.
    fn apply_shown(&mut self) {
        let want = self.slide < 1.0;
        if want == self.shown {
            return;
        }
        self.shown = want;
        self.glass_rect = None;
        unsafe {
            if want {
                if let Some(fx) = &self.glass_fx {
                    fx.refresh();
                }
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                // Escondido, o dock pode ficar abaixo de um app maximizado que veio para a frente
                // (o WS_EX_TOPMOST continua marcado, mas o DWM o compõe atrás): ao subir, volta
                // ao topo da faixa "sempre no topo". Vidro primeiro; o dock é dono-dependente dele.
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(self.glass, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                let _ = ShowWindow(self.glass, SW_HIDE);
            }
        }
    }

    /// Mouse encostado na borda de baixo da tela, em qualquer ponto da largura (como no macOS).
    fn at_edge(&self) -> bool {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        let b = self.monitor_bounds;
        pt.y >= b.bottom - 2 && pt.y < b.bottom && pt.x >= b.left && pt.x < b.right
    }

    /// Cursor sobre o dock na tela: fundo, ícones ampliados ou a faixa até a borda de baixo.
    /// Não depende do WM_MOUSEMOVE: se ele se perde (o cursor para logo depois de entrar), o
    /// `tracking` fica falso e o dock descia com o mouse em cima dele.
    fn mouse_over(&self) -> bool {
        if !self.shown {
            return false;
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        let Some((l, t, r, _)) = render::box_rect(&self.slots(), &self.m, self.pixmap.height() as f32) else {
            return false;
        };
        // Com zoom, os ícones passam do fundo: conta a altura toda da janela.
        let top = if self.hover > 0.01 { 0 } else { t };
        let y = self.pos.y + self.offset();
        pt.x >= self.pos.x + l
            && pt.x < self.pos.x + r
            && pt.y >= y + top
            && pt.y < self.monitor_bounds.bottom
    }

    /// Decide se o dock deve aparecer ou sumir (chamado a cada ~50 ms).
    fn edge_tick(&mut self) {
        let now = Instant::now();
        // App em tela cheia (jogo, vídeo, F11) no monitor do dock: nem a borda nem o modo
        // barra de tarefas revelam o dock, como a barra do Windows (e a barra de cima).
        let fullscreen = crate::extras::on("dock_fullscreen") && self.fullscreen_app();
        // Com a pilha da Downloads aberta o dock fica à vista (como no macOS).
        // Modo barra de tarefas: sempre à vista, como a barra do Windows.
        if (!fullscreen
            && (!config::autohide()
                || config::taskbar_mode()
                || self.at_edge()
                || self.mouse_over()
                || !self.covered()))
            || self.tracking
            || self.drag.busy()
            || MENU_OPEN.load(Ordering::Relaxed)
            || minimize::busy()
            || panel::is_open("downloads")
            || preview::is_open()
            || (self.primary && musicbar::hovered())
        {
            self.last_inside = Some(now);
        }
        // Aparecer é imediato; esconder espera a carência.
        let near = self.last_inside.is_some_and(|t| now - t < HIDE_DELAY);
        let target = if near { 0.0 } else { 1.0 };
        if target != self.slide_target {
            self.slide_from = self.slide;
            self.slide_start = now;
            self.slide_target = target;
            if target == 1.0 {
                self.set_hover(0.0);
            }
            self.start_anim();
        }
    }

    /// A janela em primeiro plano ocupa o monitor do dock inteiro, sem ser só maximizada?
    fn fullscreen_app(&self) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() || fg == self.hwnd || fg == self.glass || fg == GetShellWindow() {
                return false;
            }
            // A área de trabalho também cobre o monitor.
            let mut buf = [0u16; 16];
            let n = GetClassNameW(fg, &mut buf).max(0) as usize;
            if matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "Progman" | "WorkerW") {
                return false;
            }
            let mut r = RECT::default();
            GetWindowRect(fg, &mut r).is_ok() && covers_monitor(r, self.monitor_bounds, IsZoomed(fg).as_bool())
        }
    }

    /// Alguma janela encosta no fundo do dock em repouso (sem zoom), estendido até a base da tela?
    fn covered(&mut self) -> bool {
        let w = self.pixmap.width() as f32;
        let slots = render::layout(self.count(), &self.seps(), w, &self.m, self.mx, 0.0);
        let Some((l, t, r, _)) = render::box_rect(&slots, &self.m, self.pixmap.height() as f32) else {
            return false;
        };
        let rect = RECT {
            left: (self.pos.x + l).max(self.monitor_bounds.left),
            top: self.pos.y + t,
            right: (self.pos.x + r).min(self.monitor_bounds.right),
            bottom: self.monitor_bounds.bottom,
        };
        // Percorrer as janelas custa ~75 µs; sem evento de janela desde a última vez, o
        // resultado não mudou.
        if !self.cover_dirty
            && let Some((last, hit)) = self.cover
            && last == rect
        {
            return hit;
        }
        let mut s = CoverSearch { rect, own: [self.hwnd, self.glass], hit: false };
        unsafe {
            let _ = EnumWindows(Some(cover_proc), LPARAM(&mut s as *mut _ as isize));
        }
        self.cover = Some((rect, s.hit));
        self.cover_dirty = false;
        s.hit
    }

    /// Ponto do menu de contexto do ícone `i`: centralizado nele, um espaço acima do topo
    /// (já com o zoom atual, que fica parado enquanto o menu está aberto).
    fn menu_anchor(&self, i: usize) -> Option<POINT> {
        let slots = self.slots();
        let slot = slots.get(i)?;
        let (_, _, _, b) = render::box_rect(&slots, &self.m, self.pixmap.height() as f32)?;
        let top = b as f32 - self.m.pad - slot.size;
        Some(POINT {
            x: self.pos.x + (slot.x + slot.size / 2.0).round() as i32,
            y: self.pos.y + self.offset() + (top - self.m.gap).round() as i32,
        })
    }

    /// Mostra, move ou esconde o balão com o nome do ícone sob o mouse.
    fn update_tip(&self) {
        let item = (self.tip && self.target > 0.0 && self.slide < 0.01 && !self.drag.busy())
            .then(|| self.hit(self.mx_target))
            .flatten()
            .filter(|_| !preview::is_open() && !MENU_OPEN.load(Ordering::Relaxed));
        let shown = item.and_then(|i| {
            let a = self.apps.get(i).or_else(|| self.stack_items().get(i - self.apps.len()))?;
            Some((apps::item_name(a), self.menu_anchor(i)?))
        });
        match shown {
            Some((name, anchor)) => tooltip::show(&name, anchor, self.scale, self.theme.light),
            None => tooltip::hide(),
        }
    }

    fn hit(&self, x: f32) -> Option<usize> {
        self.slots()
            .iter()
            .position(|s| x >= s.x - self.m.gap / 2.0 && x < s.x + s.size + self.m.gap / 2.0)
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.memdc);
            let _ = DeleteObject(self.dib);
        }
    }
}

fn ease_out_quad(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn ease_in_out_cubic(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// Estado da busca de janelas que encostam no dock (passado ao `EnumWindows`).
struct CoverSearch {
    rect: RECT,
    own: [HWND; 2],
    hit: bool,
}

/// Marca `hit` e para a busca na primeira janela visível que encosta no retângulo.
/// Tela cheia = a janela cobre o monitor todo. Uma maximizada também passa das bordas
/// (as bordas invisíveis de redimensionar), por isso fica de fora.
fn covers_monitor(r: RECT, monitor: RECT, zoomed: bool) -> bool {
    !zoomed && r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom
}

#[cfg(test)]
mod fullscreen_tests {
    use super::*;

    const MON: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn jogo_em_tela_cheia_conta() {
        assert!(covers_monitor(MON, MON, false));
    }

    #[test]
    fn maximizada_nao_conta() {
        let r = RECT { left: -8, top: -8, right: 1928, bottom: 1088 };
        assert!(!covers_monitor(r, MON, true));
    }

    #[test]
    fn janela_menor_e_outro_monitor_nao_contam() {
        assert!(!covers_monitor(RECT { left: 100, top: 100, right: 1200, bottom: 900 }, MON, false));
        assert!(!covers_monitor(RECT { left: 1920, top: 0, right: 3840, bottom: 1080 }, MON, false));
    }
}

unsafe extern "system" fn cover_proc(hwnd: HWND, lp: LPARAM) -> BOOL {
    unsafe {
        let s = &mut *(lp.0 as *mut CoverSearch);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || s.own.contains(&hwnd) {
            return TRUE;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return TRUE;
        }
        // Retângulo real, sem as bordas invisíveis de redimensionar.
        let mut r = RECT::default();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32)
            .is_err()
        {
            return TRUE;
        }
        let d = s.rect;
        if r.right <= r.left || r.bottom <= r.top
            || r.right <= d.left || r.left >= d.right || r.bottom <= d.top || r.top >= d.bottom
        {
            return TRUE;
        }
        // Escondida pelo DWM: outra área de trabalho virtual ou app UWP suspenso.
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, size_of::<u32>() as u32);
        if cloaked != 0 {
            return TRUE;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        let class = String::from_utf16_lossy(&buf[..n]);
        // Área de trabalho e barra do Windows.
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return TRUE;
        }
        s.hit = true;
        FALSE
    }
}

/// Bitmap 32 bits (BGRA) de `w` × `h` para a janela em camadas e os bytes dele.
fn dib(w: i32, h: i32) -> (HGDIOBJ, *mut u8) {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let dib = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.expect("CreateDIBSection");
    (HGDIOBJ(dib.0), bits as *mut u8)
}

/// Aplica as opções do dock mudadas nas Configurações (ver `Dock::apply_settings`).
pub fn apply_settings(reload: bool) {
    with_docks(|d| d.apply_settings(reload));
}

/// Ícones das ferramentas mudaram (tempo do timer, capa da música, prateleira...).
pub fn refresh_tools() {
    with_docks(|d| {
        d.stacks.reload_tools();
        d.redraw();
    });
}

/// Progresso de algum app mudou: redesenha os docks.
pub fn refresh_progress() {
    with_docks(|d| d.redraw());
}

/// Escala do monitor principal (tamanho dos ícones nos painéis).
pub fn panel_scale() -> f32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0 }
}

/// Aceita arquivos soltos no dock só com a opção (ou a prateleira) ligada.
fn drop_target(hwnd: HWND) {
    let on = extras::on("pin_drop") || extras::on("tool_shelf");
    // Só refaz o registro quando muda (apply_settings roda muitas vezes).
    if DROP_ON.with(|d| d.borrow().iter().any(|(h, v)| *h == hwnd.0 as isize && *v == on)) {
        return;
    }
    DROP_ON.with(|d| {
        let mut d = d.borrow_mut();
        d.retain(|(h, _)| *h != hwnd.0 as isize);
        d.push((hwnd.0 as isize, on));
    });
    droptarget::set(hwnd, on);
    unsafe {
        if on {
            // Arrastar de um Explorador comum para o dock (mesmo nível de permissão).
            use windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW};
            for m in [WM_DROPFILES, 0x0049 /* WM_COPYGLOBALDATA */] {
                let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
            }
        }
    }
}

thread_local! {
    /// Docks com o arrastar de arquivos registrado (janela, ligado).
    static DROP_ON: RefCell<Vec<(isize, bool)>> = const { RefCell::new(Vec::new()) };
}

/// Arquivos soltos (OLE, droptarget.rs) no ponto `pt` da janela do dock.
pub fn dropped_files(hwnd: HWND, files: Vec<std::path::PathBuf>, pt: POINT) {
    handle_drop(hwnd, files, pt);
}

/// Arquivos soltos no dock: no ícone de um app, abre com ele; na prateleira, guarda; numa
/// pasta fixada, abre a pasta; fora dos ícones, fixa os programas, atalhos e pastas.
unsafe fn dropped(hwnd: HWND, wp: WPARAM) {
    use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, DragQueryPoint, HDROP};
    unsafe {
        let drop = HDROP(wp.0 as _);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for i in 0..n {
            let mut buf = [0u16; 1024];
            let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            files.push(String::from_utf16_lossy(&buf[..len]).into());
        }
        let mut pt = POINT::default();
        let _ = DragQueryPoint(drop, &mut pt);
        DragFinish(drop);
        handle_drop(hwnd, files, pt);
    }
}

fn handle_drop(hwnd: HWND, files: Vec<std::path::PathBuf>, pt: POINT) {
    {
        if files.is_empty() {
            return;
        }
        let target = with_dock(hwnd, |d| {
            let i = d.hit(pt.x as f32)?;
            let a = d.apps.get(i).or_else(|| d.stack_items().get(i - d.apps.len()))?;
            Some((a.source.clone(), a.args.clone()))
        })
        .flatten();
        let quoted = files.iter().map(|f| format!("\"{}\"", f.to_string_lossy())).collect::<Vec<_>>().join(" ");
        match target {
            Some((src, _)) if src == tools::SHELF => tools::shelf_add(&files),
            Some((src, _)) if src == stacks::TRASH || src == stacks::DOWNLOADS || src == apps::START => {}
            Some((src, _)) if apps::is_group(&src) || apps::is_mode(&src) || tools::is_tool(&src) => {}
            Some((src, args)) if extras::on("pin_drop") => {
                let args = if args.is_empty() { quoted } else { format!("{args} {quoted}") };
                apps::launch(&src, &args);
            }
            None => {
                // Programas e atalhos: fixa. O resto (arquivos e, com a prateleira ligada,
                // pastas) vai para a prateleira, que aparece no dock ao receber algo.
                let shelf = extras::on("tool_shelf");
                let program = |f: &std::path::PathBuf| {
                    let e = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    ["exe", "lnk", "url", "bat", "cmd"].contains(&e.as_str()) || (!shelf && f.is_dir())
                };
                let (pins, rest): (Vec<_>, Vec<_>) = files.into_iter().partition(program);
                if extras::on("pin_drop") && !pins.is_empty() {
                    apps::append_lines(&pins.iter().map(|f| f.to_string_lossy().into_owned()).collect::<Vec<_>>());
                    reload_pins();
                }
                if shelf && !rest.is_empty() {
                    tools::shelf_add(&rest);
                }
            }
            _ => {}
        }
    }
}

/// Recria as barras quando a topologia de monitores ou a opção de exibição muda.
pub fn rebuild_docks() {
    let mut monitors = display_monitors();
    if !config::dock_all_monitors() {
        monitors.retain(|(_, _, primary)| *primary);
    }
    if monitors.is_empty() {
        return;
    }

    let unchanged = DOCKS.with(|docks| {
        let Ok(docks) = docks.try_borrow() else { return false };
        docks.len() == monitors.len()
            && docks.iter().zip(&monitors).all(|(dock, (monitor, bounds, primary))| {
                dock.monitor == *monitor
                    && dock.monitor_bounds == *bounds
                    && dock.primary == *primary
                    && (dock.scale - monitor_scale(*monitor)).abs() < 0.001
            })
    });
    if unchanged {
        return;
    }

    let mut new_docks = Vec::new();
    for (monitor, bounds, primary) in monitors {
        if let Some(dock) = unsafe { create_dock(monitor, bounds, primary) } {
            new_docks.push(dock);
        }
    }
    if new_docks.is_empty() {
        return;
    }

    let old_docks = DOCKS.with(|docks| {
        docks
            .try_borrow_mut()
            .ok()
            .map(|mut docks| std::mem::take(&mut *docks))
    });
    let Some(old_docks) = old_docks else {
        REBUILDING_DOCKS.store(true, Ordering::Release);
        for dock in new_docks {
            dispose_dock(dock);
        }
        REBUILDING_DOCKS.store(false, Ordering::Release);
        return;
    };
    REBUILDING_DOCKS.store(true, Ordering::Release);
    for dock in old_docks {
        dispose_dock(dock);
    }
    DOCKS.with(|docks| *docks.borrow_mut() = new_docks);
    REBUILDING_DOCKS.store(false, Ordering::Release);
    with_docks(|dock| {
        if dock.primary {
            attention::register(dock.hwnd);
            stacks::watch_trash(dock.hwnd, WM_TRASH);
            update::set_window(dock.hwnd);
        }
    });
    taskbar::hide();
}

fn icons_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(apps::icons_path()).and_then(|m| m.modified()).ok()
}

/// Destino da animação de minimizar (minimize.rs): quadrado do ícone do app dono de `win`
/// na tela, com o dock em repouso. Faz o dock aparecer se estiver escondido.
fn minimize_target(win: HWND) -> Option<RECT> {
    let monitor = unsafe { MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST) };
    with_dock_on_monitor(monitor, |d| {
        d.edge_tick();
        if !d.apps.iter().any(|a| a.windows.contains(&win)) && d.refresh() {
            d.redraw();
        }
        let slots = d.slots();
        let (l, _, r, b) = render::box_rect(&slots, &d.m, d.pixmap.height() as f32)?;
        // Janela sem ícone no dock: vai para o meio dele.
        let (x, size) = match d.apps.iter().position(|a| a.windows.contains(&win)).and_then(|i| slots.get(i)) {
            Some(s) => (s.x, s.size),
            None => ((l + r) as f32 / 2.0 - d.m.base / 2.0, d.m.base),
        };
        let bottom = d.pos.y + (b as f32 - d.m.pad).round() as i32;
        let (x, size) = (d.pos.x + x.round() as i32, size.round() as i32);
        Some(RECT { left: x, top: bottom - size, right: x + size, bottom })
    })
    .flatten()
}

fn with_dock<R>(hwnd: HWND, f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    // try_borrow_mut: chamadas do Windows podem reentrar no wndproc.
    DOCKS.with(|docks| {
        let mut docks = docks.try_borrow_mut().ok()?;
        docks.iter_mut().find(|dock| dock.hwnd == hwnd).map(f)
    })
}

fn with_docks(mut f: impl FnMut(&mut Dock)) {
    DOCKS.with(|docks| {
        if let Ok(mut docks) = docks.try_borrow_mut() {
            for dock in docks.iter_mut() {
                f(dock);
            }
        }
    });
}

pub fn reload_pins() {
    with_docks(|dock| {
        dock.apps = apps::load_pinned(dock.icon_size);
        let _ = apps::refresh(&mut dock.apps, dock.icon_size);
        dock.redraw();
    });
}

fn with_dock_on_monitor<R>(monitor: HMONITOR, f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    DOCKS.with(|docks| {
        let mut docks = docks.try_borrow_mut().ok()?;
        let index = docks
            .iter()
            .position(|dock| dock.monitor == monitor)
            .or_else(|| docks.iter().position(|dock| dock.primary))
            .or_else(|| (!docks.is_empty()).then_some(0))?;
        docks.get_mut(index).map(f)
    })
}

fn hide_tip(hwnd: HWND) {
    with_dock(hwnd, |d| d.tip = false);
    tooltip::hide();
}

fn docks_animating() -> bool {
    DOCKS.with_borrow(|docks| docks.iter().any(|dock| dock.animating))
}

fn step_docks() {
    with_docks(|dock| {
        if dock.animating {
            dock.step();
        }
    });
}

fn display_monitors() -> Vec<(HMONITOR, RECT, bool)> {
    unsafe extern "system" fn add(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<(HMONITOR, RECT, bool)>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            list.push((monitor, info.rcMonitor, info.dwFlags & MONITORINFOF_PRIMARY != 0));
        }
        BOOL(1)
    }

    let mut monitors: Vec<(HMONITOR, RECT, bool)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut monitors as *mut _ as isize));
    }
    monitors.sort_by_key(|(_, _, primary)| !*primary);
    monitors
}

fn monitor_scale(monitor: HMONITOR) -> f32 {
    let (mut x, mut y) = (96u32, 96u32);
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_err() {
        x = unsafe { GetDpiForSystem() };
    }
    x as f32 / 96.0
}

unsafe fn create_dock(monitor: HMONITOR, bounds: RECT, primary: bool) -> Option<Dock> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let glass = CreateWindowExW(
            ex | WS_EX_NOREDIRECTIONBITMAP,
            w!("ArcDockWinGlass"),
            w!("ArcDockWinGlass"),
            WS_POPUP,
            bounds.left,
            bounds.bottom - 1,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        let hwnd = match CreateWindowExW(
            ex | WS_EX_LAYERED,
            w!("ArcDockWin"),
            w!("ArcDockWin"),
            WS_POPUP,
            bounds.left,
            bounds.bottom - 1,
            1,
            1,
            Some(glass),
            None,
            Some(instance),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => {
                let _ = DestroyWindow(glass);
                return None;
            }
        };

        let mut dock = Dock::new(hwnd, glass, monitor, bounds, primary);
        dock.appbar_sync();
        dock.refresh();
        dock.redraw();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(Some(hwnd), TIMER_REFRESH, 1000, None);
        let _ = SetTimer(Some(hwnd), TIMER_EDGE, 50, None);
        Some(dock)
    }
}

fn dispose_dock(mut dock: Dock) {
    dock.appbar_remove();
    // Composição antes da janela dela.
    dock.glass_fx = None;
    unsafe {
        let _ = KillTimer(Some(dock.hwnd), TIMER_EDGE);
        let _ = KillTimer(Some(dock.hwnd), TIMER_REFRESH);
        let _ = KillTimer(Some(dock.hwnd), TIMER_GLASS);
        let _ = KillTimer(Some(dock.hwnd), TIMER_MONITORS);
        let _ = DestroyWindow(dock.hwnd);
        let _ = DestroyWindow(dock.glass);
    }
    drop(dock);
}

fn mouse_x(lp: LPARAM) -> f32 {
    (lp.0 & 0xffff) as i16 as f32
}

fn mouse_y(lp: LPARAM) -> f32 {
    ((lp.0 >> 16) & 0xffff) as i16 as f32
}

/// Liga ou desliga a barra superior em tempo de execução (opção das Configurações).
/// Desligada, a barra é destruída de verdade (janelas, vidro, timers, ganchos e reserva do
/// topo) e o host da bandeja para: os apps voltam a registrar os ícones no Explorer.
pub fn set_topbar_enabled(on: bool) {
    config::set_topbar_enabled(on);
    if on {
        topbar::create();
        start_tray();
    } else {
        tray::stop();
        topbar::destroy();
    }
    // As ferramentas voltam para o dock (ou saem dele) junto com a barra.
    apply_settings(false);
}

/// Liga ou desliga o modo barra de tarefas: refaz as métricas e a reserva da borda de baixo.
pub fn set_taskbar_mode(on: bool) {
    config::set_taskbar_mode(on);
    apply_settings(true);
}

/// Bandeja do sistema na topbar: os apps registram os ícones em nós (tray.rs) e a barra
/// mostra e repassa os cliques.
fn start_tray() {
    fn push() {
        // Ícone sem imagem vira um espaço vazio, para os índices baterem com os de tray.rs.
        let px = tray_px();
        let icons = tray::icons()
            .into_iter()
            .filter_map(|t| {
                let mut icon = t.icon.or_else(|| tiny_skia::Pixmap::new(px, px))?;
                if !config::tray_color() {
                    grayscale(&mut icon);
                }
                let shown = colordb::tray_shown(&t.key).unwrap_or(true);
                Some(topbar::TrayEntry { icon, tip: t.tip, key: t.key, shown, visible: shown })
            })
            .collect();
        topbar::set_tray(icons);
    }
    /// Tons de cinza (alfa pré-multiplicado: a média ponderada continua válida).
    fn grayscale(p: &mut tiny_skia::Pixmap) {
        for c in p.data_mut().chunks_exact_mut(4) {
            let y = (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32).round() as u8;
            c[..3].fill(y);
        }
    }
    fn clicked(index: usize, button: topbar::TrayButton, anchor: POINT) {
        let b = match button {
            topbar::TrayButton::Left => tray::TrayButton::Left,
            topbar::TrayButton::Right => tray::TrayButton::Right,
            topbar::TrayButton::Double => tray::TrayButton::Double,
        };
        tray::click(index, b, anchor);
    }
    fn tray_px() -> u32 {
        (16.0 * unsafe { GetDpiForSystem() } as f32 / 96.0).round() as u32
    }
    topbar::on_tray_click(clicked);
    if tray::start(tray_px(), push).is_ok() {
        push();
    }
}

/// Inicia com o Windows (opção das Configurações): ligado, grava o caminho deste exe em
/// HKCU\...\Run (só se mudou); desligado, apaga o valor.
pub fn autostart() {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    if !config::autostart() {
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, w!("ArcDockWin"));
        }
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    unsafe {
        let same = RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("ArcDockWin"),
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
        .is_ok()
            && buf[..(size as usize / 2)] == value[..];
        if !same {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                w!("ArcDockWin"),
                REG_SZ.0,
                Some(value.as_ptr() as *const c_void),
                (value.len() * 2) as u32,
            );
        }
    }
}

pub fn light_theme() -> bool {
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut c_void),
            Some(&mut size),
        )
    };
    ok.is_ok() && value != 0
}

/// Cor de destaque do Windows (no registro vem como ABGR).
pub fn accent_color() -> Option<[u8; 4]> {
    // A paleta de destaque do Windows (8 tons, do mais claro ao mais escuro): os apps nativos usam
    // o "claro 2" no tema escuro e o "escuro 1" no claro. O AccentColor do DWM pode estar preto
    // (cor da barra de título) mesmo com outro destaque escolhido, então fica só de reserva.
    let mut pal = [0u8; 32];
    let mut size = pal.len() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(pal.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if ok.is_ok() && size >= 32 {
        let i = if light_theme() { 4 } else { 1 } * 4;
        return Some([pal[i], pal[i + 1], pal[i + 2], 255]);
    }
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut c_void),
            Some(&mut size),
        )
    };
    ok.is_ok().then(|| [value as u8, (value >> 8) as u8, (value >> 16) as u8, 255])
}

/// Janela em primeiro plano mudou: atualiza o destaque do app em foco na hora.
unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    with_docks(|d| {
        d.cover_dirty = true;
        // O que está atrás do vidro mudou: re-amostra depois que a animação do Windows acaba.
        unsafe {
            SetTimer(Some(d.hwnd), TIMER_GLASS, 500, None);
        }
        if hwnd == d.hwnd || hwnd == d.glass {
            return;
        }
        // Janela ainda não listada (acabou de abrir): atualiza os apps antes.
        if !hwnd.is_invalid() && !d.apps.iter().any(|a| a.windows.contains(&hwnd)) {
            d.refresh();
        }
        d.redraw();
    });
}

/// Janela apareceu, sumiu, mexeu, mudou de título ou foi escondida pelo DWM: marca como velhos
/// `covered` e (menos no movimento) a lista de apps.
unsafe extern "system" fn on_window_change(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    obj: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if !hwnd.is_invalid() && obj == OBJID_WINDOW.0 && child == CHILDID_SELF as i32 {
        with_docks(|dock| {
            dock.cover_dirty = true;
            if event != EVENT_OBJECT_LOCATIONCHANGE {
                dock.apps_dirty = true;
            }
        });
    }
}

/// Menu do botão direito: com `target` (key, source, fixado, janelas, separador depois), as
/// opções do app; sempre "Sair".
/// `anchor`: ponto acima do centro do ícone onde o menu se apoia (sem ícone, abre no mouse).
/// Cópia do item fixado `key` (args, nome, membros) para os painéis de edição.
fn pinned_copy(hwnd: HWND, key: &str) -> Option<App> {
    with_dock(hwnd, |d| {
        d.apps.iter().find(|a| a.key == key).map(|a| App {
            source: a.source.clone(),
            key: a.key.clone(),
            pinned: a.pinned,
            args: a.args.clone(),
            label: a.label.clone(),
            members: a.members.clone(),
            ..Default::default()
        })
    })
    .flatten()
}

/// Menu de um grupo ou modo de trabalho.
unsafe fn group_menu(hwnd: HWND, key: &str, source: &str, anchor: Option<POINT>) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |id: usize, t: &str| {
            let t = HSTRING::from(crate::i18n::tr(t));
            let _ = AppendMenuW(menu, MF_STRING, id, &t);
        };
        let group = apps::is_group(source);
        add(MENU_RUN, if group { "Abrir todos" } else { "Abrir os apps do modo" });
        add(MENU_EDIT, "Editar…");
        if group {
            add(MENU_UNGROUP, "Desfazer grupo");
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(MENU_PIN, "Remover do dock");
        let pt = anchor.unwrap_or_else(|| {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            p
        });
        let _ = SetForegroundWindow(hwnd);
        MENU_OPEN.store(true, Ordering::Relaxed);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_CENTERALIGN, pt.x, pt.y, None, hwnd, None);
        MENU_OPEN.store(false, Ordering::Relaxed);
        let _ = DestroyMenu(menu);
        let Some(a) = pinned_copy(hwnd, key) else { return };
        match cmd.0 as usize {
            MENU_RUN => a.members.iter().for_each(|m| apps::launch(apps::line_source(&m.replace(';', "|")), "")),
            MENU_EDIT => tools::edit(&a, pt),
            MENU_UNGROUP => tools::ungroup(&a),
            MENU_PIN => {
                apps::replace_line(&a.source, None);
                reload_pins();
            }
            _ => {}
        }
    }
}

unsafe fn context_menu(hwnd: HWND, target: Option<(String, String, bool, Vec<HWND>, bool)>, anchor: Option<POINT>) {
    unsafe {
        if let Some((key, source, ..)) = &target
            && (apps::is_group(source) || apps::is_mode(source))
        {
            group_menu(hwnd, key, source, anchor);
            return;
        }
        let Ok(menu) = CreatePopupMenu() else { return };
        let fg = GetForegroundWindow();
        let groups = tools::groups();
        if let Some((_, source, pinned, windows, sep)) = &target {
            if windows.len() >= 2 {
                for (k, &win) in windows.iter().enumerate() {
                    let flags = if win == fg { MF_STRING | MF_CHECKED } else { MF_STRING };
                    let title = HSTRING::from(apps::menu_title(win));
                    let _ = AppendMenuW(menu, flags, MENU_WINDOW + k, &title);
                }
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            if !windows.is_empty() {
                let text = HSTRING::from(crate::i18n::tr("Nova janela"));
                let _ = AppendMenuW(menu, MF_STRING, MENU_NEW, &text);
            }
            let text = HSTRING::from(crate::i18n::tr("Executar como administrador"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_ADMIN, &text);
            if !source.starts_with(apps::APPS_FOLDER) {
                let text = HSTRING::from(crate::i18n::tr("Abrir local do arquivo"));
                let _ = AppendMenuW(menu, MF_STRING, MENU_LOCATION, &text);
            }
            let text = HSTRING::from(crate::i18n::tr("Mais opções…"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_MORE, &text);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let pin = HSTRING::from(crate::i18n::tr(if *pinned { "Desafixar do dock" } else { "Fixar no dock" }));
            let _ = AppendMenuW(menu, MF_STRING, MENU_PIN, &pin);
            if *pinned {
                let text = if *sep { "Remover separador depois" } else { "Adicionar separador depois" };
                let text = HSTRING::from(crate::i18n::tr(text));
                let _ = AppendMenuW(menu, MF_STRING, MENU_SEP, &text);
                let text = HSTRING::from(crate::i18n::tr("Editar atalho…"));
                let _ = AppendMenuW(menu, MF_STRING, MENU_EDIT, &text);
                // Submenus "Adicionar a um grupo" e "Adicionar a um modo de trabalho".
                for (mode, new_id, title, new_text) in [
                    (false, MENU_NEW_GROUP, "Adicionar a um grupo", "Novo grupo"),
                    (true, MENU_NEW_MODE, "Adicionar a um modo de trabalho", "Novo modo de trabalho"),
                ] {
                    let Ok(sub) = CreatePopupMenu() else { continue };
                    for (k, (src, name)) in groups.iter().enumerate() {
                        if apps::is_mode(src) == mode {
                            let _ = AppendMenuW(sub, MF_STRING, MENU_TO_GROUP + k, &HSTRING::from(name.as_str()));
                        }
                    }
                    if groups.iter().any(|(src, _)| apps::is_mode(src) == mode) {
                        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                    let _ = AppendMenuW(sub, MF_STRING, new_id, &HSTRING::from(crate::i18n::tr(new_text)));
                    let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(crate::i18n::tr(title)));
                }
            }
            match windows.len() {
                0 => {}
                1 => {
                    let text = HSTRING::from(crate::i18n::tr("Fechar janela"));
                    let _ = AppendMenuW(menu, MF_STRING, MENU_CLOSE, &text);
                }
                n => {
                    let text = HSTRING::from(crate::i18n::tr(&format!("Fechar {n} janelas")));
                    let _ = AppendMenuW(menu, MF_STRING, MENU_CLOSE, &text);
                }
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        if matches!(update::status(), update::Status::Available(_)) {
            let text = HSTRING::from(crate::i18n::tr("Atualizar o ArcDockWin"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_UPDATE, &text);
        }
        // Ferramentas: ligar e desligar direto do dock.
        if let Ok(sub) = CreatePopupMenu() {
            for (k, (key, name)) in MENU_TOOL_KEYS.iter().enumerate() {
                let flags = if extras::on(key) { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(sub, flags, MENU_TOOLS + k, &HSTRING::from(crate::i18n::tr(name)));
            }
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(crate::i18n::tr("Ferramentas no dock")));
        }
        let settings = HSTRING::from(crate::i18n::tr("Configurações…"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, &settings);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let quit = HSTRING::from(crate::i18n::tr("Sair do ArcDockWin"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, &quit);

        let (pt, align) = match anchor {
            Some(p) => (p, TPM_CENTERALIGN),
            None => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                (p, TPM_LEFTALIGN)
            }
        };
        let _ = SetForegroundWindow(hwnd);
        MENU_OPEN.store(true, Ordering::Relaxed);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | align,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        MENU_OPEN.store(false, Ordering::Relaxed);
        let _ = DestroyMenu(menu);

        let cmd = cmd.0 as usize;
        if cmd == MENU_QUIT {
            log::line("saída pelo menu (Sair)");
            let _ = DestroyWindow(hwnd);
            return;
        }
        if (MENU_TOOLS..MENU_TOOLS + MENU_TOOL_KEYS.len()).contains(&cmd) {
            if let Some(i) = extras::index(MENU_TOOL_KEYS[cmd - MENU_TOOLS].0) {
                extras::toggle(i);
            }
            return;
        }
        if cmd == MENU_SETTINGS {
            settings::open();
            return;
        }
        if cmd == MENU_UPDATE {
            update::install();
            return;
        }
        let Some((key, source, pinned, windows, _)) = target else { return };
        match cmd {
            MENU_EDIT => {
                if let Some(a) = pinned_copy(hwnd, &key) {
                    tools::edit(&a, pt);
                }
                return;
            }
            MENU_NEW_GROUP | MENU_NEW_MODE => {
                tools::new_group(&source, cmd == MENU_NEW_MODE);
                return;
            }
            c if (MENU_TO_GROUP..MENU_TO_GROUP + 100).contains(&c) => {
                if let Some((g, _)) = groups.get(c - MENU_TO_GROUP) {
                    tools::add_to_group(&source, g);
                }
                return;
            }
            MENU_NEW => {
                ShellExecuteW(None, w!("open"), &HSTRING::from(&source), None, None, SW_SHOWNORMAL);
                return;
            }
            MENU_ADMIN => {
                ShellExecuteW(None, w!("runas"), &HSTRING::from(&source), None, None, SW_SHOWNORMAL);
                return;
            }
            MENU_LOCATION => {
                let args = HSTRING::from(format!("/select,\"{source}\""));
                ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, None, SW_SHOWNORMAL);
                return;
            }
            MENU_MORE => {
                apps::shell_menu(hwnd, &source, pt, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | align);
                return;
            }
            MENU_PIN => {
                with_dock(hwnd, |d| apps::set_pinned(&mut d.apps, &key, !pinned));
            }
            MENU_SEP => {
                with_dock(hwnd, |d| apps::toggle_separator(&mut d.apps, &key));
            }
            MENU_CLOSE => {
                for &win in &windows {
                    let _ = PostMessageW(Some(win), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            c if c >= MENU_WINDOW => {
                if let Some(&win) = windows.get(c - MENU_WINDOW) {
                    apps::focus_window(win);
                }
            }
            _ => return,
        }
        if cmd == MENU_PIN || cmd == MENU_SEP {
            reload_pins();
        } else {
            with_docks(|d| {
                let _ = d.refresh();
                d.redraw();
            });
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // Submenus do menu do Windows ("Mais opções…"), como "Abrir com", se preenchem sozinhos.
        if let Some(r) = apps::shell_menu_msg(msg, wp, lp) {
            return r;
        }
        match msg {
            WM_TRASH => {
                stacks::trash_notified(wp.0, lp.0);
                with_docks(|dock| dock.trash_dirty = true);
                LRESULT(0)
            }
            WM_LAUNCHER => {
                launcher::toggle();
                LRESULT(0)
            }
            update::WM_UPDATE => {
                if wp.0 == 1 {
                    update::relaunch(hwnd);
                } else {
                    settings::refresh();
                }
                LRESULT(0)
            }
            WM_DOCK_APPBAR => {
                // Outra AppBar (ou o Explorer) mudou de lugar: pede a faixa de baixo de novo.
                if wp.0 as u32 == ABN_POSCHANGED {
                    with_dock(hwnd, |d| d.appbar_sync());
                }
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_DROPFILES => {
                dropped(hwnd, wp);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                // App com janelas abertas sob o mouse (2+, ou 1 com a opção ligada): a prévia delas abre depois de uma pequena espera.
                let preview_target = with_dock(hwnd, |d| {
                    if d.drag.busy() {
                        return None;
                    }
                    let i = d.hit(mouse_x(lp))?;
                    let app = d.apps.get(i).filter(|a| a.windows.len() >= preview::min_windows())?;
                    Some(preview::Target { key: app.key.clone(), windows: app.windows.clone(), anchor: d.menu_anchor(i)? })
                })
                .flatten();
                preview::hover(preview_target);
                with_dock(hwnd, |d| {
                    d.mx_target = mouse_x(lp);
                    // O ícone arrastado deve continuar colado ao cursor.
                    if d.drag.busy() {
                        d.mx = d.mx_target;
                    } else if (d.mx_target - d.mx).abs() > 0.25 {
                        d.start_anim();
                    }
                    if !d.tracking {
                        d.tracking = true;
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    d.drag_move(d.mx_target, mouse_y(lp));
                    d.set_hover(1.0);
                    d.tip = true;
                    d.update_tip();
                    if !d.animating {
                        d.redraw();
                    }
                });
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                preview::dock_left();
                with_dock(hwnd, |d| {
                    d.tracking = false;
                    d.tip = false;
                    tooltip::hide();
                    // Com o mouse capturado no arrasto, o zoom fica até soltar.
                    if d.drag.busy() {
                        return;
                    }
                    d.set_hover(0.0);
                });
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                hide_tip(hwnd);
                // A wheel scroll over a grouped app cycles through that app's windows.
                let mut point = POINT {
                    x: (lp.0 & 0xffff) as i16 as i32,
                    y: ((lp.0 >> 16) & 0xffff) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut point);
                preview::dismiss();
                let windows = with_dock(hwnd, |d| {
                    let i = d.hit(point.x as f32)?;
                    let app = d.apps.get(i)?;
                    (app.windows.len() > 1).then(|| app.windows.clone())
                })
                .flatten();
                if let Some(windows) = windows {
                    apps::cycle_window(&windows, (wp.0 >> 16) as i16 >= 0);
                    with_dock(hwnd, |d| d.redraw());
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wp.0 == TIMER_MONITORS {
                    let _ = KillTimer(Some(hwnd), TIMER_MONITORS);
                    rebuild_docks();
                    return LRESULT(0);
                }
                let language_changed = wp.0 == TIMER_REFRESH && i18n::refresh_language();
                if language_changed {
                    topbar::language_changed();
                }
                with_dock(hwnd, |d| match wp.0 {
                    TIMER_EDGE => d.edge_tick(),
                    TIMER_GLASS => {
                        let _ = KillTimer(Some(d.hwnd), TIMER_GLASS);
                        d.nudge_glass();
                    },
                    TIMER_REFRESH => {
                        if d.primary {
                            taskbar::ensure_hidden();
                        }
                        if d.refresh_tick() || language_changed {
                            d.redraw();
                        }
                    }
                    _ => {}
                });
                if language_changed {
                    with_docks(|dock| dock.redraw());
                }
                LRESULT(0)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                let _ = SetTimer(Some(hwnd), TIMER_MONITORS, 250, None);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                hide_tip(hwnd);
                with_dock(hwnd, |d| d.drag_down(mouse_x(lp), mouse_y(lp)));
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with_dock(hwnd, |d| d.drag_up());
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                preview::dismiss();
                // Foi um arrasto, não um clique.
                if with_dock(hwnd, |d| d.drag_up()).unwrap_or(false) {
                    reload_pins();
                    return LRESULT(0);
                }
                // Pilhas da ponta (Downloads, Lixeira).
                if let Some((source, anchor)) = with_dock(hwnd, |d| d.stack_pick(mouse_x(lp), mouse_y(lp))).flatten() {
                    stacks::click(&source, anchor);
                    return LRESULT(0);
                }
                let target = with_dock(hwnd, |d| {
                    if d.refresh() {
                        d.redraw();
                    }
                    // get: depois do refresh o índice pode cair numa pilha.
                    let i = d.hit(mouse_x(lp))?;
                    let a = d.apps.get(i)?;
                    let copy = App {
                        source: a.source.clone(),
                        windows: a.windows.clone(),
                        args: a.args.clone(),
                        label: a.label.clone(),
                        members: a.members.clone(),
                        ..Default::default()
                    };
                    Some((copy, d.menu_anchor(i)))
                })
                .flatten();
                if let Some((a, anchor)) = target {
                    let anchor = anchor.unwrap_or_default();
                    if apps::is_group(&a.source) {
                        tools::open_group(&a, anchor);
                    } else if apps::is_mode(&a.source) {
                        tools::run_mode(&a);
                    } else if a.windows.is_empty()
                        && extras::on("pin_folder_stack")
                        && std::path::Path::new(&a.source).is_dir()
                    {
                        tools::open_folder(&a.source, anchor);
                    } else if a.windows.is_empty() && !a.args.is_empty() {
                        apps::launch(&a.source, &a.args);
                    } else {
                        apps::activate(&a.source, &a.windows);
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                hide_tip(hwnd);
                preview::dismiss();
                if let Some((source, anchor)) = with_dock(hwnd, |d| d.stack_pick(mouse_x(lp), mouse_y(lp))).flatten() {
                    MENU_OPEN.store(true, Ordering::Relaxed);
                    stacks::context_menu(hwnd, &source, anchor);
                    MENU_OPEN.store(false, Ordering::Relaxed);
                    with_dock(hwnd, |d| if d.refresh() { d.redraw() });
                    return LRESULT(0);
                }
                // Botão Iniciar: o menu do Win+X, como no Windows.
                let on_start = with_dock(hwnd, |d| {
                    d.hit(mouse_x(lp)).and_then(|i| d.apps.get(i)).is_some_and(|a| a.source == apps::START)
                })
                .unwrap_or(false);
                if on_start {
                    apps::open_quick_link();
                    return LRESULT(0);
                }
                // App sob o mouse; fora de um ícone, só "Sair".
                let (target, anchor) = with_dock(hwnd, |d| {
                    if d.refresh() {
                        d.redraw();
                    }
                    let i = d.hit(mouse_x(lp));
                    let target = i
                        .and_then(|i| d.apps.get(i))
                        .filter(|a| a.source != apps::START)
                        .map(|a| (a.key.clone(), a.source.clone(), a.pinned, a.windows.clone(), a.sep_after));
                    (target, i.and_then(|i| d.menu_anchor(i)))
                })
                .unwrap_or((None, None));
                context_menu(hwnd, target, anchor);
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                // Tema claro/escuro ou cor de destaque mudou: refaz as cores do dock.
                with_dock(hwnd, |d| {
                    d.theme = Theme::new(light_theme(), accent_color());
                    d.redraw();
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // Sem tratar, o DefWindowProc destrói a janela e o dock sai: fica no log quem pediu.
            WM_CLOSE => {
                log::line("WM_CLOSE recebido (outro programa pediu para fechar o dock)");
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_ENDSESSION => {
                if wp.0 != 0 && !SHUTTING_DOWN.load(Ordering::Acquire) {
                    log::line("fim da sessão do Windows (desligar, reiniciar ou sair)");
                    // O Windows pode terminar o processo assim que o handler retornar.
                    teardown();
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                if !REBUILDING_DOCKS.load(Ordering::Acquire)
                    && !SHUTTING_DOWN.load(Ordering::Acquire)
                {
                    log::line("janela do dock destruída: saindo");
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ if attention::is_hook(msg) => {
                if attention::handle(wp, lp) {
                    with_docks(|d| {
                        if attention::bouncing() {
                            d.start_anim();
                        }
                        d.redraw();
                    });
                }
                LRESULT(0)
            }
            _ if msg == TASKBAR_CREATED.load(Ordering::Relaxed) && msg != 0 => {
                // O Explorer reiniciou e recriou a barra: esconde de novo e devolve à barra de
                // cima a reserva do topo da tela, que ele esqueceu (uma vez, pelo dock principal).
                if with_dock(hwnd, |dock| dock.primary).unwrap_or(false) {
                    taskbar::hide();
                    topbar::explorer_restarted();
                    // O Explorer também esqueceu a reserva do dock no modo barra de tarefas.
                    with_docks(|d| {
                        d.appbar = false;
                        d.appbar_sync();
                    });
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static REBUILDING_DOCKS: AtomicBool = AtomicBool::new(false);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Menu do botão direito aberto: o dock não some enquanto ele estiver na tela.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// Última janela em primeiro plano fora do dock (HWND como número).
static LAST_FG: AtomicIsize = AtomicIsize::new(0);

unsafe fn register(hinst: HINSTANCE, name: PCWSTR, proc: WNDPROC) -> windows::core::Result<()> {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: hinst,
            lpszClassName: name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        Ok(())
    }
}

unsafe extern "system" fn glass_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

use windows::Win32::Foundation::HINSTANCE;

fn main() -> windows::core::Result<()> {
    // Janela de pré-visualização: processo à parte, que sai ao fechar (quicklook.rs).
    if peek::run_if_requested() {
        return Ok(());
    }
    if guard::run_if_requested() || wallpaper::preview_if_requested() {
        return Ok(());
    }
    lifelog::install();
    lifelog::line("iniciando");
    let r = run();
    match &r {
        Ok(()) => lifelog::line("saiu"),
        Err(e) => lifelog::line(&format!("saiu com erro: {e}")),
    }
    r
}

/// Aberto logo depois de ligar o PC (pela lista de inicialização): espera a área de trabalho
/// do Windows ficar pronta (até 90 s), senão o dock nasce sem monitor nem barra para esconder.
fn wait_for_shell() {
    let boot = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } < 10 * 60 * 1000;
    if !boot {
        return;
    }
    let ready = || unsafe { FindWindowW(w!("Shell_TrayWnd"), None).is_ok() && FindWindowW(w!("Progman"), None).is_ok() };
    for i in 0..180 {
        if ready() {
            if i > 0 {
                lifelog::line(&format!("área de trabalho pronta depois de {} s", i / 2));
                // Um respiro para o Explorador terminar de montar a barra e os monitores.
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    lifelog::line("a área de trabalho não ficou pronta em 90 s; seguindo assim mesmo");
}

fn run() -> windows::core::Result<()> {
    wait_for_shell();
    i18n::initialize();
    update::after_update();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        // Uma cópia só.
        let _single = windows::Win32::System::Threading::CreateMutexW(None, true, w!("ArcDockWin.Single"))?;
        if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
            log::line("outra cópia já está aberta: esta sai");
            return Ok(());
        }
        log::line(&format!("início (versão {})", env!("CARGO_PKG_VERSION")));

        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        register(hinst, w!("ArcDockWinGlass"), Some(glass_proc))?;
        register(hinst, w!("ArcDockWin"), Some(wndproc))?;

        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        guard::spawn();
        // Uma vez só: os fixados da barra do Windows entram no dock antes de ela sumir.
        if !config::pins_imported() {
            apps::import_taskbar_pins();
            config::set_pins_imported();
        }
        taskbar::hide();
        // Logo depois de ligar, monitor ou vidro podem ainda não estar prontos: tenta por 60 s.
        let mut docks: Vec<Dock> = Vec::new();
        for attempt in 0..30 {
            let mut monitors = display_monitors();
            if !config::dock_all_monitors() {
                monitors.retain(|(_, _, primary)| *primary);
            }
            let found = monitors.len();
            docks = monitors
                .into_iter()
                .filter_map(|(monitor, bounds, primary)| create_dock(monitor, bounds, primary))
                .collect();
            if !docks.is_empty() {
                if attempt > 0 {
                    lifelog::line(&format!("dock criado na tentativa {}", attempt + 1));
                }
                break;
            }
            lifelog::line(&format!("não deu para criar o dock ({found} monitor(es)); tentando de novo"));
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if docks.is_empty() {
            log::line("nenhum dock criado (nenhum monitor ou janela recusada): saindo");
            teardown();
            return Ok(());
        }
        lifelog::line("aberto");
        let main_hwnd = docks
            .iter()
            .find(|dock| dock.primary)
            .map(|dock| dock.hwnd)
            .unwrap_or(docks[0].hwnd);
        DOCKS.with(|all| *all.borrow_mut() = docks);
        attention::register(main_hwnd);
        stacks::watch_trash(main_hwnd, WM_TRASH);

        // Sem a barra superior nada dela é criado (janelas, timers, módulos, bandeja).
        if config::topbar_enabled() {
            topbar::create();
            start_tray();
        }
        wallpaper::apply();
        // Miniaturas da galeria (placa de vídeo + memória): só para quem usa o plano de
        // fundo animado; os outros as geram ao abrir a galeria.
        if wallpaper::current_name().is_some() {
            wallpaper::prewarm();
        }
        minimize::init();
        winkey::config_changed();
        launcher::preload();
        autostart();
        update::start(main_hwnd);
        // Funções extras ligadas nas Configurações (desligadas não criam nada).
        clipboard::sync();
        tools::sync();
        zones::sync();
        quicklook::sync();
        progress::sync();
        shake::sync();
        with_docks(|d| drop_target(d.hwnd));
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        // Minimizar/restaurar também muda o que está atrás do vidro.
        let _ = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        // O que encosta no dock (auto-esconder) e a lista de apps só mudam com estes eventos.
        for (from, to) in [
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            let _ = SetWinEventHook(from, to, None, Some(on_window_change), 0, 0, WINEVENT_OUTOFCONTEXT);
        }

        // Parado: espera mensagens. Animando: um quadro por atualização da tela (DwmFlush
        // espera o próximo quadro do compositor), na taxa do monitor (60, 120, 144 Hz...).
        let mut msg = MSG::default();
        'pump: loop {
            if docks_animating() || minimize::busy() {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'pump;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                step_docks();
                minimize::frame();
                let _ = DwmFlush();
            } else {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        teardown();
    }
    Ok(())
}

/// Desmonta as janelas que ainda estão nas `thread_local` enquanto o processo está de pé.
/// Sem isso, elas só caíam no fim do `ExitProcess`, na limpeza das `thread_local`, e destruir
/// janelas ali derruba o processo (0xC000000D no ntdll): toda saída virava um travamento.
unsafe fn teardown() {
    if SHUTTING_DOWN.swap(true, Ordering::AcqRel) {
        return;
    }
    with_docks(|d| d.appbar_remove());
    tray::stop();
    topbar::destroy();
    taskbar::restore();
    preview::shutdown();
    tooltip::shutdown();
    minimize::shutdown();
    progress::shutdown();
    shake::shutdown();
    brightness::restore_all();
    wallpaper::shutdown();
    panel::close();
    let docks = DOCKS.with(|d| d.try_borrow_mut().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default());
    docks.into_iter().for_each(dispose_dock);
    topbar::reset_shared_d2d();
    glass::shutdown();
    log::line("saída limpa");
}
