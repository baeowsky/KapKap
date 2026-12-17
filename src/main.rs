#![windows_subsystem = "windows"]

mod data;
mod install;
mod sound;
mod tray;
mod ui;

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use ui::Id;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "KapKapOkno";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "KapKap";
const WM_MOUSELEAVE_: u32 = 0x02A3;
const TIMER_CLOCK: usize = 1;
const TIMER_ANIM: usize = 2;

/// Co ile sekund powtarzać dzwonek podczas alarmu.
const REPEAT_SECS: u32 = 4;

struct App {
    config: Cell<data::Config>,
    history: RefCell<Vec<data::Entry>>,
    /// Dzień dawki, o którą właśnie dzwonimy (alarm trwa też po północy).
    ringing: RefCell<Option<String>>,
    ring_secs: Cell<u32>,
    wav: RefCell<Vec<u8>>,
    /// Godzina ustawiana strzałkami, jeszcze niezatwierdzona.
    draft: Cell<(u16, u16)>,
    autostart: Cell<bool>,
    dark: Cell<bool>,
    scale: f32,
    hover: Cell<Option<Id>>,
    pressed: Cell<Option<Id>>,
    focus: Cell<Option<Id>>,
    pulse: Cell<f32>,
    icon: HICON,
    /// Komunikat Eksploratora po restarcie paska zadań.
    taskbar_created: u32,
}

thread_local! {
    static APP: Cell<*const App> = const { Cell::new(null()) };
}

fn app() -> Option<&'static App> {
    // Wskaźnik pochodzi z Box::leak i żyje do końca programu.
    APP.with(|a| unsafe { a.get().as_ref() })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn redraw(hwnd: HWND) {
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn set_title(hwnd: HWND, ringing: bool) {
    let title = wide(if ringing { "💧 WEŹ KROPLE!" } else { "KapKap" });
    unsafe { SetWindowTextW(hwnd, title.as_ptr()) };
}

fn now() -> SYSTEMTIME {
    unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    }
}

fn date_of(t: &SYSTEMTIME) -> String {
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

// ---------- dźwięk ----------

impl App {
    fn stop_sound(&self) {
        unsafe { PlaySoundW(null(), null_mut(), 0) };
    }

    fn rebuild_sound(&self) {
        // Najpierw stop: odtwarzanie asynchroniczne czyta z tego bufora.
        self.stop_sound();
        *self.wav.borrow_mut() = sound::chime_wav(self.config.get().volume);
    }

    fn play(&self) {
        let wav = self.wav.borrow();
        unsafe {
            PlaySoundW(wav.as_ptr() as *const u16, null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT)
        };
    }
}

// ---------- alarm ----------

fn flash(hwnd: HWND, on: bool) {
    let info = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: if on { FLASHW_ALL | FLASHW_TIMER } else { FLASHW_STOP },
        uCount: 0,
        dwTimeout: 0,
    };
    unsafe { FlashWindowEx(&info) };
}

fn tick(hwnd: HWND, app: &App) {
    let t = now();
    let today = date_of(&t);
    if app.ringing.borrow().is_none()
        && data::is_due(&app.config.get(), &app.history.borrow(), &today, t.wHour, t.wMinute)
    {
        *app.ringing.borrow_mut() = Some(today);
        app.ring_secs.set(0);
        set_title(hwnd, true);
        unsafe {
            // Pokaż okno bez zabierania fokusu (np. z gry).
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(hwnd, TIMER_ANIM, 50, None);
        }
        flash(hwnd, true);
    }
    if app.ringing.borrow().is_some() {
        let secs = app.ring_secs.get();
        if secs % REPEAT_SECS == 0 {
            app.play();
        }
        app.ring_secs.set(secs.wrapping_add(1));
    }
    redraw(hwnd);
}

