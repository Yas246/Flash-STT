//! Dates lisibles. L'historique est stocké en UTC, l'affichage est local.

use crate::platform::Local;

const MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];
const DAYS: [&str; 7] = ["jeudi", "vendredi", "samedi", "dimanche", "lundi", "mardi", "mercredi"];

/// Jours depuis 1970-01-01 (algorithme civil de Howard Hinnant).
fn days(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (i64::from(m) + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// « AAAA-MM-JJ HH:MM » (ou `_HH-MM-SS`) → nombres.
fn parse(s: &str) -> Option<Local> {
    let mut n = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse::<u32>().ok());
    let mut next = || n.next().flatten();
    let (year, month, day, hour, minute) = (next()?, next()?, next()?, next()?, next()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some(Local {
        year: year as i32,
        month,
        day,
        hour,
        minute,
        second: next().unwrap_or(0),
    })
}

/// Horodatage UTC de l'historique → heure locale.
pub fn from_utc(s: &str) -> Option<Local> {
    let t = parse(s)?;
    let secs = days(t.year, t.month, t.day) * 86_400 + i64::from(t.hour * 3600 + t.minute * 60 + t.second);
    Some(crate::platform::utc_to_local(secs))
}

/// Date d'une session, tirée de son nom de fichier (déjà en heure locale).
pub fn from_session_name(name: &str) -> Option<Local> {
    parse(name.strip_prefix("session-")?)
}

pub fn day(t: &Local, today: &Local) -> String {
    let d = days(t.year, t.month, t.day);
    match days(today.year, today.month, today.day) - d {
        0 => "Aujourd'hui".into(),
        1 => "Hier".into(),
        _ => {
            if t.year == today.year { date(t) } else { format!("{} {}", date(t), t.year) }
        }
    }
}

/// « Samedi 26 décembre », comme en haut d'une page de cahier.
pub fn date(t: &Local) -> String {
    let weekday = DAYS[days(t.year, t.month, t.day).rem_euclid(7) as usize];
    let nth = if t.day == 1 { "1er".to_string() } else { t.day.to_string() };
    let label = format!("{weekday} {nth} {}", MONTHS[t.month.clamp(1, 12) as usize - 1]);
    label[..1].to_uppercase() + &label[1..]
}

pub fn time(t: &Local) -> String {
    format!("{:02}:{:02}", t.hour, t.minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_names_match_the_calendar() {
        let today = parse("2026-12-26 10:00").unwrap();
        let on = |s: &str| day(&parse(s).unwrap(), &today);
        assert_eq!(on("2026-12-26 09:00"), "Aujourd'hui");
        assert_eq!(on("2026-12-25 23:59"), "Hier");
        assert_eq!(on("2026-12-21 08:00"), "Lundi 21 décembre");
        assert_eq!(on("2025-05-01 08:00"), "Jeudi 1er mai 2025");
        let s = from_session_name("session-2026-12-21_14-05-09.txt").unwrap();
        assert_eq!((s.hour, s.minute, s.second), (14, 5, 9));
        assert!(from_utc("n'importe quoi").is_none());
    }
}
