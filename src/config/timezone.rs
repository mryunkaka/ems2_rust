pub fn parse_timezone_offset(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() != 6
        || !matches!(bytes[0], b'+' | b'-')
        || bytes[3] != b':'
        || !bytes[1].is_ascii_digit()
        || !bytes[2].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
        || !bytes[5].is_ascii_digit()
    {
        return None;
    }
    let hours = value[1..3].parse::<i64>().ok()?;
    let minutes = value[4..6].parse::<i64>().ok()?;
    if hours > 14 || minutes > 59 || (hours == 14 && minutes != 0) {
        return None;
    }
    let offset = hours * 3600 + minutes * 60;
    Some(if bytes[0] == b'-' { -offset } else { offset })
}

#[cfg(test)]
mod tests {
    use super::parse_timezone_offset;

    #[test]
    fn parses_legacy_default_and_validates_database_timezone_overrides() {
        assert_eq!(parse_timezone_offset("+07:00"), Some(25_200));
        assert_eq!(parse_timezone_offset("-05:30"), Some(-19_800));
        assert_eq!(parse_timezone_offset("+14:00"), Some(50_400));
        assert_eq!(parse_timezone_offset("+14:01"), None);
        assert_eq!(parse_timezone_offset("07:00"), None);
        assert_eq!(parse_timezone_offset("+7:00"), None);
        assert_eq!(parse_timezone_offset("+0💊00"), None);
    }
}