fn silence(hwnd: HWND, app: &App) {
    *app.ringing.borrow_mut() = None;
    app.stop_sound();
    unsafe { KillTimer(hwnd, TIMER_ANIM) };
    flash(hwnd, false);
    set_title(hwnd, false);
    redraw(hwnd);
}

fn view(app: &App) -> ui::View {
    let c = app.config.get();
    let t = now();
    let today = date_of(&t);
    let history = app.history.borrow();
    let first = history.iter().map(|e| e.dose_date.as_str()).min().map(str::to_string);
    let day_number = data::days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64);
    let week = std::array::from_fn(|i| {
        let d = day_number - 6 + i as i64;
        let date = data::date_string(d);
        let state = if data::taken_on(&history, &date).is_some() {
            ui::Day::Taken
        } else if date == today {
            ui::Day::Today
        } else if first.as_ref().is_some_and(|f| date > *f) {
            ui::Day::Missed
        } else {
            ui::Day::Unknown
        };
        (data::weekday(d), state)
    });
    ui::View {
        ringing: app.ringing.borrow().is_some(),
        taken_at: data::taken_on(&history, &today)
            .map(|e| e.taken_at.rsplit(' ').next().unwrap_or("").to_string()),
        time: (c.hour, c.minute),
        draft: app.draft.get(),
        volume: c.volume,
        autostart: app.autostart.get(),
        week,
        last_entry: history.last().map(|e| e.taken_at.clone()),
        hover: app.hover.get(),
        pressed: app.pressed.get(),
        focus: app.focus.get(),
        pulse: app.pulse.get(),
    }
}

fn error_box(hwnd: HWND, what: &str, err: std::io::Error) {
    let text = wide(&format!("{what}\n\n{err}"));
    unsafe { MessageBoxW(hwnd, text.as_ptr(), wide("KapKap").as_ptr(), MB_OK | MB_ICONWARNING) };
}

fn take_drops(hwnd: HWND, app: &App) {
    let t = now();
    let today = date_of(&t);
    let dose_date = app.ringing.borrow().clone().unwrap_or_else(|| today.clone());
    let entry = data::Entry {
        dose_date,
        taken_at: format!("{today} {:02}:{:02}", t.wHour, t.wMinute),
    };
    silence(hwnd, app);
    let saved = data::append_history(&entry);
    app.history.borrow_mut().push(entry);
    redraw(hwnd);
    if let Err(e) = saved {
        error_box(hwnd, "Nie udało się zapisać historii.", e);
    }
}

fn undo_last(hwnd: HWND, app: &App) {
    let question = wide("Usunąć ostatni wpis z historii?");
    let answer = unsafe {
        MessageBoxW(hwnd, question.as_ptr(), wide("KapKap").as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)
    };
    if answer != IDYES {
        return;
    }
    app.history.borrow_mut().pop();
    if let Err(e) = data::write_history(&app.history.borrow()) {
        error_box(hwnd, "Nie udało się zapisać historii.", e);
    }
    tick(hwnd, app);
}

// ---------- ustawienia ----------

fn save_config(hwnd: HWND, app: &App) {
    if let Err(e) = data::save_config(&app.config.get()) {
        error_box(hwnd, "Nie udało się zapisać ustawień.", e);
    }
}

fn save_time(hwnd: HWND, app: &App) {
    let mut c = app.config.get();
    (c.hour, c.minute) = app.draft.get();
    app.config.set(c);
    save_config(hwnd, app);
    // Nowa godzina = oceniamy alarm od nowa.
    silence(hwnd, app);
    tick(hwnd, app);
}

fn step_time(app: &App, hours: i32, minutes: i32) {
    let (h, m) = app.draft.get();
    app.draft.set((
        (h as i32 + hours).rem_euclid(24) as u16,
        (m as i32 + minutes).rem_euclid(60) as u16,
    ));
}

fn set_volume(app: &App, volume: i32) {
    let mut c = app.config.get();
    c.volume = volume.clamp(0, 100) as u32;
    app.config.set(c);
}

