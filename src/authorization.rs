pub fn is_programmer_roxwood(full_name: Option<&str>) -> bool {
    let Some(full_name) = full_name else {
        return false;
    };

    let trimmed = full_name.trim();
    let lowered = trimmed.to_ascii_lowercase();
    let name = if lowered.starts_with("dr.") && trimmed[3..].chars().next().is_some_and(char::is_whitespace) {
        &trimmed[3..]
    } else if lowered.starts_with("dr ") {
        &trimmed[2..]
    } else {
        trimmed
    };

    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .eq_ignore_ascii_case("programmer roxwood")
}

pub fn programmer_has_full_dashboard_access(full_name: Option<&str>, _division: Option<&str>) -> bool {
    is_programmer_roxwood(full_name)
}

/// The medical-center read-only monitor is shared with Executive, while Programmer Roxwood
/// bypasses the division condition exactly as in the PHP page and sidebar.
pub fn can_view_medical_center_monitor(full_name: Option<&str>, division: Option<&str>) -> bool {
    if programmer_has_full_dashboard_access(full_name, division) {
        return true;
    }

    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    matches!(
        division.as_str(),
        "executive" | "devisi executive" | "divisi executive" | "division executive"
    )
}

/// Mirrors the Medical Affair menu grants used by AI medical-record validation.
/// Executive and Secretary can enter every division; Forensic may review Medical Affair records.
pub fn can_access_medical_affair(full_name: Option<&str>, division: Option<&str>) -> bool {
    if programmer_has_full_dashboard_access(full_name, division) {
        return true;
    }
    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        division.as_str(),
        "executive"
            | "devisi executive"
            | "divisi executive"
            | "division executive"
            | "secretary"
            | "sekertaris"
            | "sekretaris"
            | "devisi secretary"
            | "divisi secretary"
            | "division secretary"
            | "forensic"
            | "forensik"
            | "devisi forensic"
            | "divisi forensic"
            | "division forensic"
            | "medical affair"
            | "devisi medical affair"
            | "divisi medical affair"
            | "division medical affair"
    )
}

/// EMS2's pharmacy recap is available to every authenticated position except trainees.
pub fn can_access_pharmacy_recap(position: Option<&str>) -> bool {
    let normalized = position
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    !normalized.is_empty() && !matches!(normalized.as_str(), "trainee" | "training")
}

/// Mirrors the manual transaction entry grant on `dashboard/konsumen.php`.
pub fn can_enter_manual_pharmacy(division: Option<&str>) -> bool {
    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        division.as_str(),
        "executive"
            | "devisi executive"
            | "divisi executive"
            | "division executive"
            | "general affair"
            | "devisi general affair"
            | "divisi general affair"
            | "division general affair"
    )
}

/// Mirrors ems_require_division_access(['Human Resource']) including the
/// cross-division grants and Programmer Roxwood bypass in the legacy helper.
pub fn can_view_hr_history(full_name: Option<&str>, division: Option<&str>) -> bool {
    if is_programmer_roxwood(full_name) {
        return true;
    }
    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        division.as_str(),
        "executive"
            | "devisi executive"
            | "divisi executive"
            | "division executive"
            | "secretary"
            | "sekertaris"
            | "sekretaris"
            | "devisi sekertaris"
            | "divisi sekertaris"
            | "division secretary"
            | "human resource"
            | "devisi human resource"
            | "divisi human resource"
            | "division human resource"
            | "human capital"
            | "devisi human capital"
            | "divisi human capital"
            | "division human capital"
    )
}

/// Mirrors EMS2's role aliases for cuti/resign approval and history correction.
pub fn can_approve_cuti_resign(role: Option<&str>) -> bool {
    let role = role
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        role.as_str(),
        "probation manager"
            | "probation_manager"
            | "staff manager"
            | "assistant manager"
            | "assisten manager"
            | "lead manager"
            | "manager"
            | "head manager"
            | "vice director"
            | "director"
    )
}

#[cfg(test)]
mod tests {
    use super::{
        can_access_medical_affair, can_access_pharmacy_recap, can_approve_cuti_resign, can_enter_manual_pharmacy,
        can_view_hr_history, can_view_medical_center_monitor, is_programmer_roxwood,
        programmer_has_full_dashboard_access,
    };

