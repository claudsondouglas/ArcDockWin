//! Ações de energia do menu do sistema: bloquear, suspender, sair, reiniciar e desligar.

use std::os::windows::process::CommandExt;

use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;


pub const LOCK: u32 = 1;
pub const SLEEP: u32 = 2;
pub const SIGN_OUT: u32 = 3;
pub const RESTART: u32 = 4;
pub const SHUTDOWN: u32 = 5;
/// Linha da bateria: abre as opções de energia do Windows.
const SETTINGS: u32 = 6;

/// `shutdown.exe` sem janela de console. Sem /f: apps com trabalho não salvo ainda podem pedir
/// para salvar.
fn shutdown(args: &[&str]) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("shutdown").args(args).creation_flags(CREATE_NO_WINDOW).spawn();
}


/// Executa a ação `id` ([`LOCK`], [`SLEEP`], [`SIGN_OUT`], [`RESTART`] ou [`SHUTDOWN`]).
pub fn run(id: u32) {
    unsafe {
        match id {
            LOCK => {
                let _ = LockWorkStation();
            }
            SLEEP => {
                SetSuspendState(false, false, false);
            }
            SIGN_OUT => shutdown(&["/l"]),
            RESTART => shutdown(&["/r", "/t", "0"]),
            SHUTDOWN => shutdown(&["/s", "/t", "0"]),
            SETTINGS => {
                use windows::Win32::UI::Shell::ShellExecuteW;
                use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
                ShellExecuteW(None, windows::core::w!("open"), windows::core::w!("ms-settings:powersleep"), None, None, SW_SHOWNORMAL);
            }
            _ => {}
        }
    }
}
