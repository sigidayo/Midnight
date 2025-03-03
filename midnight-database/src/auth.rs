use crate::core::PooledConn;
use anyhow::Result;
use diesel::ExpressionMethods;
use diesel::OptionalExtension;
use diesel::QueryDsl;
use diesel::SelectableHelper;
use diesel_async::RunQueryDsl;
use midnight_model::{
    database::OsuOauth,
    schema::{self, osu_oauth::dsl::osu_oauth},
};

pub async fn insert_user(conn: &mut PooledConn<'_>, user: OsuOauth) -> Result<()> {
    diesel::insert_into(osu_oauth)
        .values(user)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn get_user(conn: &mut PooledConn<'_>, user_id: i64) -> Result<Option<OsuOauth>> {
    Ok(osu_oauth
        .filter(schema::osu_oauth::id.eq(&user_id))
        .select(OsuOauth::as_select())
        .first::<OsuOauth>(conn)
        .await
        .optional()?)
}
