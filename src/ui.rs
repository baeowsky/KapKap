//! Całe okno rysowane przez GDI+ w stylu Windows 11 (jasny i ciemny motyw).
//! Wszystkie współrzędne są logiczne (96 DPI), skalę nakłada `Canvas`.

use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub const W: f32 = 420.0;
pub const H: f32 = 660.0;

// ---------- motyw ----------

pub struct Theme {
    pub bg: u32,
    card: u32,
    stroke: u32,
    control: u32,
    control_hover: u32,
    text: u32,
    muted: u32,
    accent: u32,
    accent_hover: u32,
    on_accent: u32,
    ok: u32,
    alert: u32,
    alert_card: u32,
}

pub const LIGHT: Theme = Theme {
    bg: 0xFFF3F3F3,
    card: 0xFFFFFFFF,
    stroke: 0xFFE5E5E5,
    control: 0xFFF6F6F6,
    control_hover: 0xFFEAEAEA,
    text: 0xFF1B1B1B,
    muted: 0xFF616161,
    accent: 0xFF005FB8,
    accent_hover: 0xFF1A6FC0,
    on_accent: 0xFFFFFFFF,
    ok: 0xFF0F7B0F,
    alert: 0xFFB45309,
    alert_card: 0xFFFFF4E0,
};

pub const DARK: Theme = Theme {
    bg: 0xFF202020,
    card: 0xFF2B2B2B,
    stroke: 0xFF3A3A3A,
    control: 0xFF353535,
    control_hover: 0xFF404040,
    text: 0xFFFFFFFF,
    muted: 0xFFB4B4B4,
    accent: 0xFF60CDFF,
    accent_hover: 0xFF57BBE9,
    on_accent: 0xFF00121F,
    ok: 0xFF6CCB5F,
    alert: 0xFFFFB454,
    alert_card: 0xFF3D2E17,
};

// ---------- elementy klikalne ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Take,
    HourUp,
    HourDown,
    MinuteUp,
    MinuteDown,
    SaveTime,
    Volume,
    Test,
    Autostart,
    Undo,
    Folder,
    Quit,
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Tor suwaka głośności (początek i długość) — używany też przy przeciąganiu.
pub const SLIDER_X: f32 = 46.0;
pub const SLIDER_W: f32 = 232.0;

/// Kolejność = kolejność klawiszem Tab.
pub const ZONES: [(Id, Rect); 12] = [
    (Id::Take, Rect::new(36.0, 188.0, 348.0, 48.0)),
    (Id::HourUp, Rect::new(232.0, 355.0, 44.0, 18.0)),
    (Id::HourDown, Rect::new(232.0, 407.0, 44.0, 18.0)),
    (Id::MinuteUp, Rect::new(288.0, 355.0, 44.0, 18.0)),
    (Id::MinuteDown, Rect::new(288.0, 407.0, 44.0, 18.0)),
    (Id::SaveTime, Rect::new(342.0, 374.0, 42.0, 32.0)),
    (Id::Volume, Rect::new(36.0, 462.0, 252.0, 30.0)),
    (Id::Test, Rect::new(304.0, 461.0, 80.0, 32.0)),
    (Id::Autostart, Rect::new(36.0, 512.0, 348.0, 34.0)),
    (Id::Undo, Rect::new(16.0, 610.0, 122.0, 34.0)),
    (Id::Folder, Rect::new(149.0, 610.0, 122.0, 34.0)),
    (Id::Quit, Rect::new(282.0, 610.0, 122.0, 34.0)),
];

