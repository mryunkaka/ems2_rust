use std::sync::OnceLock;

pub fn specialist_degrees(value: &str) -> Option<String> {
    static DEGREE: OnceLock<regex::Regex> = OnceLock::new();
    let pattern = DEGREE.get_or_init(|| regex::Regex::new(r"(?i)^Sp\.\s*([\p{L}][\p{L}.-]{0,19})$").unwrap());
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 255 {
        return None;
    }
    let items: Vec<_> = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if items.is_empty() || items.len() > 12 {
        return None;
    }
    let mut degrees = Vec::new();
    for item in items {
        let code = pattern.captures(item)?.get(1)?.as_str().to_ascii_uppercase();
        let degree = format!("Sp. {code}");
        if !degrees
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&degree))
        {
            degrees.push(degree);
        }
    }
    Some(degrees.join(", "))
}

pub fn display_name(name: &str, position: &str, degrees: Option<&str>) -> String {
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = base_name(&normalized);
    match position {
        "trainee" => base,
        "paramedic" => format!("{base}, A. Md Kep"),
        "co_asst" => format!("{base}, S. Ked"),
        "general_practitioner" => format!("dr. {base}"),
        "specialist" => match degrees.and_then(specialist_degrees) {
            Some(degrees) => format!("dr. {base} {degrees}"),
            None => format!("dr. {base}"),
        },
        _ => normalized,
    }
}

pub fn base_name(name: &str) -> String {
    static PREFIX: OnceLock<regex::Regex> = OnceLock::new();
    static SUFFIX: OnceLock<regex::Regex> = OnceLock::new();
    let prefix = PREFIX.get_or_init(|| regex::Regex::new(r"(?i)^(?:drg?\.?|prof\.?|ir\.?)\s+").unwrap());
    let suffix = SUFFIX.get_or_init(|| {
        regex::Regex::new(r"(?i)(?:\s*,?\s*(?:A\.\s*Md\s*Kep\.?|S\.\s*Ked\.?|Sp\.\s*[\p{L}][\p{L}.-]{0,19}))+$")
            .unwrap()
    });
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut base = prefix.replace(&normalized, "").trim().to_owned();
    loop {
        let base_without_specialist = base
            .rsplit_once(' ')
            .filter(|(_, last)| last.eq_ignore_ascii_case("specialist"))
            .map(|(head, _)| head)
            .unwrap_or(&base);
        let next = suffix
            .replace(base_without_specialist, "")
            .trim_matches(|c: char| c.is_whitespace() || c == ',')
            .to_owned();
        if next == base {
            return base;
        }
        base = next;
    }
}

pub fn generate(id: i32, base: &str, batch: i32) -> String {
    let words: Vec<_> = base.split_whitespace().collect();
    let first = words.first().copied().unwrap_or("");
    let last = words.last().copied().unwrap_or("");
    let letters: String = first
        .chars()
        .take(2)
        .chain(last.chars().take(2))
        .collect::<String>()
        .to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase())
        .map(|c| format!("{:02}", c as u32 - 64))
        .collect();
    format!(
        "RH{}-{id:02}{letters}",
        char::from_u32(64 + batch as u32).unwrap_or('A')
    )
}
