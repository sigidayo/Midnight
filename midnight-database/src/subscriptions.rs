use crate::core::PooledConn;
use anyhow::Result;
use diesel::{ExpressionMethods, OptionalExtension, QueryDsl, SelectableHelper};
use diesel_async::RunQueryDsl;
use midnight_model::database::OsuOauth;
use midnight_model::schema::osu_oauth::dsl::osu_oauth;
use midnight_model::{
    database::{Beatmapsets, ChannelKind, Subscriptions, UserTopPlaySubscription},
    misc::{ChannelType, SubscriptionMode},
    schema::{
        self, beatmapset_subscriptions::dsl::beatmapset_subscriptions,
        beatmapsets::dsl::beatmapsets, subscriptions::dsl::subscriptions,
        user_top_play_subscription::dsl::user_top_play_subscription,
    },
};

macro_rules! load_subscription {
    ($conn:expr, $matchable:ident, [$($kind:ident),*]) => {
        match $matchable {
            $(
                ChannelType::$kind => {
                subscriptions
                    .filter(schema::subscriptions::kind.eq(ChannelKind::$kind))
                    .load::<Subscriptions>($conn)
                    .await?
                }
            )*
        }
    };
}
macro_rules! set_subscription {
    ($conn:expr, $channel:expr, $matchable:ident, $mode:ident, [$($kind:ident),*]) => {
        let kind = match $matchable {
            $(
                ChannelType::$kind => ChannelKind::$kind,
            )*
        };
        match $mode {
            SubscriptionMode::Subscribe => {
                diesel::insert_into(subscriptions)
                    .values((
                        schema::subscriptions::channel_id.eq($channel),
                        schema::subscriptions::kind.eq(kind),
                    ))
                    .execute($conn)
                    .await?
            }
            SubscriptionMode::Unsubscribe => {
                diesel::delete(subscriptions)
                    .filter(schema::subscriptions::channel_id.eq($channel))
                    .filter(schema::subscriptions::kind.eq(kind))
                    .execute($conn)
                    .await?
            }
        };
    };
}

pub async fn channel_subscription_handler(
    conn: &mut PooledConn<'_>,
    channel_id: i64,
    type_: &ChannelType,
    mode: SubscriptionMode,
) -> Result<()> {
    set_subscription!(
        conn,
        channel_id,
        type_,
        mode,
        [Mapfeed, Music, Groups, TopPlays]
    );
    Ok(())
}

pub async fn fetch_all_subscribed_channels(
    conn: &mut PooledConn<'_>,
    type_: ChannelType,
) -> Result<Vec<i64>> {
    let rows = load_subscription!(conn, type_, [Mapfeed, Music, Groups, TopPlays]);
    Ok(rows.iter().map(|r| r.channel_id).collect::<Vec<i64>>())
}

pub async fn beatmap_subscription_handler(
    conn: &mut PooledConn<'_>,
    user_id: i64,
    beatmap_id: i32,
    type_: SubscriptionMode,
) -> Result<()> {
    match type_ {
        SubscriptionMode::Subscribe => {
            let beatmap = beatmapsets
                .filter(schema::beatmapsets::id.eq(&beatmap_id))
                .select(Beatmapsets::as_select())
                .get_result(conn)
                .await?;
            diesel::insert_into(beatmapset_subscriptions)
                .values((
                    schema::beatmapset_subscriptions::user_id.eq(&user_id),
                    schema::beatmapset_subscriptions::beatmapset_id.eq(beatmap.id),
                ))
                .execute(conn)
                .await?;
        }
        SubscriptionMode::Unsubscribe => {
            diesel::delete(beatmapset_subscriptions)
                .filter(schema::beatmapset_subscriptions::user_id.eq(&user_id))
                .filter(schema::beatmapset_subscriptions::beatmapset_id.eq(&beatmap_id))
                .execute(conn)
                .await?;
        }
    }
    Ok(())
}

pub async fn user_top_play_subscription_handler(
    conn: &mut PooledConn<'_>,
    user_id: i64,
    guild_id: i64,
) -> Result<Option<()>> {
    let user = osu_oauth
        .filter(schema::osu_oauth::id.eq(user_id))
        .select(OsuOauth::as_select())
        .get_result(conn)
        .await?;
    let is_tracked = user_top_play_subscription
        .filter(schema::user_top_play_subscription::user_id.eq(user.id))
        .filter(schema::user_top_play_subscription::guild_id.eq(guild_id))
        .select(UserTopPlaySubscription::as_select())
        .get_result(conn)
        .await
        .optional()?;

    match is_tracked {
        None => {
            diesel::insert_into(user_top_play_subscription)
                .values((
                    schema::user_top_play_subscription::user_id.eq(user.id),
                    schema::user_top_play_subscription::guild_id.eq(guild_id),
                ))
                .execute(conn)
                .await?;
            Ok(Some(()))
        }
        Some(user) => {
            diesel::delete(user_top_play_subscription)
                .filter(schema::user_top_play_subscription::user_id.eq(user.user_id))
                .filter(schema::user_top_play_subscription::guild_id.eq(user.guild_id))
                .execute(conn)
                .await?;
            Ok(None)
        }
    }
}
