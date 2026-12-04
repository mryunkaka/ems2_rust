use time::{Date, Duration, OffsetDateTime, UtcOffset};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateRange {
    pub start: String,
    pub end: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidDateRange;

pub fn date_range(
    range: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    now: OffsetDateTime,
) -> Result<DateRange, InvalidDateRange> {
    let jakarta = UtcOffset::from_hms(7, 0, 0).unwrap_or(UtcOffset::UTC);
    let today = now.to_offset(jakarta).date();
    let selected = range.unwrap_or("week4");
    let monday = today - Duration::days(i64::from(today.weekday().number_from_monday() - 1));
    let (start, end) = match selected {
        "today" => (today, today),
        "yesterday" => (today - Duration::DAY, today - Duration::DAY),
        "last7" => (today - Duration::days(6), today),
        "week1" => {
            let start = monday - Duration::days(21);
            (start, start + Duration::days(6))
        }
        "week2" => {
            let start = monday - Duration::days(14);
            (start, start + Duration::days(6))
        }
        "week3" => {
            let start = monday - Duration::days(7);
            (start, start + Duration::days(6))
        }
        "week4" | "custom" => {
            if selected == "custom" {
                if let (Some(from), Some(to)) = (
                    from.filter(|value| !value.is_empty()),
                    to.filter(|value| !value.is_empty()),
                ) {
                    (parse_date(from)?, parse_date(to)?)
                } else {
                    (monday, monday + Duration::days(6))
                }
            } else {
                (monday, monday + Duration::days(6))
            }
        }
        "month1" => {
            let start = today.replace_day(1).unwrap_or(today);
            let last_day = days_in_month(today);
            (start, today.replace_day(last_day).unwrap_or(today))
        }
        _ => (monday, monday + Duration::days(6)),
    };

    Ok(DateRange {
        start: format!("{} 00:00:00", format_date(start)),
        end: format!("{} 23:59:59", format_date(end)),
    })
}

fn parse_date(value: &str) -> Result<Date, InvalidDateRange> {
    let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").map_err(|_| InvalidDateRange)?;
    Date::parse(value, &format).map_err(|_| InvalidDateRange)
}

fn format_date(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), u8::from(date.month()), date.day())
}

fn days_in_month(date: Date) -> u8 {
    match date.month() {
        time::Month::January
        | time::Month::March
        | time::Month::May
        | time::Month::July
        | time::Month::August
        | time::Month::October
        | time::Month::December => 31,
        time::Month::April | time::Month::June | time::Month::September | time::Month::November => 30,
        time::Month::February if time::util::is_leap_year(date.year()) => 29,
        time::Month::February => 28,
    }
}

#[cfg(test)]
mod tests {
    use super::{DateRange, date_range};
    use time::{Date, Month, PrimitiveDateTime, Time};

    fn synthetic_now() -> time::OffsetDateTime {
        let date = Date::from_calendar_date(2026, Month::January, 1).expect("valid synthetic date");
        PrimitiveDateTime::new(date, Time::from_hms(12, 0, 0).expect("valid synthetic time")).assume_utc()
    }

    #[test]
    fn computes_legacy_week_and_relative_ranges_in_jakarta_time() {
        let now = synthetic_now();
        assert_eq!(
            date_range(Some("week4"), None, None, now).expect("current week"),
            DateRange {
                start: "2025-12-29 00:00:00".to_owned(),
                end: "2026-01-04 23:59:59".to_owned(),
            }
        );
        assert_eq!(
            date_range(Some("yesterday"), None, None, now).expect("yesterday"),
            DateRange {
                start: "2025-12-31 00:00:00".to_owned(),
                end: "2025-12-31 23:59:59".to_owned(),
            }
        );
    }

    #[test]
    fn custom_ranges_validate_dates_and_month_range_ends_at_month_end() {
        let now = synthetic_now();
        assert_eq!(
            date_range(Some("custom"), Some("2025-12-03"), Some("2025-12-05"), now).expect("valid custom range"),
            DateRange {
                start: "2025-12-03 00:00:00".to_owned(),
                end: "2025-12-05 23:59:59".to_owned(),
            }
        );
        assert!(date_range(Some("custom"), Some("not-a-date"), Some("2025-12-05"), now).is_err());
        assert_eq!(
            date_range(Some("month1"), None, None, now).expect("month range").end,
            "2026-01-31 23:59:59"
        );
    }
}
