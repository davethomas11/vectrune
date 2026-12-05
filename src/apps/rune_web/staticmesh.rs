//! Same-origin implementation of StaticMesh v1 HTTP signaling and recovery.

use axum::{
    extract::{rejection::JsonRejection, DefaultBodyLimit, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{hash_map::Entry, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

pub(super) const BASE_PATH: &str = "/_staticmesh";
const SESSION_TTL: Duration = Duration::from_secs(300);
const MAX_SESSIONS: usize = 1_000;
const MAX_BODY: usize = 128 * 1024;
const MAX_GENERATION: u64 = (1 << 53) - 2;

type Sessions = Arc<Mutex<HashMap<String, Session>>>;

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum DescriptionType {
    Offer,
    Answer,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct Description {
    #[serde(rename = "type")]
    kind: DescriptionType,
    sdp: String,
}

impl Description {
    fn is_valid(&self, kind: DescriptionType) -> bool {
        self.kind == kind && !self.sdp.trim().is_empty()
    }
}

#[derive(Deserialize)]
struct Signal {
    version: u8,
    offer: Option<Description>,
    answer: Option<Description>,
}

struct Session {
    offer: Description,
    answer: Option<Description>,
    expires: Instant,
    recovery: Recovery,
}

#[derive(Default, Serialize)]
struct Recovery {
    generation: u64,
    request: Option<String>,
    id: Option<String>,
    offer: Option<Description>,
    answer: Option<Description>,
    #[serde(skip)]
    last_request: Option<String>,
}

#[derive(Deserialize)]
struct RecoverySignal {
    version: u8,
    generation: u64,
    id: String,
    #[serde(flatten)]
    action: RecoveryAction,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum RecoveryAction {
    Request,
    Offer { offer: Description },
    Answer { answer: Description },
}

pub(super) fn router() -> Router {
    Router::new()
        .route("/sessions/{token}", get(read::<false>).put(write::<false>))
        .route(
            "/sessions/{token}/answer",
            get(read::<true>).put(write::<true>),
        )
        .route(
            "/sessions/{token}/recovery",
            get(read_recovery).put(write_recovery),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(Sessions::default())
}

fn response(body: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], body).into_response()
}

fn failure(status: StatusCode, message: &'static str) -> Response {
    response((status, Json(json!({ "error": message }))))
}

fn missing() -> Response {
    failure(StatusCode::NOT_FOUND, "Session not found or expired")
}

fn signal_body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    match body {
        Ok(Json(body)) => Ok(body),
        Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            Err(failure(StatusCode::PAYLOAD_TOO_LARGE, "Request too large"))
        }
        Err(_) => Err(failure(
            StatusCode::BAD_REQUEST,
            "Invalid signaling request",
        )),
    }
}

fn stored() -> Response {
    response((StatusCode::CREATED, Json(json!({ "version": 1 }))))
}

fn valid_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

async fn read<const ANSWER: bool>(
    State(sessions): State<Sessions>,
    Path(token): Path<String>,
) -> Response {
    if !valid_token(&token) {
        return missing();
    }
    let sessions = sessions.lock().await;
    let Some(session) = sessions
        .get(&token)
        .filter(|session| session.expires > Instant::now())
    else {
        return missing();
    };
    if ANSWER {
        match &session.answer {
            Some(answer) => response(Json(json!({ "version": 1, "answer": answer }))),
            None => response(StatusCode::NO_CONTENT),
        }
    } else {
        response(Json(json!({ "version": 1, "offer": session.offer })))
    }
}

async fn write<const ANSWER: bool>(
    State(sessions): State<Sessions>,
    Path(token): Path<String>,
    body: Result<Json<Signal>, JsonRejection>,
) -> Response {
    if !valid_token(&token) {
        return missing();
    }
    let signal = match signal_body(body) {
        Ok(signal) => signal,
        Err(error) => return error,
    };
    let (description, expected) = if ANSWER {
        (signal.answer, DescriptionType::Answer)
    } else {
        (signal.offer, DescriptionType::Offer)
    };
    let Some(description) =
        description.filter(|description| signal.version == 1 && description.is_valid(expected))
    else {
        return failure(
            StatusCode::BAD_REQUEST,
            "Invalid description or protocol version",
        );
    };

    let mut sessions = sessions.lock().await;
    let now = Instant::now();
    if ANSWER {
        let Some(session) = sessions
            .get_mut(&token)
            .filter(|session| session.expires > now)
        else {
            return missing();
        };
        if session.answer.is_some() {
            return failure(StatusCode::CONFLICT, "Session already answered");
        }
        session.answer = Some(description);
    } else {
        sessions.retain(|_, session| session.expires > now);
        let at_capacity = sessions.len() >= MAX_SESSIONS;
        match sessions.entry(token) {
            Entry::Occupied(_) => return failure(StatusCode::CONFLICT, "Session already exists"),
            Entry::Vacant(_) if at_capacity => {
                return failure(StatusCode::SERVICE_UNAVAILABLE, "Session capacity reached");
            }
            Entry::Vacant(entry) => {
                entry.insert(Session {
                    offer: description,
                    answer: None,
                    expires: now + SESSION_TTL,
                    recovery: Recovery::default(),
                });
            }
        }
    }
    stored()
}

async fn read_recovery(State(sessions): State<Sessions>, Path(token): Path<String>) -> Response {
    let mut sessions = sessions.lock().await;
    let now = Instant::now();
    let Some(session) = sessions
        .get_mut(&token)
        .filter(|session| session.expires > now)
    else {
        return missing();
    };
    if session.answer.is_none() {
        return failure(StatusCode::CONFLICT, "Session is not answered");
    }
    session.expires = now + SESSION_TTL;
    #[derive(Serialize)]
    struct RecoveryState<'a> {
        version: u8,
        #[serde(flatten)]
        recovery: &'a Recovery,
    }
    response(Json(RecoveryState {
        version: 1,
        recovery: &session.recovery,
    }))
}

async fn write_recovery(
    State(sessions): State<Sessions>,
    Path(token): Path<String>,
    body: Result<Json<RecoverySignal>, JsonRejection>,
) -> Response {
    if !valid_token(&token) {
        return missing();
    }
    let RecoverySignal {
        version,
        generation,
        id,
        action,
    } = match signal_body(body) {
        Ok(signal) => signal,
        Err(error) => return error,
    };
    let valid = match &action {
        RecoveryAction::Request => true,
        RecoveryAction::Offer { offer } => offer.is_valid(DescriptionType::Offer),
        RecoveryAction::Answer { answer } => answer.is_valid(DescriptionType::Answer),
    };
    if version != 1 || generation > MAX_GENERATION || !valid_token(&id) || !valid {
        return failure(StatusCode::BAD_REQUEST, "Invalid recovery request");
    }

    let mut sessions = sessions.lock().await;
    let Some(session) = sessions
        .get_mut(&token)
        .filter(|session| session.expires > Instant::now())
    else {
        return missing();
    };
    if session.answer.is_none() {
        return failure(StatusCode::CONFLICT, "Session is not answered");
    }

    let recovery = &mut session.recovery;
    let current = generation == recovery.generation && recovery.id.as_ref() == Some(&id);
    match action {
        RecoveryAction::Request => {
            if generation == recovery.generation && recovery.last_request.as_ref() != Some(&id) {
                recovery.request = Some(id.clone());
                recovery.last_request = Some(id);
            }
        }
        RecoveryAction::Offer { offer } => {
            if current && recovery.offer.as_ref() == Some(&offer) {
                return stored();
            }
            if generation != recovery.generation + 1 {
                return failure(StatusCode::CONFLICT, "Stale recovery offer");
            }
            recovery.generation = generation;
            recovery.id = Some(id);
            recovery.offer = Some(offer);
            recovery.answer = None;
            recovery.request = None;
        }
        RecoveryAction::Answer { answer } => {
            if !current {
                return failure(StatusCode::CONFLICT, "Stale recovery answer");
            }
            if recovery
                .answer
                .as_ref()
                .is_some_and(|existing| existing != &answer)
            {
                return failure(StatusCode::CONFLICT, "Recovery already answered");
            }
            recovery.answer = Some(answer);
        }
    }
    stored()
}
