use anyhow::{Result, anyhow, bail};
use enum_dispatch::enum_dispatch;
use futures::{
    TryStreamExt,
    stream::{self, StreamExt},
};
use midnight_model::database::OsuOauth;
use midnight_model::osu::{
    AuthResponse, Beatmapset, BeatmapsetVec, OsuUser, Score, ScoresResponse, SearchResponse,
};
use midnight_util::constants::{
    MAX_CONCURRENT_REQUESTS, OSU_BASE_URL, OSU_SCORE_UPDATE_INTERVAL, OSU_TOKEN_GRANT_URL,
};
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue},
};
use smallvec::SmallVec;
use tokio::{sync::RwLock, task, time::sleep};
use tracing::{debug, error, info, warn};

const ACCESS_TOKEN_KEY: &str = r#""access_token":""#;

pub struct Osu {
    config: OsuConfig,
    client: Client,
    authorisation: RwLock<Option<String>>,
    score_observers: RwLock<Vec<Observers>>,
}

struct OsuConfig {
    client_id: u32,
    client_secret: Box<str>,
}

impl Osu {
    pub fn new(client_id: u32, client_secret: &str, reqwest_client: Client) -> Self {
        Self {
            config: OsuConfig {
                client_id,
                client_secret: client_secret.into(),
            },
            client: reqwest_client,
            score_observers: RwLock::new(Vec::new()),
            authorisation: RwLock::new(None),
        }
    }

    async fn reauthorise(&self) -> Result<()> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );

        let body = format!(
            "client_id={}&client_secret={}&grant_type=client_credentials&scope=public",
            self.config.client_id, self.config.client_secret
        );

        let res = self
            .client
            .post(OSU_TOKEN_GRANT_URL)
            .headers(headers)
            .body(body)
            .send()
            .await?;

        let (code, text) = (res.status(), res.text().await?);

        match code {
            StatusCode::OK => {
                let bearer = find_access_token(text)?;
                let mut guard = self.authorisation.write().await;
                *guard = Some(bearer)
            }
            StatusCode::UNAUTHORIZED => {
                bail!(
                    "Received 401 error while authorising with osu! API, \
                    make sure your environment variables are set correctly"
                )
            }
            _ => bail!("Status code: {code}, response: {text:?}"),
        }

        Ok(())
    }

    pub async fn exchange_code_for_bearer(&self, code: &str) -> Result<AuthResponse> {
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        let body = format!(
            "client_id={}&client_secret={}&code={}&grant_type=authorization_code",
            self.config.client_id, self.config.client_secret, code
        );
        let res = self
            .client
            .post(OSU_TOKEN_GRANT_URL)
            .headers(headers)
            .body(body)
            .send()
            .await?;
        let text = res.text().await?;

        let deserialized = serde_json::from_str(&text)?;
        Ok(deserialized)
    }

    async fn request_with_auth(&self, builder: RequestBuilder) -> Result<Response> {
        let guard = self.authorisation.read().await;
        debug!("{builder:?}");
        match guard.as_ref() {
            Some(bearer) => {
                let mut res = builder
                    .try_clone()
                    .ok_or_else(|| anyhow!("Unable to clone builder"))?
                    .header(AUTHORIZATION, bearer.trim())
                    .send()
                    .await?;

                if res.status() == StatusCode::UNAUTHORIZED {
                    warn!("401 from osu! API, reauthorising");
                    self.reauthorise().await?;

                    let bearer = guard
                        .as_ref()
                        .expect("Bearer token should always be `Some` at this point");
                    res = builder.header(AUTHORIZATION, bearer.trim()).send().await?;
                }

                Ok(res)
            }
            None => {
                warn!("No bearer token, reauthorising");
                drop(guard);
                self.reauthorise().await?;
                let res = Box::pin(self.request_with_auth(builder)).await?;
                Ok(res)
            }
        }
    }

    async fn notify_observers(&self, scores: Vec<Score>) {
        for item in self.score_observers.read().await.iter() {
            item.update(scores.iter().collect::<Vec<&_>>()).await
        }
    }

    pub async fn attach_observer(&self, observer: Observers) {
        self.score_observers.write().await.push(observer);
    }

    pub async fn fetch_beatmaps(&self, ids: SmallVec<[i32; 8]>) -> Result<BeatmapsetVec> {
        stream::iter(ids.into_iter())
            .map(|id| self.fetch_beatmap(id))
            .buffer_unordered(MAX_CONCURRENT_REQUESTS)
            .try_collect()
            .await
    }

    async fn fetch_beatmap(&self, id: i32) -> Result<Beatmapset> {
        let url = format!("{}/beatmapsets/{}", OSU_BASE_URL, id);
        let res = self.request_with_auth(self.client.get(&url)).await?;

        let text = res.text().await?;
        Ok(serde_json::from_str::<Beatmapset>(&text)?)
    }

    pub async fn fetch_all_qualified_maps(&self) -> Result<Vec<i32>> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        // TODO maybe size hinting based off of average
        let mut ids: Vec<i32> = Vec::new();
        let mut cursor_string: Option<String> = Some("".to_string());

        loop {
            debug!(?cursor_string, "Running loop");
            match cursor_string {
                Some(cursor) => {
                    let res = self
                        .request_with_auth(
                            self.client
                                .get(format!(
                                    "{}/beatmapsets/search?nsfw=true&s=qualified&cursor_string={}",
                                    OSU_BASE_URL, cursor,
                                ))
                                .headers(headers.clone()),
                        )
                        .await?;

                    if !res.status().is_success() {
                        return Err(anyhow!("Non-success status code: {}", res.status()));
                    }

                    let text = res.text().await?;
                    let mut deserialized: SearchResponse = serde_json::from_str(&text)?;

                    cursor_string = deserialized.cursor_string;
                    debug!("Updated cursor sting, {:?}", cursor_string);
                    ids.append(&mut deserialized.beatmapset_ids);
                }
                None => break,
            }
        }

        Ok(ids)
    }

    pub async fn get_me(&self, access: &str, refresh: &str) -> Result<OsuUser> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(
            AUTHORIZATION,
            format!("Bearer {}", access).parse()?,
        );

        let res = self
            .client
            .get(format!("{}/me", OSU_BASE_URL))
            .headers(headers)
            .send()
            .await?;

        if res.status() == StatusCode::UNAUTHORIZED {
            warn!("reauthorising user with refresh token");

            let mut headers = HeaderMap::new();
            headers.insert(
                CONTENT_TYPE,
                HeaderValue::from_static("application/x-www-form-urlencoded"),
            );
            headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

            let body = format!(
                "client_id={}&client_secret={}&grant_type=refresh_token&refresh_token={}",
                self.config.client_id, self.config.client_secret, refresh
            );

            self.client
                .post(OSU_TOKEN_GRANT_URL)
                .headers(headers)
                .body(body)
                .send()
                .await?;

            return Ok(Box::pin(self.get_me(access, refresh)).await?);
        }
        let text = res.text().await?;
        let deserialized = serde_json::from_str::<OsuUser>(&text)?;

        Ok(deserialized)
    }

    pub fn start_score_stream(&'static self) {
        task::spawn(async move {
            let mut cursor = String::new();
            loop {
                let result = async {
                    let res = self
                        .request_with_auth(self.client.get(format!(
                            "{}/{}?cursor_string={}",
                            OSU_BASE_URL, "scores", cursor
                        )))
                        .await?;

                    let text = res.text().await?;
                    let deserialised: ScoresResponse = serde_json::from_str(&text)?;

                    info!("{:#?}", deserialised.cursor_string);
                    info!("{} Scores", deserialised.scores.len());
                    self.notify_observers(deserialised.scores).await;
                    cursor = deserialised.cursor_string;

                    Ok::<_, anyhow::Error>(())
                }
                    .await;

                if let Err(e) = result {
                    error!("Score stream error: {e}");
                }

                sleep(OSU_SCORE_UPDATE_INTERVAL).await;
            }
        });
    }
}

