use crate::AppState;
use axum::Router;

pub(crate) mod bulletin;
pub(crate) mod gallery;
pub(crate) mod games;
pub(crate) mod home;
pub(crate) mod legal;
pub(crate) mod listen;
pub(crate) mod live;
pub(crate) mod paper;
pub(crate) mod profiles;
pub(crate) mod shared;
pub(crate) mod stream;

#[cfg(test)]
mod stream_test;

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .merge(home::router())
        .merge(listen::router())
        .merge(live::router())
        .merge(gallery::router())
        .merge(bulletin::router())
        .merge(games::router())
        .merge(paper::router())
        .merge(profiles::router())
        .merge(legal::router())
        .merge(stream::router())
}