pub fn rect_of(id: Id) -> Rect {
    ZONES.iter().find(|z| z.0 == id).map(|z| z.1).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Day {
    Taken,
    Missed,
    /// Sprzed pierwszego wpisu — nie oceniamy.
    Unknown,
    Today,
}

/// Wszystko, co trzeba wiedzieć, żeby narysować okno.
pub struct View {
    pub ringing: bool,
    pub taken_at: Option<String>,
    pub time: (u16, u16),
    pub draft: (u16, u16),
    pub volume: u32,
    pub autostart: bool,
    pub week: [(&'static str, Day); 7],
    pub last_entry: Option<String>,
    pub hover: Option<Id>,
    pub pressed: Option<Id>,
    pub focus: Option<Id>,
    /// Faza animacji alarmu, 0..1.
    pub pulse: f32,
}

impl View {
    pub fn enabled(&self, id: Id) -> bool {
        match id {
            Id::Take => self.ringing || self.taken_at.is_none(),
            Id::SaveTime => self.draft != self.time,
            Id::Undo => self.last_entry.is_some(),
            _ => true,
        }
    }
}

// ---------- płótno GDI+ ----------

pub fn startup() {
    unsafe {
        let mut input: GdiplusStartupInput = std::mem::zeroed();
        input.GdiplusVersion = 1;
        let mut token = 0usize;
        GdiplusStartup(&mut token, &input, null_mut());
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

struct Canvas {
    g: *mut GpGraphics,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.g) };
    }
}

impl Canvas {
    fn new(dc: HDC, scale: f32) -> Canvas {
        unsafe {
            let mut g = null_mut();
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
            GdipScaleWorldTransform(g, scale, scale, MatrixOrderPrepend);
            Canvas { g }
        }
    }

    fn path(&self, build: impl FnOnce(*mut GpPath), fill: Option<u32>, stroke: Option<(u32, f32)>) {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeWinding, &mut p);
            build(p);
            if let Some(color) = fill {
                let mut brush = null_mut();
                GdipCreateSolidFill(color, &mut brush);
                GdipFillPath(self.g, brush.cast(), p);
                GdipDeleteBrush(brush.cast());
            }
            if let Some((color, width)) = stroke {
                let mut pen = null_mut();
                GdipCreatePen1(color, width, UnitPixel, &mut pen);
                GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
                GdipSetPenLineJoin(pen, LineJoinRound);
                GdipDrawPath(self.g, pen, p);
                GdipDeletePen(pen);
            }
            GdipDeletePath(p);
        }
    }

    fn round(&self, r: Rect, radius: f32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
        let d = (radius * 2.0).min(r.w).min(r.h);
        self.path(
            |p| unsafe {
                GdipAddPathArc(p, r.x, r.y, d, d, 180.0, 90.0);
                GdipAddPathArc(p, r.x + r.w - d, r.y, d, d, 270.0, 90.0);
                GdipAddPathArc(p, r.x + r.w - d, r.y + r.h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(p, r.x, r.y + r.h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(p);
            },
            fill,
            stroke,
        );
    }

    fn circle(&self, cx: f32, cy: f32, radius: f32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
        self.round(Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0), radius, fill, stroke);
    }

    fn lines(&self, points: &[(f32, f32)], color: u32, width: f32) {
        self.path(
            |p| {
                for pair in points.windows(2) {
                    unsafe { GdipAddPathLine(p, pair[0].0, pair[0].1, pair[1].0, pair[1].1) };
                }
            },
            None,
            Some((color, width)),
        );
    }

    /// Kropla wpisana w okrąg o promieniu `r` i środku (cx, cy) dolnej części.
    fn drop_shape(&self, cx: f32, cy: f32, r: f32, color: u32) {
        self.path(
            |p| unsafe {
                let tip = cy - r * 2.1;
                GdipAddPathBezier(p, cx, tip, cx + r * 0.35, cy - r * 1.35, cx + r, cy - r * 0.7, cx + r, cy);
                GdipAddPathArc(p, cx - r, cy - r, r * 2.0, r * 2.0, 0.0, 180.0);
                GdipAddPathBezier(p, cx - r, cy, cx - r, cy - r * 0.7, cx - r * 0.35, cy - r * 1.35, cx, tip);
                GdipClosePathFigure(p);
            },
            Some(color),
            None,
        );
    }

    /// Jedna linia tekstu wyśrodkowana w pionie.
    fn text(&self, s: &str, r: Rect, size: f32, bold: bool, color: u32, align: Align) {
        let family_name = crate::wide(if bold { "Segoe UI Semibold" } else { "Segoe UI" });
        let text = crate::wide(s);
        unsafe {
            let mut family = null_mut();
            GdipCreateFontFamilyFromName(family_name.as_ptr(), null_mut(), &mut family);
            let mut font = null_mut();
            GdipCreateFont(family, size, FontStyleRegular, UnitPixel, &mut font);
            let mut format = null_mut();
            GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut format);
            GdipSetStringFormatAlign(
                format,
                match align {
                    Align::Left => StringAlignmentNear,
                    Align::Center => StringAlignmentCenter,
                    Align::Right => StringAlignmentFar,
                },
            );
            GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
            let mut brush = null_mut();
            GdipCreateSolidFill(color, &mut brush);
            let area = RectF { X: r.x, Y: r.y, Width: r.w, Height: r.h };
            GdipDrawString(self.g, text.as_ptr(), -1, font, &area, format, brush.cast());
            GdipDeleteBrush(brush.cast());
            GdipDeleteStringFormat(format);
            GdipDeleteFont(font);
            GdipDeleteFontFamily(family);
        }
    }
}

fn alpha(color: u32, a: f32) -> u32 {
    (color & 0x00FF_FFFF) | (((a.clamp(0.0, 1.0) * 255.0) as u32) << 24)
}

// ---------- rysowanie ----------