fn find_access_token(json: String) -> Result<String> {
    let start_idx = &json
        .find(ACCESS_TOKEN_KEY)
        .ok_or_else(|| anyhow!("Missing access token"))?;
    let content = start_idx + ACCESS_TOKEN_KEY.len();
    let end_idx = &json[content..]
        .find(r#""}"#)
        .ok_or_else(|| anyhow!("Missing access token"))?;

    let bearer = format!("Bearer {}", &json[content..content + end_idx].trim());
    Ok(bearer)
}

#[enum_dispatch]
pub trait ScoreObserver {
    #[allow(async_fn_in_trait)]
    async fn update(&self, scores: Vec<&Score>);
}

#[enum_dispatch(ScoreObserver)]
pub enum Observers {
    TopPlayObserver,
}
pub struct TopPlayObserver;
impl ScoreObserver for TopPlayObserver {
    async fn update(&self, scores: Vec<&Score>) {
        debug!(
            observer = "TopPlayObserver",
            "{:?}",
            scores.iter().map(|s| s.id).collect::<Vec<_>>()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotenvy::dotenv;
    use std::env;

    #[tokio::test]
    async fn test_anything_and_everything() -> Result<()> {
        dotenv().ok();
        tracing_subscriber::fmt::init();

        let client_id = env::var("OSU_API_CLIENT_ID")?;
        let client_secret = env::var("OSU_API_SECRET")?;
        let reqwest_client = Client::new();

        let osu = Osu::new(client_id.parse()?, &client_secret, reqwest_client);
        let osu = Box::leak(Box::new(osu));

        osu.attach_observer(TopPlayObserver.into()).await;
        osu.start_score_stream();

        /*
        let foo = b"foo";

        osu.notify_observers(&foo[0..2]).await;
        osu.notify_observers(&foo[0..1]).await;

         */
        Ok(())
    }
}
