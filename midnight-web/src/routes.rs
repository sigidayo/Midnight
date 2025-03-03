use crate::server::INTERMEDIARY;
use anyhow::Result;
use axum::extract::Query;
use axum::extract::rejection::QueryRejection;
use axum::http::StatusCode;
use axum::response::Html;
use midnight_model::web::Params;

pub async fn osu_auth_callback(
    query: Result<Query<Params>, QueryRejection>,
) -> Result<(StatusCode, Html<String>), StatusCode> {
    let Ok(query) = query else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };

    if let Some(sender) = INTERMEDIARY.remove(&query.0.state) {
        let _ = sender.1.send(query.0.code);
    }

    Ok((
        StatusCode::default(),
        Html::from("You can now close this page.".to_string()),
    ))
}
