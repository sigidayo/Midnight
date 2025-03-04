use crate::{DiscordContext, Error, context::Context, features::music};
use midnight_database::subscriptions::channel_subscription_handler;
use midnight_model::misc::{ChannelType, SubscriptionMode};
use poise::{reply::CreateReply, serenity_prelude::Mentionable};
use tracing::info;

#[poise::command(slash_command, rename = "mod", subcommands("channel"))]
pub async fn _mod(_: DiscordContext<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(slash_command, subcommands("channel_subscribe", "channel_unsubscribe"))]
pub async fn channel(_: DiscordContext<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(
    slash_command,
    rename = "subscribe",
    category = "Mod",
    required_permissions = "ADMINISTRATOR"
)]
pub async fn channel_subscribe(
    ctx: DiscordContext<'_>,
    channel_type: ChannelType,
) -> Result<(), Error> {
    let mut conn = Context::database().get_conn().await;

    channel_subscription_handler(
        &mut conn,
        ctx.channel_id().get() as i64,
        &channel_type,
        SubscriptionMode::Subscribe,
    )
    .await?;
    music::CHANNEL_CACHE.update_cache().await;
    info!(
        "Subscribed channel ID: {} to {:?} successfully",
        ctx.id(),
        channel_type
    );
    let builder = CreateReply::default()
        .content(format!(
            "Subscribed {} to {:?} successfully",
            ctx.channel_id().mention(),
            channel_type
        ))
        .ephemeral(true);
    ctx.send(builder).await?;

    Ok(())
}
#[poise::command(
    slash_command,
    rename = "unsubscribe",
    category = "Mod",
    required_permissions = "ADMINISTRATOR"
)]
pub async fn channel_unsubscribe(
    ctx: DiscordContext<'_>,
    channel_type: ChannelType,
) -> Result<(), Error> {
    let mut conn = Context::database().get_conn().await;

    channel_subscription_handler(
        &mut conn,
        ctx.channel_id().get() as i64,
        &channel_type,
        SubscriptionMode::Unsubscribe,
    )
    .await?;
    info!(
        "Unsubscribed channel ID: {} to {:?} successfully",
        ctx.id(),
        channel_type
    );
    let builder = CreateReply::default()
        .content(format!(
            "Unsubscribed {} to {:?} successfully",
            ctx.channel_id().mention(),
            channel_type
        ))
        .ephemeral(true);
    ctx.send(builder).await?;

    Ok(())
}
