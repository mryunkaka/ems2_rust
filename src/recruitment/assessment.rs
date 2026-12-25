use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

#[derive(Clone, Deserialize)]
struct Item {
    direction: String,
    weight: f64,
}
#[derive(Clone, Deserialize)]
struct BankItem {
    text: String,
    #[serde(rename = "trait")]
    trait_: String,
    direction: String,
    weight: f64,
    trap: bool,
    risky_answer: Option<String>,
}
#[derive(Deserialize)]
struct Bank {
    medical_questions: BTreeMap<u32, String>,
    assistant_bank: BTreeMap<u32, BankItem>,
    medical_traits: BTreeMap<String, BTreeMap<u32, Item>>,
}

fn bank() -> &'static Bank {
    static BANK: OnceLock<Bank> = OnceLock::new();
    BANK.get_or_init(|| {
        serde_json::from_str(include_str!("../../resources/data/recruitment-assessments.json"))
            .expect("assessment bank")
    })
}

#[derive(Serialize)]
pub struct Question {
    pub id: u32,
    pub text: String,
}

pub fn questions(assistant: bool, applicant: i32) -> Vec<Question> {
    let bank = bank();
    if !assistant {
        return bank
            .medical_questions
            .iter()
            .map(|(id, text)| Question {
                id: *id,
                text: text.clone(),
            })
            .collect();
    }
    let mut ranked: Vec<_> = bank
        .assistant_bank
        .keys()
        .map(|id| {
            let hash: String = Sha1::digest(format!("{applicant}|{id}|assistant-manager-bank").as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            (hash, *id)
        })
        .collect();
    ranked.sort();
    let mut ids: Vec<_> = ranked.into_iter().take(70).map(|(_, id)| id).collect();
    ids.sort();
    ids.into_iter()
        .map(|id| Question {
            id,
            text: bank.assistant_bank[&id].text.clone(),
        })
        .collect()
}

#[derive(Serialize)]
pub struct Assessment {
    pub scores: BTreeMap<String, f64>,
    pub bias: Vec<String>,
    pub cross: Vec<String>,
    pub total: f64,
    pub decision: String,
    pub narrative: String,
}

pub(crate) fn combined_decision(test: f64, interview: f64, confidence: f64, recommendation: &str) -> (f64, bool) {
    let score = rounded_composite(interview * 0.6 + test * 0.3 + confidence * 0.1);
    (score, score >= 70.0 && recommendation != "not_recommended")
}

fn rounded(n: f64) -> f64 {
    // Match PHP's decimal half-up rounding at floating-point boundaries.
    ((n * 100.0) + 1e-9).round() / 100.0
}

pub(crate) fn rounded_composite(n: f64) -> f64 {
    // PHP rounds the shortest decimal representation of the composite value.
    let decimal = n.to_string();
    let (whole, fraction) = decimal.split_once('.').unwrap_or((&decimal, ""));
    let mut digits = fraction.bytes().chain(std::iter::repeat(b'0'));
    let tenths = digits.next().unwrap() - b'0';
    let hundredths = digits.next().unwrap() - b'0';
    let round_up = digits.next().unwrap() >= b'5';
    let cents = whole.parse::<u32>().unwrap_or_default() * 100
        + u32::from(tenths) * 10
        + u32::from(hundredths)
        + u32::from(round_up);
    f64::from(cents) / 100.0
}

#[cfg(test)]
mod rounding_tests {
    use super::{combined_decision, evaluate_decision, rounded_composite};

    #[test]
    fn combined_decision_rounds_like_php_and_respects_rejection() {
        assert_eq!(combined_decision(72.35, 80.0, 80.0, "consider"), (77.71, true));
        assert_eq!(
            combined_decision(100.0, 100.0, 100.0, "not_recommended"),
            (100.0, false)
        );
        assert_eq!(combined_decision(0.0, 0.0, 0.0, "recommended"), (0.0, false));
    }

    #[test]
    fn decision_scoring_matches_php_fixtures() {
        for (assistant, fixture) in [
            (
                false,
                include_str!("../../tests/fixtures/candidate-decision-medical.json"),
            ),
            (
                true,
                include_str!("../../tests/fixtures/candidate-decision-assistant.json"),
            ),
            (
                true,
                include_str!("../../tests/fixtures/candidate-decision-assistant-traps.json"),
            ),
        ] {
            let fixture: serde_json::Value = serde_json::from_str(fixture).unwrap();
            let entries: crate::http::handlers::recruitment_candidates::OrderedAnswers =
                serde_json::from_str(&fixture["answers"].to_string()).unwrap();
            let order: Vec<_> = entries.0.iter().map(|(_, value)| value.as_str()).collect();
            let answers = entries.0.iter().cloned().collect();
            let result = evaluate_decision(
                assistant,
                &answers,
                &order,
                fixture["duration"].as_i64().unwrap() as i32,
                "ya",
                "-",
                "",
            );
            assert_eq!(result.total, fixture["total"].as_f64().unwrap());
            assert_eq!(result.decision, fixture["decision"].as_str().unwrap());
            assert_eq!(serde_json::to_value(result.bias).unwrap(), fixture["bias"]);
            assert_eq!(serde_json::to_value(result.cross).unwrap(), fixture["cross"]);
        }
    }

    #[test]
    fn empty_decision_answers_follow_php_defaults() {
        let result = evaluate_decision(false, &Default::default(), &[], 0, "ya", "-", "");
        assert!(result.bias.is_empty());
        assert_eq!(result.total, 38.0);
        assert_eq!(result.decision, "not_recommended");
    }

    #[test]
    fn composite_rounding_matches_php_decimal_boundaries() {
        assert_eq!(rounded_composite(59.144999999999996), 59.14);
        assert_eq!(rounded_composite(59.145), 59.15);
        assert_eq!(rounded_composite(1.005), 1.01);
        assert_eq!(rounded_composite(0.004999999999999893), 0.0);
    }
}

pub fn evaluate(
    assistant: bool,
    answers: &BTreeMap<u32, String>,
    duration: i32,
    rule: &str,
    responsibility: &str,
    motivation: &str,
) -> Assessment {
    let order: Vec<_> = answers.values().map(String::as_str).collect();
    evaluate_with_answer_order(assistant, answers, &order, duration, rule, responsibility, motivation)
}

pub fn evaluate_with_answer_order(
    assistant: bool,
    answers: &BTreeMap<u32, String>,
    answer_order: &[&str],
    duration: i32,
    rule: &str,
    responsibility: &str,
    motivation: &str,
) -> Assessment {
    evaluate_scoring(
        assistant,
        answers,
        answer_order,
        duration,
        rule,
        responsibility,
        motivation,
        true,
    )
}

pub(crate) fn evaluate_decision(
    assistant: bool,
    answers: &BTreeMap<u32, String>,
    answer_order: &[&str],
    duration: i32,
    rule: &str,
    responsibility: &str,
    motivation: &str,
) -> Assessment {
    evaluate_scoring(
        assistant,
        answers,
        answer_order,
        duration,
        rule,
        responsibility,
        motivation,
        true,
    )
}

fn evaluate_scoring(
    assistant: bool,
    answers: &BTreeMap<u32, String>,
    answer_order: &[&str],
    duration: i32,
    rule: &str,
    responsibility: &str,
    motivation: &str,
    include_trap_flags: bool,
) -> Assessment {
    let bank = bank();
    let mut traits = if assistant {
        let mut traits: BTreeMap<String, BTreeMap<u32, Item>> = [
            "focus",
            "social",
            "obedience",
            "consistency",
            "emotional_stability",
            "honesty_humility",
        ]
        .into_iter()
        .map(|t| (t.to_owned(), BTreeMap::new()))
        .collect();
        for id in answers.keys() {
            if let Some(item) = bank.assistant_bank.get(id) {
                if !item.trap {
                    if let Some(items) = traits.get_mut(&item.trait_) {
                        items.insert(
                            *id,
                            Item {
                                direction: item.direction.clone(),
                                weight: item.weight,
                            },
                        );
                    }
                }
            }
        }
        traits
    } else {
        bank.medical_traits.clone()
    };
    let mut scores = BTreeMap::new();
    let mut favorable = 0;
    let mut scored = 0;
    for (trait_name, items) in &mut traits {
        let mut raw = 0.0;
        let mut max = 0.0;
        for (id, item) in items {
            if let Some(answer) = answers.get(id) {
                let mut value = if answer == "ya" { 1 } else { 0 };
                if item.direction == "reverse" {
                    value = 1 - value;
                }
                raw += value as f64 * item.weight;
                max += item.weight;
                favorable += value;
                scored += 1;
            }
        }
        scores.insert(
            trait_name.clone(),
            if max > 0.0 { rounded(raw / max * 100.0) } else { 50.0 },
        );
    }
    let count = answers.len().max(1) as f64;
    let yes = answers.values().filter(|a| *a == "ya").count() as f64 / count;
    let no = answers.values().filter(|a| *a == "tidak").count() as f64 / count;
    let mut bias = Vec::new();
    if yes > 0.85 {
        bias.push("acquiescence_bias".to_owned());
    }
    if no > 0.85 {
        bias.push("disacquiescence_bias".to_owned());
    }
    let mut run = 0;
    let mut max_run = 0;
    let mut prev = "";
    for answer in answer_order {
        if *answer == prev {
            run += 1;
        } else {
            run = 1;
        }
        max_run = max_run.max(run);
        prev = answer;
    }
    if max_run >= 20 && (yes > 0.7 || no > 0.7) {
        bias.push("pattern_answering".into());
    }
    if scored >= 15 {
        let rate = favorable as f64 / scored as f64;
        if rate >= 0.90 {
            bias.push("uniform_favorable_bias".into());
        } else if rate <= 0.10 {
            bias.push("uniform_unfavorable_bias".into());
        }
    }
    if assistant && include_trap_flags {
        let hits = answers
            .iter()
            .filter(|(id, answer)| {
                bank.assistant_bank
                    .get(id)
                    .is_some_and(|item| item.trap && item.risky_answer.as_ref() == Some(*answer))
            })
            .count();
        if hits >= 2 {
            bias.push("trap_answering".into());
        }
        if hits >= 4 {
            bias.push("high_risk_trap_answering".into());
        }
    }
    let mut cross = Vec::new();
    let score = |name: &str| scores.get(name).copied().unwrap_or_default();
    if assistant {
        if score("obedience") < 55.0 {
            cross.push("sop_alignment_risk".into());
        }
        if score("consistency") < 60.0 {
            cross.push("consistency_risk".into());
        }
        if score("social") < 45.0 {
            cross.push("coordination_risk".into());
        }
    } else {
        if rule == "ya" && score("obedience") < 40.0 {
            cross.push("rule_commitment_mismatch".into());
        }
        if responsibility.trim() != "-" && score("consistency") < 50.0 {
            cross.push("multi_responsibility_risk".into());
        }
        if motivation.to_lowercase().contains("jangka panjang") && score("consistency") < 50.0 {
            cross.push("motivation_behavior_mismatch".into());
        }
    }
    let avg = [
        "focus",
        "social",
        "obedience",
        "consistency",
        "emotional_stability",
        "honesty_humility",
    ]
    .iter()
    .map(|name| scores.get(*name).copied().unwrap_or_default())
    .sum::<f64>()
        / scores.len().max(1) as f64;
    let mut penalty: f64 = bias
        .iter()
        .map(|b| match b.as_str() {
            "acquiescence_bias" | "disacquiescence_bias" | "pattern_answering" => 6.0,
            "trap_answering" => 5.0,
            "high_risk_trap_answering" => 8.0,
            "uniform_favorable_bias" => 12.0,
            "uniform_unfavorable_bias" => 10.0,
            _ => 4.0,
        })
        .sum();
    if assistant {
        penalty += if duration < 180 {
            14.0
        } else if duration < 240 {
            12.0
        } else if duration < 300 {
            8.0
        } else {
            0.0
        };
        penalty = (penalty + (cross.len() as f64 * 4.0).min(8.0)).min(45.0);
    } else {
        penalty += if duration < 45 {
            12.0
        } else if duration < 75 {
            8.0
        } else if duration < 105 {
            5.0
        } else {
            0.0
        };
        penalty = (penalty + (cross.len() as f64 * 3.0).min(6.0)).min(35.0);
    }
    let total = rounded_composite((avg - penalty).clamp(0.0, 100.0));
    let honesty = score("honesty_humility");
    let (recommended, rejected) = if assistant {
        (
            total >= 70.0
                && honesty >= 65.0
                && score("obedience") >= 65.0
                && score("consistency") >= 65.0
                && bias.is_empty()
                && (420..=5400).contains(&duration),
            total < 55.0
                || (honesty < 45.0 && total < 60.0)
                || (score("obedience") < 45.0 && total < 60.0)
                || bias.len() >= 2
                || cross.len() >= 2
                || duration < 240,
        )
    } else {
        (
            total >= 65.0 && honesty >= 60.0 && bias.is_empty() && (90..=2400).contains(&duration),
            total < 55.0 || (honesty < 40.0 && total < 60.0) || bias.len() >= 2 || duration < 60,
        )
    };
    let decision = if rejected {
        "not_recommended"
    } else if recommended {
        "recommended"
    } else {
        "consider"
    }
    .to_owned();
    let mut lines = Vec::new();
    lines.push(if honesty >= 75.0 { "Menunjukkan tingkat integritas pribadi yang tinggi, cenderung jujur, tidak manipulatif, dan menjaga etika kerja." }
        else if honesty >= 55.0 { "Menunjukkan integritas kerja yang cukup baik, meskipun masih dipengaruhi oleh situasi tertentu." }
        else { "Menunjukkan indikasi risiko integritas, sehingga perlu pengawasan dan sistem kerja yang jelas." });
    if score("focus") >= 65.0 && score("consistency") >= 65.0 {
        lines.push(if assistant { "Memiliki kecenderungan menjaga detail operasional dan konsistensi tindak lanjut, sesuai untuk peran pengawasan General Affair." }
            else { "Memiliki fokus dan daya tahan kerja yang baik, cocok untuk tugas dengan durasi panjang dan tekanan operasional." });
    } else if score("focus") < 50.0 {
        lines.push(if assistant {
            "Perlu dukungan sistem kerja yang rapi agar detail operasional dan tindak lanjut tidak mudah terlewat."
        } else {
            "Perlu dukungan strategi kerja untuk menjaga fokus dalam tugas jangka panjang."
        });
    }
    if score("emotional_stability") >= 65.0 {
        lines.push("Cenderung stabil secara emosional dan mampu mengelola tekanan kerja dengan cukup baik.");
    } else if score("emotional_stability") < 50.0 {
        lines.push("Memerlukan lingkungan kerja yang suportif untuk menjaga kestabilan emosi.");
    }
    lines.push(if assistant {
        if score("social") >= 65.0 {
            "Memiliki modal komunikasi dan koordinasi yang baik untuk menjembatani kebutuhan pimpinan dan tim lapangan."
        } else {
            "Cenderung berhati-hati dalam komunikasi sehingga perlu penguatan saat memimpin koordinasi lintas pihak."
        }
    } else if score("social") >= 65.0 {
        "Memiliki kecenderungan komunikatif dan relatif mudah berinteraksi dengan tim."
    } else {
        "Cenderung bekerja dengan gaya observatif dan tidak terlalu ekspresif secara sosial."
    });
    lines.push(match (decision.as_str(), assistant) {
        ("recommended", true) => "Secara keseluruhan, profil psikologis mendukung untuk dipertimbangkan pada peran General Affair yang menuntut SOP, koordinasi, dan akuntabilitas.",
        ("recommended", false) => "Secara keseluruhan, profil psikologis mendukung untuk dipertimbangkan pada peran yang membutuhkan tanggung jawab dan kepercayaan.",
        ("not_recommended", true) => "Secara keseluruhan, profil psikologis menunjukkan risiko yang perlu dipertimbangkan serius sebelum diberi peran kepemimpinan operasional.",
        ("not_recommended", false) => "Secara keseluruhan, profil psikologis menunjukkan beberapa risiko yang perlu dipertimbangkan secara serius.",
        _ => "Profil psikologis menunjukkan kombinasi kekuatan dan area pengembangan yang perlu dievaluasi lebih lanjut.",
    });
    Assessment {
        scores,
        bias,
        cross,
        total,
        decision,
        narrative: lines.join(" "),
    }
}

pub fn valid_answers(assistant: bool, applicant: i32, answers: &BTreeMap<u32, String>) -> bool {
    let ids: BTreeSet<_> = questions(assistant, applicant).into_iter().map(|q| q.id).collect();
    ids.len() == answers.len()
        && answers
            .iter()
            .all(|(id, value)| ids.contains(id) && matches!(value.as_str(), "ya" | "tidak"))
}