pub fn paint(dc: HDC, scale: f32, t: &Theme, v: &View) {
    let c = Canvas::new(dc, scale);
    c.round(Rect::new(-2.0, -2.0, W + 4.0, H + 4.0), 0.1, Some(t.bg), None);
    hero(&c, t, v);
    week(&c, t, v);
    settings(&c, t, v);
    footer(&c, t, v);

    if let Some(id) = v.focus {
        let r = rect_of(id);
        let ring = Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0);
        c.round(ring, 8.0, None, Some((t.text, 2.0)));
    }
}

fn card(c: &Canvas, t: &Theme, r: Rect) {
    c.round(r, 10.0, Some(t.card), Some((t.stroke, 1.0)));
}

fn hero(c: &Canvas, t: &Theme, v: &View) {
    let r = Rect::new(16.0, 16.0, 388.0, 236.0);
    if v.ringing {
        c.round(r, 10.0, Some(t.alert_card), Some((t.alert, 1.5)));
    } else {
        card(c, t, r);
    }

    let done = v.taken_at.is_some() && !v.ringing;
    let tone = if v.ringing { t.alert } else if done { t.ok } else { t.accent };
    let (cx, cy) = (210.0, 72.0);
    if v.ringing {
        // Dwie rozchodzące się fale.
        for k in 0..2 {
            let phase = (v.pulse + k as f32 * 0.5).fract();
            c.circle(cx, cy, 34.0 + phase * 16.0, None, Some((alpha(tone, (1.0 - phase) * 0.6), 2.0)));
        }
    }
    c.circle(cx, cy, 36.0, Some(alpha(tone, 0.14)), None);
    if done {
        c.lines(&[(cx - 14.0, cy + 1.0), (cx - 4.0, cy + 11.0), (cx + 15.0, cy - 10.0)], tone, 5.0);
    } else {
        c.drop_shape(cx, cy + 7.0, 13.0, tone);
    }

    let time = format!("{:02}:{:02}", v.time.0, v.time.1);
    let (title, subtitle) = if v.ringing {
        ("Czas na krople".to_string(), "Dzwonię, dopóki nie potwierdzisz".to_string())
    } else if let Some(at) = &v.taken_at {
        ("Na dziś zrobione".to_string(), format!("Potwierdzone o {at} · jutro o {time}"))
    } else {
        (format!("Przypomnę o {time}"), "Dzisiejsza dawka jeszcze przed Tobą".to_string())
    };
    c.text(&title, Rect::new(16.0, 116.0, 388.0, 36.0), 24.0, true, t.text, Align::Center);
    c.text(&subtitle, Rect::new(16.0, 150.0, 388.0, 22.0), 13.0, false, t.muted, Align::Center);

    let b = rect_of(Id::Take);
    if v.enabled(Id::Take) {
        let fill = if v.pressed == Some(Id::Take) {
            alpha(t.accent, 0.8)
        } else if v.hover == Some(Id::Take) {
            t.accent_hover
        } else {
            t.accent
        };
        c.round(b, 6.0, Some(fill), None);
        c.text("Biorę krople", b, 16.0, true, t.on_accent, Align::Center);
    } else {
        c.round(b, 6.0, Some(t.control), Some((t.stroke, 1.0)));
        c.text("Potwierdzone", b, 15.0, true, t.muted, Align::Center);
    }
}

fn week(c: &Canvas, t: &Theme, v: &View) {
    card(c, t, Rect::new(16.0, 264.0, 388.0, 74.0));
    for (i, (label, day)) in v.week.iter().enumerate() {
        let cx = 54.0 + i as f32 * 52.0;
        let is_today = i == 6;
        c.text(
            label,
            Rect::new(cx - 26.0, 270.0, 52.0, 20.0),
            12.0,
            is_today,
            if is_today { t.text } else { t.muted },
            Align::Center,
        );
        let cy = 311.0;
        match day {
            Day::Taken => {
                c.circle(cx, cy, 13.0, Some(t.ok), None);
                c.lines(&[(cx - 6.0, cy), (cx - 2.0, cy + 4.5), (cx + 6.0, cy - 4.0)], t.card, 2.5);
            }
            Day::Missed => {
                c.circle(cx, cy, 12.0, None, Some((t.alert, 1.5)));
                c.lines(&[(cx - 4.5, cy), (cx + 4.5, cy)], t.alert, 2.0);
            }
            Day::Unknown => c.circle(cx, cy, 12.0, None, Some((t.stroke, 1.5))),
            Day::Today => {
                c.circle(cx, cy, 12.0, None, Some((t.accent, 2.0)));
                c.circle(cx, cy, 3.5, Some(t.accent), None);
            }
        }
    }
}

fn button(c: &Canvas, t: &Theme, v: &View, id: Id, label: &str) {
    let r = rect_of(id);
    let enabled = v.enabled(id);
    let fill = if enabled && (v.hover == Some(id) || v.pressed == Some(id)) { t.control_hover } else { t.control };
    c.round(r, 5.0, Some(fill), Some((t.stroke, 1.0)));
    let color = if !enabled { alpha(t.muted, 0.45) } else { t.text };
    c.text(label, r, 13.0, false, color, Align::Center);
}

