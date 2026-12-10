//! A recurring job's schedule in words (#120): the common cron forms - `every 15 min`, `hourly at :30`, `daily at
//! 02:00`, `weekdays at 02:00`, `weekly on Mon at 06:00`, `monthly on the 1st at 00:00` - and `None` for anything
//! else, which then shows as the cron itself. Five fields, or six with seconds first as Hangfire's Cronos reads them
//! (a seconds field of `0` reads as five).

/// What a field that takes every value is.
const ANY: &str = "*";
/// What a step starts with: `*/15`.
const STEP: &str = "*/";
/// The seconds field a six-field cron has to have to read as five.
const WHOLE_MINUTE: &str = "0";
/// Monday to Friday, as numbers and as names.
const WEEKDAYS: [&str; 2] = ["1-5", "MON-FRI"];
/// The days of the week, Sunday first (`0` and `7` are both Sunday), as numbers name them.
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DAY_NAMES: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const SUNDAY_AGAIN: usize = 7;
const MINUTES: u32 = 60;
const HOURS: u32 = 24;
const MONTH_DAYS: u32 = 31;

/// `cron` in words, when it's one of the common forms.
pub fn words(cron: &str) -> Option<String> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    let fields = match fields.as_slice() {
        [WHOLE_MINUTE, rest @ ..] if rest.len() == 5 => rest,
        five if five.len() == 5 => five,
        _ => return None,
    };
    let [minute, hour, day, month, weekday] = [fields[0], fields[1], fields[2], fields[3], fields[4]];
    if month != ANY {
        return None;
    }
    match (minute, hour, day, weekday) {
        (ANY, ANY, ANY, ANY) => Some("every minute".into()),
        (every, ANY, ANY, ANY) if every.starts_with(STEP) => Some(format!("every {} min", step(every, MINUTES)?)),
        (at, ANY, ANY, ANY) => Some(format!("hourly at :{:02}", number(at, MINUTES)?)),
        (at, every, ANY, ANY) if every.starts_with(STEP) => {
            let hours = step(every, HOURS)?;
            let minute = number(at, MINUTES)?;
            Some(if minute == 0 { format!("every {hours} h") } else { format!("every {hours} h at :{minute:02}") })
        }
        (minute, hour, ANY, ANY) => Some(format!("daily at {}", clock(hour, minute)?)),
        (minute, hour, ANY, days) if WEEKDAYS.contains(&days.to_uppercase().as_str()) => {
            Some(format!("weekdays at {}", clock(hour, minute)?))
        }
        (minute, hour, ANY, one) => Some(format!("weekly on {} at {}", weekday_of(one)?, clock(hour, minute)?)),
        (minute, hour, one, ANY) => {
            let day = number(one, MONTH_DAYS + 1).filter(|day| *day > 0)?;
            Some(format!("monthly on the {} at {}", ordinal(day), clock(hour, minute)?))
        }
        _ => None,
    }
}

/// A field that's one number below `below`.
fn number(field: &str, below: u32) -> Option<u32> {
    field.parse::<u32>().ok().filter(|value| *value < below)
}

/// A step field's step, `*/15`'s 15, below `below`.
fn step(field: &str, below: u32) -> Option<u32> {
    field.strip_prefix(STEP)?.parse::<u32>().ok().filter(|step| (1..below).contains(step))
}

/// `HH:MM`.
fn clock(hour: &str, minute: &str) -> Option<String> {
    Some(format!("{:02}:{:02}", number(hour, HOURS)?, number(minute, MINUTES)?))
}

/// One day of the week, by its number or its name.
fn weekday_of(field: &str) -> Option<&'static str> {
    let named = DAY_NAMES.iter().position(|name| name.eq_ignore_ascii_case(field));
    let at = named.or_else(|| field.parse::<usize>().ok().filter(|day| *day <= SUNDAY_AGAIN))?;
    Some(DAYS[at % DAYS.len()])
}

/// `1st`, `2nd`, `3rd`, `4th`, `11th`, `21st`.
fn ordinal(day: u32) -> String {
    let suffix = match (day % 10, day % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_forms_read_as_words() {
        let read = [
            ("* * * * *", "every minute"),
            ("*/15 * * * *", "every 15 min"),
            ("30 * * * *", "hourly at :30"),
            ("0 * * * *", "hourly at :00"),
            ("0 */6 * * *", "every 6 h"),
            ("15 */2 * * *", "every 2 h at :15"),
            ("0 2 * * *", "daily at 02:00"),
            ("0 0 * * *", "daily at 00:00"),
            ("0 2 * * 1-5", "weekdays at 02:00"),
            ("30 7 * * mon-fri", "weekdays at 07:30"),
            ("0 6 * * 1", "weekly on Mon at 06:00"),
            ("0 0 * * 0", "weekly on Sun at 00:00"),
            ("0 0 * * 7", "weekly on Sun at 00:00"),
            ("0 9 * * FRI", "weekly on Fri at 09:00"),
            ("0 0 1 * *", "monthly on the 1st at 00:00"),
            ("45 23 22 * *", "monthly on the 22nd at 23:45"),
            ("0 3 13 * *", "monthly on the 13th at 03:00"),
            ("0 0 2 * * *", "daily at 02:00"),
            ("0 */5 * * * *", "every 5 min"),
        ];
        for (cron, said) in read {
            assert_eq!(words(cron).as_deref(), Some(said), "{cron}");
        }
    }

    #[test]
    fn anything_else_is_left_to_the_cron_itself() {
        let left = [
            "0 0 1 1 *",
            "0 2 * * 1,3",
            "0 9-17 * * *",
            "5,35 * * * *",
            "0 0 L * *",
            "*/0 * * * *",
            "*/75 * * * *",
            "61 * * * *",
            "0 25 * * *",
            "0 0 0 * *",
            "0 0 1 * 1",
            "0 2 * * 9",
            "15 0 2 * * *",
            "* * * *",
            "",
            "@daily",
        ];
        for cron in left {
            assert_eq!(words(cron), None, "{cron}");
        }
    }
}
