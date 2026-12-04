use app::integrations::medical_center::{normalize_record, resolve_local_staff_batch};
use laravel::Application;
use serde_json::json;

#[laravel::test]
async fn resolves_remote_staff_only_to_unique_roxwood_users(_app: Application) -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, citizen_id VARCHAR(50) NULL, unit_code VARCHAR(20) NULL)"
    )
    .update()
    .await?;

    let doctor_name = "Synthetic Doctor";
    let doctor_citizen_id = "DOC-SYNTH-1";
    let doctor_unit = "roxwood";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, citizen_id, unit_code) VALUES ({doctor_name}, {doctor_citizen_id}, {doctor_unit})"
    )
    .update()
    .await?;
    let assistant_name = "Synthetic Assistant";
    let assistant_citizen_id = "AST-SYNTH-1";
    let assistant_unit = "roxwood";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, citizen_id, unit_code) VALUES ({assistant_name}, {assistant_citizen_id}, {assistant_unit})"
    )
    .update()
    .await?;
    let wrong_unit_name = "Synthetic Alta User";
    let wrong_unit_citizen_id = "ALT-SYNTH-1";
    let wrong_unit = "alta";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, citizen_id, unit_code) VALUES ({wrong_unit_name}, {wrong_unit_citizen_id}, {wrong_unit})"
    )
    .update()
    .await?;

    let mut records = vec![
        normalize_record(&json!({
            "id":"remote-synthetic-1",
            "dpjp":{"name":"Synthetic Doctor", "citizen_id":"doc-synth-1"},
            "creator":{"name":"Synthetic Doctor", "citizen_id":"DOC-SYNTH-1"},
            "members":[
                {"role":"Dokter DPJP", "name":"Synthetic Doctor", "citizen_id":"DOC-SYNTH-1"},
                {"role":"Asisten Operasi", "name":"Synthetic Assistant", "citizen_id":"AST-SYNTH-1"}
            ],
            "medical_details":{"pasien":{"nama_pasien":"Synthetic Patient"}}
        })),
        normalize_record(&json!({
            "id":"remote-synthetic-2",
            "dpjp":{"name":"Synthetic Alta User", "citizen_id":"ALT-SYNTH-1"}
        })),
    ];

    resolve_local_staff_batch(&mut records).await?;
    let columns = &records[0].columns;
    assert_eq!(columns["doctor_id"], 1);
    assert_eq!(columns["assistant_id"], 2);
    assert_eq!(columns["created_by"], 1);
    assert_eq!(columns["remote_local_assistant_ids"], json!([2]));
    assert_eq!(columns["remote_dpjp_json"]["local_name"], "Synthetic Doctor");
    assert_eq!(
        columns["remote_assistants_json"]["member_1"]["local_name"],
        "Synthetic Assistant"
    );
    assert_eq!(columns["remote_team_json"][1]["local_id"], 2);
    assert_eq!(
        records[1].columns["doctor_id"],
        serde_json::Value::Null,
        "Alta staff must not be considered for Roxwood matching"
    );

    Ok(())
}
