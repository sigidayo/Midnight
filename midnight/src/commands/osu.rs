use crate::config::CONFIG;
use crate::context::Context;
use crate::{DiscordContext, Error};
use midnight_database::auth;
use midnight_model::database::OsuOauth;
use midnight_web::server::INTERMEDIARY;
use poise::CreateReply;
use poise::serenity_prelude::{Colour, CreateEmbed, CreateEmbedAuthor, Mentionable};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time;
use tracing::{debug, info};

#[poise::command(slash_command)]
pub async fn link(ctx: DiscordContext<'_>) -> Result<(), Error> {
    let user_id = ctx.author().id.get();

    let (tx, rx) = oneshot::channel::<String>();
    INTERMEDIARY.insert(user_id, tx);

    let link = format!(
        "https://osu.ppy.sh/oauth/authorize?client_id={}&response_type=code&scope=identify&state={}",
        CONFIG.tokens.osu_client_id, user_id
    );
    let handle = ctx
        .send(
            CreateReply::default()
                .embed(
                    CreateEmbed::default()
                        .title("Link your osu! profile here")
                        .description(format!("[Click Here]({})", link)),
                )
                .ephemeral(true),
        )
        .await?;

    let oauth_code = match time::timeout(Duration::from_secs(30), rx).await {
        Ok(Ok(code)) => code,
        _ => {
            INTERMEDIARY.remove(&user_id);
            ctx.send(
                CreateReply::default().content(format!("Timed out. {}", ctx.author().mention())),
            )
            .await?;
            return Ok(());
        }
    };

    let osu = Context::osu();
    let auth = osu.exchange_code_for_bearer(oauth_code.as_str()).await?;
    let me = osu.get_me(&auth.access_token, &auth.refresh_token).await?;

    let mut conn = Context::database().get_conn().await;
    auth::insert_user(
        &mut conn,
        OsuOauth {
            id: user_id as i64,
            osu_id: me.id,
            access_token: auth.access_token,
            refresh_token: auth.refresh_token,
        },
    )
    .await?;

    handle
        .edit(
            ctx,
            CreateReply::default().embed(
                CreateEmbed::default()
                    .author(CreateEmbedAuthor::new(me.username).icon_url(me.avatar_url))
                    .description(format!(
                        "Successfully linked {} to osu! user",
                        ctx.author().mention()
                    ))
                    .colour(Colour::new(0x80ff80)),
            ),
        )
        .await?;

    Ok(())
}

/// Track your osu profile's scores
#[poise::command(slash_command)]
pub async fn track(ctx: DiscordContext<'_>) -> Result<(), Error> {
    let mut conn = Context::database().get_conn().await;
    let Some(auth) = auth::get_user(&mut conn, ctx.author().id.get() as i64).await? else {
        ctx.send(
            CreateReply::default()
                .embed(
                    CreateEmbed::default()
                        .description("Please link your osu! profile using the /link command first"),
                )
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    };
    let me = Context::osu()
        .get_me(&auth.access_token, &auth.refresh_token)
        .await?;
    debug!("{me:#?}");

    Ok(())
}
