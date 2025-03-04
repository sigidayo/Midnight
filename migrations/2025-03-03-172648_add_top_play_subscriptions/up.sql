-- Your SQL goes here
CREATE TABLE user_top_play_subscription
(
    id       SERIAL PRIMARY KEY,
    user_id  BIGINT NOT NULL REFERENCES osu_oauth (id),
    guild_id BIGINT NOT NULL
);
ALTER TABLE user_top_play_subscription
    ADD CONSTRAINT uq_user_top_play_subscription UNIQUE (user_id, guild_id);

ALTER TYPE channel_kind ADD VALUE 'top_plays';