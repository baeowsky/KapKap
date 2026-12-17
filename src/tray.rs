//! Ikona w zasobniku systemowym (obok zegara) i jej menu.

use std::ptr::null;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Komunikat, którym ikona zgłasza kliknięcia.
pub const WM_TRAY: u32 = WM_APP + 1;

pub const MENU_OPEN: usize = 1;
pub const MENU_TAKE: usize = 2;
pub const MENU_QUIT: usize = 3;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

pub fn add(hwnd: HWND, icon: HICON) {
    let mut d = data(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = icon;
    for (to, from) in d.szTip.iter_mut().zip("KapKap — przypomnienie o kroplach".encode_utf16()) {
        *to = from;
    }
    unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
}

pub fn remove(hwnd: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)) };
}

/// Menu pod prawym przyciskiem; zwraca wybraną pozycję (0 = nic).
pub fn menu(hwnd: HWND, can_take: bool) -> usize {
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, MENU_OPEN, crate::wide("Otwórz").as_ptr());
        let take_flags = if can_take { MF_STRING } else { MF_STRING | MF_GRAYED };
        AppendMenuW(menu, take_flags, MENU_TAKE, crate::wide("Biorę krople").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_QUIT, crate::wide("Zakończ").as_ptr());
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // Bez tego menu nie znika po kliknięciu obok.
        SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
        DestroyMenu(menu);
        chosen as usize
    }
}