    #[test]
    fn pharmacy_recap_denies_trainees_but_allows_other_positions() {
        assert!(!can_access_pharmacy_recap(Some("Trainee")));
        assert!(!can_access_pharmacy_recap(Some(" training ")));
        assert!(can_access_pharmacy_recap(Some("Medic")));
        assert!(!can_access_pharmacy_recap(None));
    }

    #[test]
    fn manual_pharmacy_entry_is_limited_to_legacy_divisions() {
        for division in [
            "Executive",
            "Divisi Executive",
            "General Affair",
            "Devisi General Affair",
        ] {
            assert!(can_enter_manual_pharmacy(Some(division)), "{division}");
        }
        assert!(!can_enter_manual_pharmacy(Some("Medical Affair")));
        assert!(!can_enter_manual_pharmacy(Some("Medis")));
        assert!(!can_enter_manual_pharmacy(None));
    }

    #[test]
    fn leave_approval_matches_manager_aliases_and_denies_other_roles() {
        for role in [
            "Probation Manager",
            "probation_manager",
            "Staff Manager",
            "Assistant Manager",
            "Assisten Manager",
            "Lead Manager",
            "Manager",
            "Head Manager",
            "Vice Director",
            "Director",
        ] {
            assert!(can_approve_cuti_resign(Some(role)), "{role}");
        }
        assert!(!can_approve_cuti_resign(Some("Staff")));
        assert!(!can_approve_cuti_resign(None));
    }

    #[test]
    fn hr_history_matches_division_grants_and_programmer_bypass() {
        for division in [
            "Human Resource",
            "Divisi Human Resource",
            "Human Capital",
            "Executive",
            "Secretary",
        ] {
            assert!(can_view_hr_history(Some("Synthetic Viewer"), Some(division)));
        }
        assert!(can_view_hr_history(Some("Dr. Programmer Roxwood"), Some("Medis")));
        assert!(!can_view_hr_history(Some("Synthetic Viewer"), Some("Medis")));
        assert!(!can_view_hr_history(None, None));
    }

    #[test]
    fn recognizes_the_programmer_account_without_a_title() {
        assert!(is_programmer_roxwood(Some("Programmer Roxwood")));
    }

    #[test]
    fn recognizes_the_programmer_account_with_optional_doctor_prefix() {
        assert!(is_programmer_roxwood(Some(" Dr.   Programmer Roxwood ")));
        assert!(is_programmer_roxwood(Some("DR Programmer Roxwood")));
    }

    #[test]
    fn rejects_other_or_missing_names() {
        assert!(!is_programmer_roxwood(Some("Programmer Alta")));
        assert!(!is_programmer_roxwood(None));
    }

    #[test]
    fn programmer_dashboard_access_does_not_depend_on_division() {
        assert!(programmer_has_full_dashboard_access(Some("Programmer Roxwood"), None));
        assert!(programmer_has_full_dashboard_access(
            Some("Dr. Programmer Roxwood"),
            Some("Medical Records")
        ));
    }

    #[test]
    fn programmer_monitor_access_bypasses_any_division_but_other_users_need_executive() {
        assert!(can_view_medical_center_monitor(
            Some("Dr. Programmer Roxwood"),
            Some("General Affair")
        ));
        assert!(can_view_medical_center_monitor(Some("Programmer Roxwood"), None));
        assert!(can_view_medical_center_monitor(
            Some("Executive Staff"),
            Some("Division Executive")
        ));
        assert!(!can_view_medical_center_monitor(
            Some("General Staff"),
            Some("General Affair")
        ));
        assert!(can_view_medical_center_monitor(
            Some("Programmer Alta"),
            Some("Executive")
        ));
        assert!(!can_view_medical_center_monitor(
            Some("Programmer Alta"),
            Some("General Affair")
        ));
    }

    #[test]
    fn medical_affair_grant_matches_legacy_division_menu() {
        assert!(can_access_medical_affair(Some("Programmer Roxwood"), Some("Medis")));
        assert!(can_access_medical_affair(Some("Dr. Programmer Roxwood"), None));
        assert!(can_access_medical_affair(
            Some("Programmer Roxwood"),
            Some("Unrelated Division")
        ));
        assert!(can_access_medical_affair(Some("Staff"), Some("Forensic")));
        assert!(can_access_medical_affair(Some("Staff"), Some("Medical Affair")));
        assert!(can_access_medical_affair(Some("Staff"), Some("Secretary")));
        assert!(!can_access_medical_affair(Some("Staff"), Some("Medis")));
        assert!(!can_access_medical_affair(Some("Staff"), Some("Human Capital")));
    }
}
