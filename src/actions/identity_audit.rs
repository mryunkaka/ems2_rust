use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::medical_codes;

#[derive(Deserialize)]
pub struct RemoteIdentity {
    pub name: String,
    pub staff: Option<String>,
    pub citizen: Option<String>,
    pub source: String,
}

pub struct LocalIdentity {
    pub name: String,
    pub citizen: Option<String>,
    pub resigned: bool,
}

#[derive(Serialize)]
pub struct IdentityFinding {
    pub source: String,
    pub remote_name: String,
    pub staff_id: Option<String>,
    pub remote_citizen_id: Option<String>,
    pub account_name: Option<String>,
    pub citizen_id: Option<String>,
    pub finding: String,
    pub action: String,
}

fn id_key(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn name_key(value: &str) -> String {
    static DEGREES: OnceLock<regex::Regex> = OnceLock::new();
    let degrees = DEGREES.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:\s*,?\s*(?:S\.?\s*Kep\.?|Ns\.?|M\.?\s*Kes\.?|M\.?\s*Med\.?|M\.?\s*Sc\.?|MARS|MPH|S\.?\s*Si\.?))+$",
        )
        .unwrap()
    });
    let value = value.trim();
    let value = if value.get(..2).is_some_and(|prefix| prefix.eq_ignore_ascii_case("RH"))
        && value[2..].trim_start().starts_with('-')
    {
        value[2..].trim_start().trim_start_matches('-').trim()
    } else {
        value
    };
    let base = medical_codes::base_name(value);
    degrees
        .replace(&base, "")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn findings(remote: Vec<RemoteIdentity>, local: Vec<LocalIdentity>) -> Vec<IdentityFinding> {
    let mut ids: HashMap<String, Vec<usize>> = HashMap::new();
    let mut names: HashMap<String, Vec<usize>> = HashMap::new();
    let mut resigned_ids = HashSet::new();
    let mut resigned_names = HashSet::new();
    for (index, account) in local.iter().enumerate() {
        let id = id_key(account.citizen.as_deref().unwrap_or_default());
        let name = name_key(&account.name);
        if account.resigned {
            if !id.is_empty() {
                resigned_ids.insert(id);
            }
            if !name.is_empty() {
                resigned_names.insert(name);
            }
        } else {
            if !id.is_empty() {
                ids.entry(id).or_default().push(index);
            }
            if !name.is_empty() {
                names.entry(name).or_default().push(index);
            }
        }
    }
    let mut results = Vec::new();
    let mut duplicates: Vec<_> = ids.iter().filter(|(_, matches)| matches.len() > 1).collect();
    duplicates.sort_by_key(|(id, _)| *id);
    for (id, matches) in duplicates {
        results.push(IdentityFinding {
            source: "Web farmasi".into(),
            remote_name: "—".into(),
            staff_id: None,
            remote_citizen_id: None,
            account_name: Some(
                matches
                    .iter()
                    .map(|i| local[*i].name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            citizen_id: Some(id.clone()),
            finding: "ID warga ganda".into(),
            action: "HR dan tim medis: pastikan pemilik ID, lalu perbaiki ID yang terduplikasi.".into(),
        });
    }
    let mut seen = HashSet::new();
    for person in remote {
        let name = name_key(&person.name);
        let citizen = id_key(person.citizen.as_deref().unwrap_or_default());
        let staff = id_key(person.staff.as_deref().unwrap_or_default());
        if !seen.insert((person.source.clone(), name.clone(), citizen.clone(), staff.clone())) {
            continue;
        }
        let mut matched = HashSet::new();
        for id in [&citizen, &staff].into_iter().filter(|id| !id.is_empty()) {
            matched.extend(ids.get(id).into_iter().flatten().copied());
        }
        let name_matches = names.get(&name).map(Vec::as_slice).unwrap_or_default();
        if matched.is_empty()
            && name_matches.is_empty()
            && (resigned_ids.contains(&citizen) || resigned_ids.contains(&staff) || resigned_names.contains(&name))
        {
            continue;
        }
        let mut issues = Vec::new();
        if matched.is_empty() && name_matches.is_empty() {
            issues.push("Akun farmasi belum ditemukan");
        } else {
            if citizen.is_empty() && staff.is_empty() {
                issues.push("ID warga dan ID staf kosong");
            }
            if matched.len() > 1 {
                issues.push("ID mengarah ke nama berbeda");
            }
            if !citizen.is_empty()
                && !staff.is_empty()
                && matched.len() == 1
                && (ids.contains_key(&citizen) != ids.contains_key(&staff))
            {
                issues.push("ID warga dan ID staf belum sama-sama cocok");
            }
            if matched.len() == 1 {
                let account = &local[*matched.iter().next().unwrap()];
                if !name.is_empty() && name_key(&account.name) != name {
                    issues.push("Nama berbeda dari web utama");
                }
            } else if matched.is_empty() {
                issues.push(if name_matches.len() > 1 {
                    "Nama mirip dengan beberapa akun"
                } else {
                    "Nama sama, tetapi ID tidak cocok"
                });
            }
            if [&citizen, &staff]
                .into_iter()
                .any(|id| !id.is_empty() && ids.get(id).is_some_and(|matches| matches.len() > 1))
            {
                issues.push("ID warga ganda di web utama");
            }
        }
        if issues.is_empty() {
            continue;
        }
        let mut indices: Vec<_> = if matched.is_empty() {
            name_matches.to_vec()
        } else {
            matched.into_iter().collect()
        };
        indices.sort_unstable();
        let account_name = (!indices.is_empty()).then(|| {
            indices
                .iter()
                .map(|i| local[*i].name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        });
        let local_ids: Vec<_> = indices.iter().filter_map(|i| local[*i].citizen.as_deref()).collect();
        let citizen_id = (!local_ids.is_empty()).then(|| local_ids.join(", "));
        let action =
            if issues.contains(&"ID warga ganda di web utama") || issues.contains(&"ID mengarah ke nama berbeda") {
                "HR dan tim medis: pastikan pemilik kedua ID sebelum memperbaiki data."
            } else if issues.contains(&"ID warga dan ID staf kosong") {
                "Minta petugas melengkapi Citizen ID dan Staff ID di web utama."
            } else {
                "Konfirmasi nama dan kedua ID kepada petugas sebelum memperbaiki akun."
            };
        results.push(IdentityFinding {
            source: person.source,
            remote_name: person.name,
            staff_id: person.staff,
            remote_citizen_id: person.citizen,
            account_name,
            citizen_id,
            finding: issues.join(", "),
            action: action.into(),
        });
    }
    results.sort_by_key(|row| {
        (
            row.source.to_lowercase(),
            row.remote_name.to_lowercase(),
            row.finding.clone(),
        )
    });
    results
}
