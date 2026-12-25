use app::models::UserRh;

macro_rules! create {
    (UserRh in $division:literal { $($fields:tt)* }) => {
        async {
            let user = crate::support::create!(UserRh { $($fields)* }).await?;
            let division = $division;
            laravel::db::query!("UPDATE user_rh SET division={division} WHERE id={user.id}").statement().await?;
            Ok::<_, laravel::Error>(user)
        }
    };
    (UserRh { $($fields:tt)* }) => {
        async {
            let user = laravel::model::create!(UserRh { $($fields)* }).await?;
            crate::support::complete_account(user).await
        }
    };
    ($($tokens:tt)*) => {
        laravel::model::create!($($tokens)*)
    };
}

pub(crate) use create;

pub(crate) async fn complete_account(user: UserRh) -> laravel::Result<UserRh> {
    laravel::db::query!(
        "UPDATE user_rh SET tanggal_lahir_ic='1998-04-28',file_kontrak_kerja='qa/contract.png'
         WHERE id={user.id}"
    )
    .statement()
    .await?;
    Ok(user)
}
