//! Ustawienia, historia i logika "czy teraz przypominać". Bez WinAPI.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub hour: u16,
    pub minute: u16,
    /// 0..=100
    pub volume: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { hour: 20, minute: 0, volume: 40 }
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let Ok(n) = value.trim().parse::<u32>() else { continue };
            match key.trim() {
                "hour" if n < 24 => c.hour = n as u16,
                "minute" if n < 60 => c.minute = n as u16,
                "volume" if n <= 100 => c.volume = n,
                _ => {}
            }
        }
        c
    }

    pub fn serialize(&self) -> String {
        format!("hour={}\nminute={}\nvolume={}\n", self.hour, self.minute, self.volume)
    }
}

/// Jeden wpis: za który dzień była dawka i kiedy faktycznie została potwierdzona.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub dose_date: String,
    pub taken_at: String,
}

pub fn parse_history(text: &str) -> Vec<Entry> {
    text.lines()
        .skip(1)
        .filter_map(|l| l.split_once(';'))
        .map(|(d, t)| Entry { dose_date: d.to_string(), taken_at: t.to_string() })
        .collect()
}

pub fn taken_on<'a>(history: &'a [Entry], date: &str) -> Option<&'a Entry> {
    history.iter().rev().find(|e| e.dose_date == date)
}

pub fn is_due(c: &Config, history: &[Entry], date: &str, hour: u16, minute: u16) -> bool {
    (hour, minute) >= (c.hour, c.minute) && taken_on(history, date).is_none()
}

/// Liczba dni od 1970-01-01 (algorytm H. Hinnanta).
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn date_string(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn weekday(days: i64) -> &'static str {
    // 1970-01-01 to czwartek.
    ["Pn", "Wt", "Śr", "Cz", "Pt", "So", "Nd"][(days + 3).rem_euclid(7) as usize]
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("KapKap")
}

pub fn config_path() -> PathBuf {
    dir().join("config.txt")
}

pub fn history_path() -> PathBuf {
    dir().join("historia.csv")
}

pub fn save_config(c: &Config) -> std::io::Result<()> {
    fs::create_dir_all(dir())?;
    fs::write(config_path(), c.serialize())
}

pub fn load_history() -> Vec<Entry> {
    parse_history(&fs::read_to_string(history_path()).unwrap_or_default())
}

pub fn append_history(e: &Entry) -> std::io::Result<()> {
    fs::create_dir_all(dir())?;
    let new = !history_path().exists();
    let mut f = fs::OpenOptions::new().create(true).append(true).open(history_path())?;
    if new {
        writeln!(f, "dawka_z_dnia;potwierdzono")?;
    }
    writeln!(f, "{};{}", e.dose_date, e.taken_at)
}

pub fn write_history(history: &[Entry]) -> std::io::Result<()> {
    let mut out = String::from("dawka_z_dnia;potwierdzono\n");
    for e in history {
        out.push_str(&format!("{};{}\n", e.dose_date, e.taken_at));
    }
    fs::create_dir_all(dir())?;
    fs::write(history_path(), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_only_after_time_and_when_not_taken() {
        let c = Config { hour: 20, minute: 30, volume: 40 };
        assert!(!is_due(&c, &[], "2026-01-02", 20, 29));
        assert!(is_due(&c, &[], "2026-01-02", 20, 30));
        assert!(is_due(&c, &[], "2026-01-02", 23, 0));
        let h = parse_history("naglowek\n2026-01-02;2026-01-02 20:31\n");
        assert!(!is_due(&c, &h, "2026-01-02", 23, 0));
        assert!(is_due(&c, &h, "2026-01-03", 21, 0));
    }

    #[test]
    fn calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        let d = days_from_civil(2028, 3, 1);
        assert_eq!(date_string(d - 1), "2028-02-29");
        assert_eq!(date_string(d), "2028-03-01");
        assert_eq!(weekday(days_from_civil(2026, 12, 17)), "Cz");
    }

    #[test]
    fn config_roundtrip_ignores_garbage() {
        let c = Config { hour: 7, minute: 5, volume: 0 };
        assert_eq!(Config::parse(&c.serialize()), c);
        assert_eq!(Config::parse("hour=99\nxx\nvolume=abc"), Config::default());
    }
}