fn settings(c: &Canvas, t: &Theme, v: &View) {
    card(c, t, Rect::new(16.0, 350.0, 388.0, 208.0));

    // Godzina
    c.text("Godzina przypomnienia", Rect::new(36.0, 370.0, 190.0, 22.0), 14.0, false, t.text, Align::Left);
    c.text("strzałki lub kółko myszy", Rect::new(36.0, 390.0, 190.0, 18.0), 11.0, false, t.muted, Align::Left);
    for (x, value, up, down) in [
        (232.0, v.draft.0, Id::HourUp, Id::HourDown),
        (288.0, v.draft.1, Id::MinuteUp, Id::MinuteDown),
    ] {
        c.round(Rect::new(x, 355.0, 44.0, 70.0), 6.0, Some(t.control), Some((t.stroke, 1.0)));
        c.text(&format!("{value:02}"), Rect::new(x, 373.0, 44.0, 34.0), 22.0, true, t.text, Align::Center);
        for (id, y, dir) in [(up, 364.0, -1.0), (down, 416.0, 1.0)] {
            let color = if v.hover == Some(id) { t.accent } else { t.muted };
            let mid = x + 22.0;
            c.lines(&[(mid - 5.0, y - 2.5 * dir), (mid, y + 2.5 * dir), (mid + 5.0, y - 2.5 * dir)], color, 1.8);
        }
    }
    c.text(":", Rect::new(272.0, 372.0, 20.0, 32.0), 20.0, true, t.muted, Align::Center);

    // Zapis godziny (aktywny dopiero po zmianie)
    let s = rect_of(Id::SaveTime);
    if v.enabled(Id::SaveTime) {
        let fill = if v.hover == Some(Id::SaveTime) { t.accent_hover } else { t.accent };
        c.round(s, 5.0, Some(fill), None);
        c.text("OK", s, 13.0, true, t.on_accent, Align::Center);
    } else {
        c.round(s, 5.0, None, Some((t.stroke, 1.0)));
        c.text("OK", s, 13.0, false, alpha(t.muted, 0.45), Align::Center);
    }

    c.lines(&[(36.0, 434.0), (384.0, 434.0)], t.stroke, 1.0);

    // Głośność
    c.text("Głośność dzwonka", Rect::new(36.0, 440.0, 200.0, 20.0), 14.0, false, t.text, Align::Left);
    c.text(&format!("{}%", v.volume), Rect::new(184.0, 440.0, 104.0, 20.0), 12.0, false, t.muted, Align::Right);
    let knob = SLIDER_X + SLIDER_W * v.volume as f32 / 100.0;
    c.round(Rect::new(SLIDER_X - 2.0, 475.0, SLIDER_W + 4.0, 4.0), 2.0, Some(t.control_hover), None);
    c.round(Rect::new(SLIDER_X - 2.0, 475.0, knob - SLIDER_X + 2.0, 4.0), 2.0, Some(t.accent), None);
    c.circle(knob, 477.0, 10.0, Some(t.card), Some((t.stroke, 1.0)));
    let inner = if v.pressed == Some(Id::Volume) { 4.5 } else if v.hover == Some(Id::Volume) { 7.0 } else { 6.0 };
    c.circle(knob, 477.0, inner, Some(t.accent), None);
    button(c, t, v, Id::Test, "Posłuchaj");

    c.lines(&[(36.0, 504.0), (384.0, 504.0)], t.stroke, 1.0);

    // Autostart
    let a = rect_of(Id::Autostart);
    c.text("Uruchamiaj razem z Windows", Rect::new(36.0, a.y, 280.0, a.h), 14.0, false, t.text, Align::Left);
    let sw = Rect::new(344.0, a.y + 7.0, 40.0, 20.0);
    if v.autostart {
        c.round(sw, 10.0, Some(t.accent), None);
        c.circle(sw.x + 30.0, sw.y + 10.0, 6.5, Some(t.on_accent), None);
    } else {
        c.round(sw, 10.0, None, Some((t.muted, 1.2)));
        c.circle(sw.x + 10.0, sw.y + 10.0, 5.5, Some(t.muted), None);
    }
}

fn footer(c: &Canvas, t: &Theme, v: &View) {
    let last = match &v.last_entry {
        Some(e) => format!("Ostatni wpis: {e}"),
        None => "Historia jest jeszcze pusta".to_string(),
    };
    c.text(&last, Rect::new(16.0, 570.0, 388.0, 24.0), 12.0, false, t.muted, Align::Center);
    button(c, t, v, Id::Undo, "Cofnij wpis");
    button(c, t, v, Id::Folder, "Folder danych");
    button(c, t, v, Id::Quit, "Zakończ");
}
