use app::models::UserRh;
use laravel::{db, testing::prelude::*};
mod support;
use support::create;
#[laravel::test]
#[ignore = "Run explicitly for the PHP navigation parity audit"]
async fn navigation_matrix(app: Application) -> laravel::Result<()> {
    for unit in ["roxwood", "alta"] {
        for role in [
            "Staff",
            "Probation Manager",
            "Assisten Manager",
            "Lead Manager",
            "Head Manager",
            "Vice Director",
            "Director",
            "Interviewer & Trainer",
        ] {
            let name = format!("Audit {unit} {role}");
            let user = create!(UserRh {
                full_name: name.clone(),
                password: "1234",
                is_active: 1,
                is_verified: 1,
                role: role,
                unit_code: unit
            })
            .await?;
            for division in [
                "Medis",
                "Executive",
                "Secretary",
                "Human Capital",
                "Human Resource",
                "Disciplinary Committee",
                "General Affair",
                "Medical Affair",
                "Forensic",
                "Unknown",
            ] {
                for position in ["doctor", "trainee"] {
                    db::query!("UPDATE user_rh SET division={division},position={position} WHERE id={user.id}")
                        .statement()
                        .await?;
                    app.get("/dashboard").acting_as(&user).await.assert_ok().assert_inertia()
                      .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
                        println!("NAV_AUDIT {}",serde_json::json!({"name":name,"unit":unit,"role":role,"division":division,"position":position,"hidden":hidden}));
                        true
                      });
                }
            }
        }
    }
    Ok(())
}