/// Po puszczeniu suwaka: zapis i próbka dźwięku.
fn commit_volume(hwnd: HWND, app: &App) {
    save_config(hwnd, app);
    app.rebuild_sound();
    app.play();
}

fn drag_volume(app: &App, x: f32) {
    set_volume(app, ((x - ui::SLIDER_X) / ui::SLIDER_W * 100.0).round() as i32);
}

fn activate(hwnd: HWND, app: &App, id: Id) {
    if !view(app).enabled(id) {
        return;
    }
    match id {
        Id::Take => take_drops(hwnd, app),
        Id::HourUp => step_time(app, 1, 0),
        Id::HourDown => step_time(app, -1, 0),
        Id::MinuteUp => step_time(app, 0, 1),
        Id::MinuteDown => step_time(app, 0, -1),
        Id::SaveTime => save_time(hwnd, app),
        Id::Test => app.play(),
        Id::Volume => {}
        Id::Autostart => {
            let on = !app.autostart.get();
            match set_autostart(on) {
                Ok(()) => app.autostart.set(on),
                Err(e) => error_box(hwnd, "Nie udało się zmienić autostartu.", e),
            }
        }
        Id::Undo => undo_last(hwnd, app),
        Id::Folder => open_history(hwnd),
        Id::Quit => unsafe {
            DestroyWindow(hwnd);
        },
    }
    redraw(hwnd);
}

fn open_history(hwnd: HWND) {
    let _ = std::fs::create_dir_all(data::dir());
    let path = wide(&data::dir().to_string_lossy());
    unsafe { ShellExecuteW(hwnd, wide("open").as_ptr(), path.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

fn key_down(hwnd: HWND, app: &App, key: u16) {
    let focus = app.focus.get();
    match key {
        VK_TAB => {
            let back = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
            let v = view(app);
            let n = ui::ZONES.len();
            let step = if back { n - 1 } else { 1 };
            let mut i = focus
                .and_then(|f| ui::ZONES.iter().position(|z| z.0 == f))
                .unwrap_or(if back { 0 } else { n - 1 });
            for _ in 0..n {
                i = (i + step) % n;
                if v.enabled(ui::ZONES[i].0) {
                    break;
                }
            }
            app.focus.set(Some(ui::ZONES[i].0));
        }
        VK_RETURN | VK_SPACE => {
            if let Some(id) = focus {
                activate(hwnd, app, id);
            }
        }
        VK_LEFT | VK_DOWN | VK_RIGHT | VK_UP if focus == Some(Id::Volume) => {
            let step = if key == VK_RIGHT || key == VK_UP { 5 } else { -5 };
            set_volume(app, app.config.get().volume as i32 + step);
            commit_volume(hwnd, app);
        }
        _ => {}
    }
    redraw(hwnd);
}

fn autostart_enabled() -> bool {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut())
            == ERROR_SUCCESS
    }
}

fn set_autostart(on: bool) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    set_autostart_for(on.then_some(exe.as_path()))
}

/// `Some` włącza autostart dla podanego pliku, `None` wyłącza.
fn set_autostart_for(exe: Option<&std::path::Path>) -> std::io::Result<()> {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let code = unsafe {
        match exe {
            Some(exe) => {
                let cmd = wide(&format!("\"{}\" --autostart", exe.display()));
                RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, cmd.as_ptr().cast(), (cmd.len() * 2) as u32)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()),
        }
    };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code as i32))
    }
}

// ---------- okno ----------

fn system_dark() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");
    let (mut value, mut size) = (1u32, 4u32);
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&mut value as *mut u32).cast(), &mut size);
    }
    value == 0
}

/// Ciemny pasek tytułu w ciemnym motywie.
fn apply_title_theme(hwnd: HWND, dark: bool) {
    let value = dark as i32;
    // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE
    unsafe { DwmSetWindowAttribute(hwnd, 20, (&value as *const i32).cast(), 4) };
}

fn show_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}

