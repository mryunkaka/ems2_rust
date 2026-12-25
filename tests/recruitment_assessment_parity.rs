use app::recruitment::assessment;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Fixture {
    assistant: bool,
    applicant: i32,
    ids: Vec<u32>,
    answers: BTreeMap<u32, String>,
    scores: BTreeMap<String, f64>,
    bias: Vec<String>,
    cross: Vec<String>,
    total: f64,
    decision: String,
    narrative: String,
}

#[test]
fn assessment_matches_ems2_scoring_and_question_selection() {
    let cases: Vec<Fixture> =
        serde_json::from_str(include_str!("fixtures/recruitment-assessment-parity.json")).unwrap();
    for case in cases {
        let ids: Vec<_> = assessment::questions(case.assistant, case.applicant)
            .into_iter()
            .map(|q| q.id)
            .collect();
        assert_eq!(ids, case.ids);
        assert!(assessment::valid_answers(case.assistant, case.applicant, &case.answers));
        let result = assessment::evaluate(
            case.assistant,
            &case.answers,
            600,
            "ya",
            "Instansi lain",
            "jangka panjang",
        );
        assert_eq!(result.scores, case.scores);
        assert_eq!(result.bias, case.bias);
        assert_eq!(result.cross, case.cross);
        assert_eq!(result.total, case.total);
        assert_eq!(result.decision, case.decision);
        assert_eq!(result.narrative, case.narrative);
    }
}

#[derive(Deserialize)]
struct BoundaryForm {
    rule_commitment: String,
    other_city_responsibility: String,
    motivation: String,
}

#[derive(Deserialize)]
struct BoundaryFixture {
    assistant: bool,
    applicant: i32,
    ids: Vec<u32>,
    answers: BTreeMap<u32, String>,
    scores: BTreeMap<String, f64>,
    bias: Vec<String>,
    cross: Vec<String>,
    total: f64,
    decision: String,
    narrative: String,
    duration: i32,
    form: BoundaryForm,
}

#[test]
fn assessment_matches_ems2_at_duration_and_response_boundaries() {
    let cases: Vec<BoundaryFixture> =
        serde_json::from_str(include_str!("fixtures/recruitment-assessment-boundaries.json")).unwrap();
    for (index, case) in cases.into_iter().enumerate() {
        let expected = &case;
        let ids: Vec<_> = assessment::questions(expected.assistant, expected.applicant)
            .into_iter()
            .map(|q| q.id)
            .collect();
        assert_eq!(ids, expected.ids, "case {index}");
        let result = assessment::evaluate(
            expected.assistant,
            &expected.answers,
            case.duration,
            &case.form.rule_commitment,
            &case.form.other_city_responsibility,
            &case.form.motivation,
        );
        assert_eq!(result.scores, expected.scores, "case {index}");
        assert_eq!(result.bias, expected.bias, "case {index}");
        assert_eq!(result.cross, expected.cross, "case {index}");
        assert_eq!(result.total, expected.total, "case {index}");
        assert_eq!(result.decision, expected.decision, "case {index}");
        assert_eq!(result.narrative, expected.narrative, "case {index}");
    }
}
