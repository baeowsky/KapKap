//! Instalator wbudowany w program: ten sam exe o nazwie "*setup*.exe"
//! instaluje się do %LOCALAPPDATA%\Programs\KapKap (bez uprawnień admina).

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitialize, CLSCTX_INPROC_SERVER};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::wide;

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\KapKap";

fn install_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\KapKap"))
}

fn shortcut_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs\KapKap.lnk"))
}

fn ask(text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("KapKap").as_ptr(), flags) }
}

/// Zamyka działającą kopię, żeby dało się podmienić lub usunąć plik.
fn stop_running() {
    unsafe {
        let window = FindWindowW(wide(crate::CLASS).as_ptr(), null());
        if window.is_null() {
            return;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            TerminateProcess(process, 0);
            WaitForSingleObject(process, 5000);
            CloseHandle(process);
        }
    }
}

pub fn install(quiet: bool) {
    if !quiet && ask("Zainstalować KapKap?\n\nProgram włączy się razem z Windows.", MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    match copy_and_register() {
        Ok(exe) => {
            let _ = std::process::Command::new(exe).spawn();
            if !quiet {
                ask("Gotowe. KapKap jest zainstalowany i już działa.", MB_OK | MB_ICONINFORMATION);
            }
        }
        Err(e) => {
            ask(&format!("Instalacja nie powiodła się.\n\n{e}"), MB_OK | MB_ICONERROR);
        }
    }
}

fn copy_and_register() -> std::io::Result<PathBuf> {
    let missing = || std::io::Error::other("brak folderu AppData");
    let dir = install_dir().ok_or_else(missing)?;
    let exe = dir.join("kapkap.exe");
    stop_running();
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(std::env::current_exe()?, &exe)?;
    create_shortcut(&exe, &shortcut_path().ok_or_else(missing)?)?;
    crate::set_autostart_for(Some(&exe))?;

    set_value("DisplayName", "KapKap")?;
    set_value("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    set_value("Publisher", "baeowsky")?;
    set_value("DisplayIcon", &exe.display().to_string())?;
    set_value("InstallLocation", &dir.display().to_string())?;
    set_value("UninstallString", &format!("\"{}\" --uninstall", exe.display()))?;
    Ok(exe)
}

fn set_value(name: &str, value: &str) -> std::io::Result<()> {
    let data = wide(value);
    let code = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, wide(UNINSTALL_KEY).as_ptr(), wide(name).as_ptr(), REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
    };
    match code {
        0 => Ok(()),
        c => Err(std::io::Error::from_raw_os_error(c as i32)),
    }
}

pub fn uninstall(quiet: bool) {
    if !quiet && ask("Odinstalować KapKap?\n\nHistoria i ustawienia zostaną w %APPDATA%\\KapKap.", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
        return;
    }
    stop_running();
    let _ = crate::set_autostart_for(None);
    if let Some(link) = shortcut_path() {
        let _ = std::fs::remove_file(link);
    }
    unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(UNINSTALL_KEY).as_ptr()) };

    // Działający exe nie może usunąć sam siebie: robi to cmd chwilę po wyjściu.
    // Kasujemy tylko nasz plik i (pusty) folder.
    if let Some(dir) = install_dir() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!(
                "/c ping -n 3 127.0.0.1 >nul & del /q \"{0}\\kapkap.exe\" & rmdir \"{0}\"",
                dir.display()
            ))
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

// ---------- skrót w menu Start (COM bez dodatkowych bibliotek) ----------

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

/// Metoda numer `index` z tablicy wirtualnej obiektu COM.
unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
    let table = *(object as *const *const *const c_void);
    std::mem::transmute_copy(&*table.add(index))
}

fn check(result: i32) -> std::io::Result<()> {
    if result >= 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(result))
    }
}

fn create_shortcut(target: &Path, link_path: &Path) -> std::io::Result<()> {
    type SetPath = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Save = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    unsafe {
        CoInitialize(null());
        let mut link = null_mut();
        check(CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), CLSCTX_INPROC_SERVER, &IID_SHELL_LINK_W, &mut link))?;
        // IShellLinkW::SetPath = 20, IPersistFile::Save = 6.
        let target = wide(&target.to_string_lossy());
        let mut result = method::<SetPath>(link, 20)(link, target.as_ptr());
        let mut file = null_mut();
        if result >= 0 {
            result = method::<Query>(link, 0)(link, &IID_PERSIST_FILE, &mut file);
        }
        if result >= 0 {
            let path = wide(&link_path.to_string_lossy());
            result = method::<Save>(file, 6)(file, path.as_ptr(), 1);
            method::<Release>(file, 2)(file);
        }
        method::<Release>(link, 2)(link);
        check(result)
    }
}