fn paint(hwnd: HWND, app: &App) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut r);
        // Rysowanie do bufora, żeby nic nie migotało.
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, r.right.max(1), r.bottom.max(1));
        let old = SelectObject(dc, bmp);
        let theme = if app.dark.get() { &ui::DARK } else { &ui::LIGHT };
        ui::paint(dc, app.scale, theme, &view(app));
        BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

fn point(app: &App, lp: LPARAM) -> (f32, f32) {
    let x = (lp & 0xffff) as u16 as i16;
    let y = ((lp >> 16) & 0xffff) as u16 as i16;
    (x as f32 / app.scale, y as f32 / app.scale)
}

fn zone_at(app: &App, x: f32, y: f32) -> Option<Id> {
    let v = view(app);
    ui::ZONES.iter().find(|z| z.1.contains(x, y) && v.enabled(z.0)).map(|z| z.0)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(app) = app() else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    match msg {
        WM_TIMER if wp == TIMER_ANIM => {
            app.pulse.set((app.pulse.get() + 0.025).fract());
            if IsIconic(hwnd) == 0 {
                redraw(hwnd);
            }
        }
        WM_TIMER => tick(hwnd, app),
        WM_PAINT => paint(hwnd, app),
        WM_ERASEBKGND => return 1,
        WM_SETTINGCHANGE => {
            app.dark.set(system_dark());
            apply_title_theme(hwnd, app.dark.get());
            redraw(hwnd);
        }
        WM_MOUSEMOVE => {
            let (x, y) = point(app, lp);
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            if app.pressed.get() == Some(Id::Volume) {
                drag_volume(app, x);
                redraw(hwnd);
            } else {
                let hover = zone_at(app, x, y);
                if hover != app.hover.replace(hover) {
                    redraw(hwnd);
                }
            }
        }
        WM_MOUSELEAVE_ => {
            app.hover.set(None);
            redraw(hwnd);
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            let hand = app.hover.get().is_some();
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point(app, lp);
            app.focus.set(None);
            app.pressed.set(zone_at(app, x, y));
            SetCapture(hwnd);
            if app.pressed.get() == Some(Id::Volume) {
                drag_volume(app, x);
            }
            redraw(hwnd);
        }
        WM_LBUTTONUP => {
            let (x, y) = point(app, lp);
            let pressed = app.pressed.take();
            ReleaseCapture();
            match pressed {
                Some(Id::Volume) => commit_volume(hwnd, app),
                Some(id) if zone_at(app, x, y) == Some(id) => activate(hwnd, app, id),
                _ => {}
            }
            redraw(hwnd);
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT {
                x: (lp & 0xffff) as u16 as i16 as i32,
                y: ((lp >> 16) & 0xffff) as u16 as i16 as i32,
            };
            ScreenToClient(hwnd, &mut p);
            let (x, y) = (p.x as f32 / app.scale, p.y as f32 / app.scale);
            let dir = if ((wp >> 16) as u16 as i16) > 0 { 1 } else { -1 };
            if ui::Rect::new(232.0, 355.0, 44.0, 70.0).contains(x, y) {
                step_time(app, dir, 0);
            } else if ui::Rect::new(288.0, 355.0, 44.0, 70.0).contains(x, y) {
                step_time(app, 0, dir);
            } else if ui::rect_of(Id::Volume).contains(x, y) {
                set_volume(app, app.config.get().volume as i32 + dir * 5);
                save_config(hwnd, app);
                app.rebuild_sound();
            }
            redraw(hwnd);
        }
        WM_KEYDOWN => key_down(hwnd, app, wp as u16),
        // X chowa do zasobnika. Podczas alarmu tylko minimalizuje,
        // żeby przycisk na pasku zadań dalej migał.
        WM_CLOSE => {
            let ringing = app.ringing.borrow().is_some();
            ShowWindow(hwnd, if ringing { SW_MINIMIZE } else { SW_HIDE });
        }
        tray::WM_TRAY => match lp as u32 {
            WM_LBUTTONUP => show_window(hwnd),
            WM_RBUTTONUP => match tray::menu(hwnd, view(app).enabled(Id::Take)) {
                tray::MENU_OPEN => show_window(hwnd),
                tray::MENU_TAKE => activate(hwnd, app, Id::Take),
                tray::MENU_QUIT => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            },
            _ => {}
        },
        m if m == app.taskbar_created => tray::add(hwnd, app.icon),
        WM_DESTROY => {
            app.stop_sound();
            tray::remove(hwnd);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

/// Ikona kropli rysowana w kodzie.
fn drop_icon() -> HICON {
    const N: usize = 32;
    let mut pixels = [0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 + 0.5 - 16.0, y as f32 + 0.5);
            let round = fx * fx + (fy - 20.0).powi(2) <= 100.0;
            let tip = (2.0..=15.0).contains(&fy) && fx.abs() <= (fy - 2.0) * 0.64;
            if round || tip {
                let shine = (fx + 4.0).powi(2) + (fy - 18.0).powi(2) <= 7.0;
                let bgra = if shine { [255, 240, 215, 255] } else { [230, 140, 30, 255] };
                pixels[(y * N + x) * 4..][..4].copy_from_slice(&bgra);
            }
        }
    }
    let mask = [0u8; N * N / 8];
    unsafe { CreateIcon(null_mut(), N as i32, N as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
}

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let autostarted = has("--autostart");
    let quiet = has("--quiet");
    if has("--uninstall") {
        return install::uninstall(quiet);
    }
    let is_setup = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().to_lowercase().contains("setup")))
        .unwrap_or(false);
    if is_setup || has("--install") {
        return install::install(quiet);
    }
    unsafe {
        // Jedna instancja: druga tylko pokazuje okno pierwszej.
        CreateMutexW(null(), 0, wide("Local\\KapKapSingleton").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(wide(CLASS).as_ptr(), null());
            if !other.is_null() && !autostarted {
                show_window(other);
            }
            return;
        }

        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let dpi = GetDpiForSystem() as i32;
        let mut scale = dpi as f32 / 96.0;
        // Na małych ekranach zmniejsz całość, żeby okno się zmieściło.
        let screen = GetSystemMetrics(SM_CYSCREEN) as f32;
        scale = scale.min((screen - 110.0) / ui::H);
        ui::startup();

        let instance = GetModuleHandleW(null());
        let icon = drop_icon();
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT { left: 0, top: 0, right: (ui::W * scale) as i32, bottom: (ui::H * scale) as i32 };
        AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi as u32);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("KapKap").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );

        let first_run = !data::config_path().exists();
        let config = data::Config::parse(&std::fs::read_to_string(data::config_path()).unwrap_or_default());
        let app: &'static App = Box::leak(Box::new(App {
            config: Cell::new(config),
            history: RefCell::new(data::load_history()),
            ringing: RefCell::new(None),
            ring_secs: Cell::new(0),
            wav: RefCell::new(sound::chime_wav(config.volume)),
            draft: Cell::new((config.hour, config.minute)),
            autostart: Cell::new(false),
            dark: Cell::new(system_dark()),
            scale,
            hover: Cell::new(None),
            pressed: Cell::new(None),
            focus: Cell::new(None),
            pulse: Cell::new(0.0),
            icon,
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        }));
        APP.with(|a| a.set(app));
        apply_title_theme(hwnd, app.dark.get());

        if first_run {
            save_config(hwnd, app);
            if let Err(e) = set_autostart(true) {
                error_box(hwnd, "Nie udało się włączyć autostartu.", e);
            }
        }
        app.autostart.set(autostart_enabled());
        tray::add(hwnd, app.icon);

        if !autostarted {
            ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        SetTimer(hwnd, TIMER_CLOCK, 1000, None);
        tick(hwnd, app);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
