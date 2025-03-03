-- Your SQL goes here
CREATE TABLE osu_oauth
(
    id            BIGINT PRIMARY KEY,
    osu_id        INTEGER NOT NULL,
    access_token  TEXT    NOT NULL,
    refresh_token TEXT    NOT NULL
)