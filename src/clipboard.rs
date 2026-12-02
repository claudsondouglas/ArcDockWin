//! Área de transferência: texto para colar nos campos dos painéis e cópia de arquivos.

use std::path::PathBuf;

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

/// Texto da área de transferência (até 8192 caracteres), ou `None` se não houver texto.
pub fn paste_text() -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        OpenClipboard(None).ok()?;
        let mut out = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                let max = GlobalSize(g) / 2;
                let n = (0..max).take_while(|&i| *p.add(i) != 0).count().min(8192);
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                let _ = GlobalUnlock(g);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

/// Copia arquivos (para colar no Explorador).
pub fn set_files(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    // DROPFILES { pFiles: 20, pt, fNC, fWide: 1 } + lista de caminhos terminada em dois zeros.
    let mut b: Vec<u8> = Vec::new();
    b.extend(20u32.to_le_bytes());
    b.extend([0u8; 12]);
    b.extend(1u32.to_le_bytes());
    for p in paths {
        for c in p.to_string_lossy().encode_utf16().chain([0]) {
            b.extend(c.to_le_bytes());
        }
    }
    b.extend([0, 0]);
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, b.len()) else { return };
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            return;
        }
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        let _ = GlobalUnlock(g);
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let _ = SetClipboardData(CF_HDROP, Some(HANDLE(g.0)));
        let _ = CloseClipboard();
    }
}
