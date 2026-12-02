//! Diário curto de início, saída e travamentos (no `arcdockwin.log`), opção "Registro de diagnóstico", ligada por padrão,
//! e com no máximo ~200 linhas: quando o dock não abre com o Windows ou cai, dá para saber
//! por quê.


use windows::Win32::Foundation::HMODULE;

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_POINTERS, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::core::PCWSTR;

/// Uma linha no diário do dock (`arcdockwin.log`, o mesmo do original), com há quanto tempo
/// o Windows ligou (ajuda a ver se o dock subiu junto com o PC).
pub fn line(msg: &str) {
    if !crate::extras::on("diag_log") {
        return;
    }
    let up = unsafe { GetTickCount64() } / 1000 / 60;
    crate::log::line(&format!("{msg} (Windows ligado há {up} min)"));
}

/// Módulo e deslocamento de um endereço ("ntdll.dll+0x75427").
fn where_is(addr: usize) -> String {
    unsafe {
        let mut m = HMODULE::default();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, PCWSTR(addr as *const u16), &mut m).is_err() {
            return format!("0x{addr:X}");
        }
        let mut buf = [0u16; 260];
        let n = GetModuleFileNameW(Some(m), &mut buf) as usize;
        let full = String::from_utf16_lossy(&buf[..n]);
        let name = full.rsplit('\\').next().unwrap_or(&full).to_string();
        format!("{name}+0x{:X}", addr - m.0 as usize)
    }
}

unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let (code, at) = info
            .as_ref()
            .and_then(|i| i.ExceptionRecord.as_ref())
            .map(|r| (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize))
            .unwrap_or((0, 0));
        let mut frames = [std::ptr::null_mut(); 40];
        let n = RtlCaptureStackBackTrace(0, &mut frames, None) as usize;
        let stack: Vec<String> = frames[..n].iter().map(|&f| where_is(f as usize)).collect();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        line(&format!("TRAVOU: código 0x{code:08X} em {} (thread {thread})\n    pilha: {}", where_is(at), stack.join(" < ")));
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// Liga o registro de travamentos (o Windows ainda mostra/relata o erro normalmente).
pub fn install() {
    if !crate::extras::on("diag_log") {
        return;
    }
    unsafe {
        SetUnhandledExceptionFilter(Some(on_crash));
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        line(&format!("PÂNICO: {p}"));
        prev(p);
    }));
}
