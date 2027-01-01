//! Times, as a person reads them.

use chrono::{DateTime, Utc};
use maud::{Html, html};

/// 2 units at most: `4.2 s`, `3 min 5 s`, `2 h 10 min`, `3 d 4 h`.
pub fn long(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    if seconds < 9.95 {
        return format!("{seconds:.1} s");
    }
    #[expect(clippy::cast_possible_truncation, reason = "it is a number of seconds")]
    let all = seconds.round() as i64;
    let (big, small, units) = match all {
        ..60 => return format!("{all} s"),
        60..3600 => (all / 60, all % 60, ("min", "s")),
        3600..86400 => (all / 3600, all % 3600 / 60, ("h", "min")),
        _ => (all / 86400, all % 86400 / 3600, ("d", "h")),
    };
    if small == 0 {
        format!("{big} {}", units.0)
    } else {
        format!("{big} {} {small} {}", units.0, units.1)
    }
}

/// A time that is not exact: with one unit when it is less than an hour.
pub fn about(seconds: f64) -> String {
    match seconds {
        ..60.0 => "1 min".to_owned(),
        ..3600.0 => long((seconds / 60.0).round() * 60.0),
        _ => long(seconds),
    }
}

/// How long ago, with one unit.
pub fn ago(time: DateTime<Utc>, now: DateTime<Utc>) -> Html {
    let text = match (now - time).num_seconds() {
        ..60 => "now".to_owned(),
        seconds @ 60..3600 => format!("{} min ago", seconds / 60),
        seconds @ 3600..86400 => format!("{} h ago", seconds / 3600),
        seconds => format!("{} d ago", seconds / 86400),
    };
    html! { time datetime=(time.to_rfc3339()) title=(moment(time)) { (text) } }
}

pub fn moment(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

#[cfg(test)]
mod tests {
    use super::long;

    #[test]
    fn a_time_has_at_most_two_units() {
        let texts = [0.04, 9.96, 59.6, 185.0, 3600.0, 7800.0, 273_600.0].map(long);
        assert_eq!(texts, ["0.0 s", "10 s", "1 min", "3 min 5 s", "1 h", "2 h 10 min", "3 d 4 h"]);
    }
}
