//! Comprehensive REST authentication, RBAC/scope authorization, and rate limiting.
use crate::rune_ast::{RuneDocument, Section, Value};
use axum::{
    body::Body,
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD as BASE64URL};
use base64::Engine;
use chrono::Utc;
use jsonwebtoken::{jwk::JwkSet, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AuthContext {
    pub authenticated: bool,
    pub scheme: String,
    #[serde(rename = "type")]
    pub auth_type: String,
    pub sub: String,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
    pub claims: JsonValue,
}

impl AuthContext {
    #[allow(dead_code)]
    pub fn anonymous() -> Self {
        Self {
            authenticated: false,
            scheme: String::new(),
            auth_type: String::new(),
            sub: String::new(),
            roles: Vec::new(),
            scopes: Vec::new(),
            claims: json!({}),
        }
    }

    pub fn to_json(&self) -> JsonValue {
        json!({
            "authenticated": self.authenticated,
            "scheme": self.scheme,
            "type": self.auth_type,
            "sub": self.sub,
            "roles": self.roles,
            "scopes": self.scopes,
            "claims": self.claims,
        })
    }
}

#[derive(Clone, Debug)]
pub struct UserRecord {
    pub username: String,
    pub password: String,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct KeyRecord {
    pub secret_value: String,
    pub subject: String,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CachedJwks {
    fetched_at: Instant,
    jwks: JwkSet,
}

#[derive(Clone)]
pub enum AuthSchemeKind {
    Jwt {
        algorithm: Algorithm,
        secret: String,
        public_key: Option<String>,
        private_key: Option<String>,
        jwks_url: Option<String>,
        jwks_cache: Arc<RwLock<Option<CachedJwks>>>,
        issuer: Option<String>,
        audience: Option<String>,
        subject: Option<String>,
        leeway: u64,
        token_endpoint: Option<String>,
        token_expiry: i64,
        users: Vec<UserRecord>,
        legacy_raw_token: bool,
    },
    OAuth2 {
        introspection_url: Option<String>,
        client_id: Option<String>,
        client_secret: Option<String>,
        jwks_url: Option<String>,
        jwks_cache: Arc<RwLock<Option<CachedJwks>>>,
        secret: Option<String>,
        issuer: Option<String>,
        audience: Option<String>,
        tokens: Vec<KeyRecord>,
    },
    ApiKey {
        location: String, // "header" | "query"
        param_name: String,
        keys: Vec<KeyRecord>,
    },
    Basic {
        realm: String,
        users: Vec<UserRecord>,
    },
    Bearer {
        tokens: Vec<KeyRecord>,
    },
    Hmac {
        secret: String,
        header: String,
        subject: String,
        roles: Vec<String>,
        scopes: Vec<String>,
    },
    Cookie {
        name: String,
        secret: Option<String>,
        tokens: Vec<KeyRecord>,
    },
}

#[derive(Clone)]
pub struct AuthScheme {
    pub name: String,
    #[allow(dead_code)]
    pub type_name: String,
    pub kind: AuthSchemeKind,
}

#[derive(Clone, Debug)]
pub struct RateLimitConfig {
    pub requests: u64,
    pub window_secs: u64,
    pub key: String, // "ip" | "auth" | "global" | "header:<Name>"
}

#[derive(Clone)]
struct RateBucket {
    window_start: Instant,
    count: u64,
}

#[derive(Clone)]
pub struct RateLimiter {
    pub config: RateLimitConfig,
    buckets: Arc<Mutex<HashMap<String, RateBucket>>>,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn check(&self, key: &str) -> (bool, u64, u64, u64) {
        let now = Instant::now();
        let window = Duration::from_secs(self.config.window_secs.max(1));
        let mut map = self.buckets.lock().unwrap();
        if map.len() > 4096 {
            map.retain(|_, b| now.duration_since(b.window_start) < window);
        }
        let entry = map.entry(key.to_string()).or_insert(RateBucket {
            window_start: now,
            count: 0,
        });
        let elapsed = now.duration_since(entry.window_start);
        if elapsed >= window {
            entry.window_start = now;
            entry.count = 0;
        }
        let remaining_secs = window
            .saturating_sub(now.duration_since(entry.window_start))
            .as_secs()
            .max(1);
        if entry.count >= self.config.requests {
            return (false, self.config.requests, 0, remaining_secs);
        }
        entry.count += 1;
        let rem = self.config.requests.saturating_sub(entry.count);
        (true, self.config.requests, rem, remaining_secs)
    }
}

#[derive(Clone)]
pub struct RouteAuthPolicy {
    pub schemes: Vec<AuthScheme>,
    pub required_roles: Vec<String>,
    pub required_scopes: Vec<String>,
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex_encode(&digest)
}

pub fn hmac_sha256_hex(secret: &[u8], message: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if secret.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(secret);
        key_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key_block[..secret.len()].copy_from_slice(secret);
    }
    let mut o_key_pad = [0x5cu8; BLOCK_SIZE];
    let mut i_key_pad = [0x36u8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        o_key_pad[i] ^= key_block[i];
        i_key_pad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(i_key_pad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    let final_hash = outer.finalize();
    hex_encode(&final_hash)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[allow(dead_code)]
pub fn sign_cookie_payload(payload: &JsonValue, secret: &str) -> String {
    let encoded = BASE64URL.encode(payload.to_string().as_bytes());
    let sig = hmac_sha256_hex(secret.as_bytes(), encoded.as_bytes());
    format!("{encoded}.{sig}")
}

fn verify_password(input: &str, expected: &str) -> bool {
    if let Some(expected_hex) = expected.strip_prefix("sha256:") {
        let actual = sha256_hex(input.as_bytes());
        constant_time_eq(
            actual.as_bytes(),
            expected_hex.trim().to_ascii_lowercase().as_bytes(),
        )
    } else {
        constant_time_eq(input.as_bytes(), expected.as_bytes())
    }
}

fn value_to_json(val: &Value) -> JsonValue {
    match val {
        Value::String(s) => {
            serde_json::from_str(s).unwrap_or_else(|_| JsonValue::String(s.clone()))
        }
        _ => val.to_json(),
    }
}

pub fn string_list(val: Option<&Value>) -> Vec<String> {
    let Some(val) = val else {
        return Vec::new();
    };
    let j = value_to_json(val);
    match j {
        JsonValue::Array(items) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        JsonValue::String(s) => s
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(|p| p.trim().trim_matches('"').trim_matches('\''))
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn json_u64(val: Option<&JsonValue>) -> Option<u64> {
    let v = val?;
    v.as_u64()
        .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))
        .or_else(|| {
            v.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f as u64)
        })
}

fn json_string_list(val: Option<&JsonValue>) -> Vec<String> {
    match val {
        Some(JsonValue::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        Some(JsonValue::String(s)) => s
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_algorithm(raw: &str) -> Algorithm {
    match raw.trim().to_ascii_uppercase().as_str() {
        "HS384" => Algorithm::HS384,
        "HS512" => Algorithm::HS512,
        "RS256" => Algorithm::RS256,
        "ES256" => Algorithm::ES256,
        _ => Algorithm::HS256,
    }
}

fn parse_users(section: &Section) -> (Vec<UserRecord>, bool) {
    let mut users = Vec::new();
    let mut legacy = false;
    if let Some(series) = section.series.get("users") {
        for item in series {
            let j = value_to_json(item);
            if let Some(obj) = j.as_object() {
                let username = obj
                    .get("username")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string();
                let password = obj
                    .get("password")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string();
                if !username.is_empty() {
                    users.push(UserRecord {
                        username,
                        password,
                        roles: json_string_list(obj.get("roles")),
                        scopes: json_string_list(obj.get("scopes")),
                    });
                }
            }
        }
    }
    if let Some(Value::Map(map)) = section.kv.get("token_credentials") {
        let username = map
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let password = map
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !username.is_empty() {
            if users.is_empty() {
                legacy = true;
            }
            users.push(UserRecord {
                username,
                password,
                roles: string_list(map.get("roles")),
                scopes: string_list(map.get("scopes")),
            });
        }
    }
    if users.is_empty() {
        if let (Some(u), Some(p)) = (
            section.kv.get("username").and_then(Value::as_str),
            section.kv.get("password").and_then(Value::as_str),
        ) {
            users.push(UserRecord {
                username: u.to_string(),
                password: p.to_string(),
                roles: string_list(section.kv.get("roles")),
                scopes: string_list(section.kv.get("scopes")),
            });
        }
    }
    (users, legacy)
}

fn parse_key_records(
    section: &Section,
    series_key: &str,
    single_kv: &str,
    value_field: &str,
    subject_field: &str,
) -> Vec<KeyRecord> {
    let mut records = Vec::new();
    if let Some(series) = section.series.get(series_key) {
        for (idx, item) in series.iter().enumerate() {
            let j = value_to_json(item);
            if let Some(s) = j.as_str() {
                if !s.is_empty() {
                    records.push(KeyRecord {
                        secret_value: s.to_string(),
                        subject: format!("client_{}", idx + 1),
                        roles: Vec::new(),
                        scopes: Vec::new(),
                    });
                }
            } else if let Some(obj) = j.as_object() {
                let secret_value = obj
                    .get(value_field)
                    .or_else(|| obj.get("key"))
                    .or_else(|| obj.get("token"))
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string();
                if !secret_value.is_empty() {
                    let subject = obj
                        .get(subject_field)
                        .or_else(|| obj.get("subject"))
                        .or_else(|| obj.get("sub"))
                        .or_else(|| obj.get("client"))
                        .or_else(|| obj.get("name"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("client")
                        .to_string();
                    records.push(KeyRecord {
                        secret_value,
                        subject,
                        roles: json_string_list(obj.get("roles")),
                        scopes: json_string_list(obj.get("scopes")),
                    });
                }
            }
        }
    }
    if let Some(val) = section.kv.get(single_kv).and_then(Value::as_str) {
        if !val.is_empty() {
            records.push(KeyRecord {
                secret_value: val.to_string(),
                subject: section
                    .kv
                    .get("client")
                    .or_else(|| section.kv.get("subject"))
                    .and_then(Value::as_str)
                    .unwrap_or("api-client")
                    .to_string(),
                roles: string_list(section.kv.get("roles")),
                scopes: string_list(section.kv.get("scopes")),
            });
        }
    }
    records
}

pub fn parse_rate_limit(val: Option<&Value>) -> Option<RateLimitConfig> {
    let val = val?;
    if matches!(val, Value::Bool(false)) {
        return None;
    }
    if let Some(s) = val.as_str() {
        if s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("false") {
            return None;
        }
    }
    let j = value_to_json(val);
    let obj = j.as_object()?;
    let requests = json_u64(obj.get("requests")).unwrap_or(60).max(1);
    let window_secs = json_u64(obj.get("window").or_else(|| obj.get("window_secs")))
        .unwrap_or(60)
        .max(1);
    let key = obj
        .get("key")
        .and_then(JsonValue::as_str)
        .unwrap_or("ip")
        .to_string();
    Some(RateLimitConfig {
        requests,
        window_secs,
        key,
    })
}

pub fn extract_auth_schemes(doc: &RuneDocument) -> HashMap<String, AuthScheme> {
    let mut map = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Authentication") {
            continue;
        }
        let Some(name) = section.path.get(1).cloned() else {
            continue;
        };
        let type_name = section
            .kv
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("jwt")
            .trim()
            .to_ascii_lowercase();

        let kind = match type_name.as_str() {
            "api_key" | "apikey" => {
                let location = section
                    .kv
                    .get("in")
                    .and_then(Value::as_str)
                    .unwrap_or("header")
                    .trim()
                    .to_ascii_lowercase();
                let default_param = if location == "query" {
                    "api_key"
                } else {
                    "X-API-Key"
                };
                let param_name = section
                    .kv
                    .get("header")
                    .or_else(|| section.kv.get("query"))
                    .or_else(|| section.kv.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(default_param)
                    .to_string();
                let keys = parse_key_records(section, "keys", "key", "key", "client");
                AuthSchemeKind::ApiKey {
                    location,
                    param_name,
                    keys,
                }
            }
            "basic" => {
                let realm = section
                    .kv
                    .get("realm")
                    .and_then(Value::as_str)
                    .unwrap_or("Vectrune API")
                    .to_string();
                let (users, _) = parse_users(section);
                AuthSchemeKind::Basic { realm, users }
            }
            "bearer" => {
                let tokens = parse_key_records(section, "tokens", "token", "token", "subject");
                AuthSchemeKind::Bearer { tokens }
            }
            "hmac" => {
                let secret = section
                    .kv
                    .get("secret")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let header = section
                    .kv
                    .get("header")
                    .and_then(Value::as_str)
                    .unwrap_or("X-Signature-256")
                    .to_string();
                let subject = section
                    .kv
                    .get("subject")
                    .and_then(Value::as_str)
                    .unwrap_or("webhook")
                    .to_string();
                AuthSchemeKind::Hmac {
                    secret,
                    header,
                    subject,
                    roles: string_list(section.kv.get("roles")),
                    scopes: string_list(section.kv.get("scopes")),
                }
            }
            "cookie" => {
                let name = section
                    .kv
                    .get("name")
                    .or_else(|| section.kv.get("cookie"))
                    .and_then(Value::as_str)
                    .unwrap_or("session")
                    .to_string();
                let secret = section
                    .kv
                    .get("secret")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let tokens = parse_key_records(section, "tokens", "token", "token", "subject");
                AuthSchemeKind::Cookie {
                    name,
                    secret,
                    tokens,
                }
            }
            "oauth2" => AuthSchemeKind::OAuth2 {
                introspection_url: section
                    .kv
                    .get("introspection_url")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                client_id: section
                    .kv
                    .get("client_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                client_secret: section
                    .kv
                    .get("client_secret")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                jwks_url: section
                    .kv
                    .get("jwks_url")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                jwks_cache: Arc::new(RwLock::new(None)),
                secret: section
                    .kv
                    .get("secret")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                issuer: section
                    .kv
                    .get("issuer")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                audience: section
                    .kv
                    .get("audience")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                tokens: parse_key_records(section, "tokens", "token", "token", "subject"),
            },
            _ => {
                let alg_str = section
                    .kv
                    .get("algorithm")
                    .or_else(|| section.kv.get("token_signing_algorithm"))
                    .and_then(Value::as_str)
                    .unwrap_or("HS256");
                let (users, legacy_raw_token) = parse_users(section);
                AuthSchemeKind::Jwt {
                    algorithm: parse_algorithm(alg_str),
                    secret: section
                        .kv
                        .get("secret")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    public_key: section
                        .kv
                        .get("public_key")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    private_key: section
                        .kv
                        .get("private_key")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    jwks_url: section
                        .kv
                        .get("jwks_url")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    jwks_cache: Arc::new(RwLock::new(None)),
                    issuer: section
                        .kv
                        .get("issuer")
                        .or_else(|| section.kv.get("token_issuer"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    audience: section
                        .kv
                        .get("audience")
                        .or_else(|| section.kv.get("token_audience"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    subject: section
                        .kv
                        .get("subject")
                        .or_else(|| section.kv.get("token_subject"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    leeway: section
                        .kv
                        .get("leeway")
                        .and_then(Value::as_i64)
                        .unwrap_or(60)
                        .max(0) as u64,
                    token_endpoint: section
                        .kv
                        .get("token_endpoint")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    token_expiry: section
                        .kv
                        .get("token_expiry")
                        .and_then(Value::as_i64)
                        .unwrap_or(3600)
                        .max(1),
                    users,
                    legacy_raw_token,
                }
            }
        };

        map.insert(
            name.clone(),
            AuthScheme {
                name,
                type_name,
                kind,
            },
        );
    }
    map
}

pub fn resolve_route_auth_names(section: &Section, default_auth: Option<&[String]>) -> Vec<String> {
    if let Some(val) = section.kv.get("auth") {
        if matches!(val, Value::Bool(false)) {
            return Vec::new();
        }
        if let Some(s) = val.as_str() {
            let trimmed = s.trim();
            if trimmed.eq_ignore_ascii_case("none")
                || trimmed.eq_ignore_ascii_case("false")
                || trimmed.is_empty()
            {
                return Vec::new();
            }
            if trimmed.starts_with('[') {
                return string_list(Some(val));
            }
            return vec![trimmed.to_string()];
        }
        return string_list(Some(val));
    }
    default_auth.map(|d| d.to_vec()).unwrap_or_default()
}

pub fn resolve_route_policy(
    section: &Section,
    schemes: &HashMap<String, AuthScheme>,
    default_auth: Option<&[String]>,
) -> Option<RouteAuthPolicy> {
    let names = resolve_route_auth_names(section, default_auth);
    let resolved: Vec<AuthScheme> = names
        .iter()
        .filter_map(|n| schemes.get(n).cloned())
        .collect();
    if resolved.is_empty() {
        return None;
    }
    Some(RouteAuthPolicy {
        schemes: resolved,
        required_roles: string_list(section.kv.get("roles")),
        required_scopes: string_list(section.kv.get("scopes")),
    })
}

fn parse_query_param(query: Option<&str>, key: &str) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn parse_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

async fn fetch_jwks(url: &str, cache: &Arc<RwLock<Option<CachedJwks>>>) -> Option<JwkSet> {
    if let Ok(guard) = cache.read() {
        if let Some(ref cached) = *guard {
            if cached.fetched_at.elapsed() < Duration::from_secs(300) {
                return Some(cached.jwks.clone());
            }
        }
    }
    let resp = reqwest::Client::new()
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    let jwks: JwkSet = resp.json().await.ok()?;
    if let Ok(mut guard) = cache.write() {
        *guard = Some(CachedJwks {
            fetched_at: Instant::now(),
            jwks: jwks.clone(),
        });
    }
    Some(jwks)
}

async fn verify_jwt_token(
    token: &str,
    algorithm: Algorithm,
    secret: &str,
    public_key: Option<&str>,
    jwks_url: Option<&str>,
    jwks_cache: &Arc<RwLock<Option<CachedJwks>>>,
    issuer: Option<&str>,
    audience: Option<&str>,
    leeway: u64,
) -> Option<JsonValue> {
    let mut validation = Validation::new(algorithm);
    validation.leeway = leeway;
    if let Some(iss) = issuer {
        validation.set_issuer(&[iss]);
    }
    if let Some(aud) = audience {
        validation.set_audience(&[aud]);
    } else {
        validation.validate_aud = false;
    }

    let key = if let Some(url) = jwks_url {
        let header = jsonwebtoken::decode_header(token).ok()?;
        let jwks = fetch_jwks(url, jwks_cache).await?;
        let jwk = if let Some(kid) = header.kid.as_deref() {
            jwks.find(kid)?
        } else {
            jwks.keys.first()?
        };
        if let Some(alg) = header.alg.into() {
            validation = Validation::new(alg);
            validation.leeway = leeway;
            if let Some(iss) = issuer {
                validation.set_issuer(&[iss]);
            }
            if let Some(aud) = audience {
                validation.set_audience(&[aud]);
            } else {
                validation.validate_aud = false;
            }
        }
        DecodingKey::from_jwk(jwk).ok()?
    } else if matches!(algorithm, Algorithm::RS256) {
        let pem = public_key?;
        DecodingKey::from_rsa_pem(pem.as_bytes()).ok()?
    } else if matches!(algorithm, Algorithm::ES256) {
        let pem = public_key?;
        DecodingKey::from_ec_pem(pem.as_bytes()).ok()?
    } else {
        DecodingKey::from_secret(secret.as_bytes()).ok()?
    };

    jsonwebtoken::decode::<JsonValue>(token, &key, &validation)
        .ok()
        .map(|data| data.claims)
}

fn claims_to_auth_context(scheme_name: &str, auth_type: &str, claims: JsonValue) -> AuthContext {
    let sub = claims
        .get("sub")
        .or_else(|| claims.get("username"))
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    let mut roles = json_string_list(claims.get("roles"));
    if roles.is_empty() {
        roles = json_string_list(claims.get("role"));
    }
    let mut scopes = json_string_list(claims.get("scopes"));
    if scopes.is_empty() {
        scopes = json_string_list(claims.get("scope"));
    }
    AuthContext {
        authenticated: true,
        scheme: scheme_name.to_string(),
        auth_type: auth_type.to_string(),
        sub,
        roles,
        scopes,
        claims,
    }
}

async fn try_authenticate(
    scheme: &AuthScheme,
    headers: &HeaderMap,
    query: Option<&str>,
    raw_body: Option<&[u8]>,
) -> Option<AuthContext> {
    match &scheme.kind {
        AuthSchemeKind::Jwt {
            algorithm,
            secret,
            public_key,
            jwks_url,
            jwks_cache,
            issuer,
            audience,
            leeway,
            ..
        } => {
            let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
            let token = auth.strip_prefix("Bearer ")?.trim();
            let claims = verify_jwt_token(
                token,
                *algorithm,
                secret,
                public_key.as_deref(),
                jwks_url.as_deref(),
                jwks_cache,
                issuer.as_deref(),
                audience.as_deref(),
                *leeway,
            )
            .await?;
            Some(claims_to_auth_context(&scheme.name, "jwt", claims))
        }
        AuthSchemeKind::OAuth2 {
            introspection_url,
            client_id,
            client_secret,
            jwks_url,
            jwks_cache,
            secret,
            issuer,
            audience,
            tokens,
        } => {
            let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
            let token = auth.strip_prefix("Bearer ")?.trim();
            // 1. Check local tokens (for dev/test or opaque OAuth2)
            for rec in tokens {
                if constant_time_eq(token.as_bytes(), rec.secret_value.as_bytes()) {
                    return Some(AuthContext {
                        authenticated: true,
                        scheme: scheme.name.clone(),
                        auth_type: "oauth2".to_string(),
                        sub: rec.subject.clone(),
                        roles: rec.roles.clone(),
                        scopes: rec.scopes.clone(),
                        claims: json!({"active": true, "sub": rec.subject}),
                    });
                }
            }
            // 2. RFC 7662 introspection endpoint if configured
            if let Some(url) = introspection_url {
                let mut req = reqwest::Client::new()
                    .post(url)
                    .timeout(Duration::from_secs(5))
                    .form(&[("token", token)]);
                if let (Some(cid), Some(csec)) = (client_id, client_secret) {
                    req = req.basic_auth(cid, Some(csec));
                }
                if let Ok(resp) = req.send().await {
                    if let Ok(body) = resp.json::<JsonValue>().await {
                        if body.get("active").and_then(JsonValue::as_bool) == Some(true) {
                            return Some(claims_to_auth_context(&scheme.name, "oauth2", body));
                        }
                    }
                }
                return None;
            }
            // 3. Fallback to JWKS / JWT verification if configured
            if jwks_url.is_some() || secret.is_some() {
                let claims = verify_jwt_token(
                    token,
                    if jwks_url.is_some() {
                        Algorithm::RS256
                    } else {
                        Algorithm::HS256
                    },
                    secret.as_deref().unwrap_or(""),
                    None,
                    jwks_url.as_deref(),
                    jwks_cache,
                    issuer.as_deref(),
                    audience.as_deref(),
                    60,
                )
                .await?;
                return Some(claims_to_auth_context(&scheme.name, "oauth2", claims));
            }
            None
        }
        AuthSchemeKind::ApiKey {
            location,
            param_name,
            keys,
        } => {
            let provided = if location == "query" {
                parse_query_param(query, param_name)?
            } else {
                headers
                    .get(param_name.as_str())?
                    .to_str()
                    .ok()?
                    .trim()
                    .to_string()
            };
            for rec in keys {
                if constant_time_eq(provided.as_bytes(), rec.secret_value.as_bytes()) {
                    return Some(AuthContext {
                        authenticated: true,
                        scheme: scheme.name.clone(),
                        auth_type: "api_key".to_string(),
                        sub: rec.subject.clone(),
                        roles: rec.roles.clone(),
                        scopes: rec.scopes.clone(),
                        claims: json!({"client": rec.subject}),
                    });
                }
            }
            None
        }
        AuthSchemeKind::Basic { users, .. } => {
            let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
            let encoded = auth.strip_prefix("Basic ")?.trim();
            let decoded = BASE64.decode(encoded).ok()?;
            let decoded_str = std::str::from_utf8(&decoded).ok()?;
            let (user, pass) = decoded_str.split_once(':')?;
            for rec in users {
                if constant_time_eq(user.as_bytes(), rec.username.as_bytes())
                    && verify_password(pass, &rec.password)
                {
                    return Some(AuthContext {
                        authenticated: true,
                        scheme: scheme.name.clone(),
                        auth_type: "basic".to_string(),
                        sub: rec.username.clone(),
                        roles: rec.roles.clone(),
                        scopes: rec.scopes.clone(),
                        claims: json!({"username": rec.username}),
                    });
                }
            }
            None
        }
        AuthSchemeKind::Bearer { tokens } => {
            let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
            let token = auth.strip_prefix("Bearer ")?.trim();
            for rec in tokens {
                if constant_time_eq(token.as_bytes(), rec.secret_value.as_bytes()) {
                    return Some(AuthContext {
                        authenticated: true,
                        scheme: scheme.name.clone(),
                        auth_type: "bearer".to_string(),
                        sub: rec.subject.clone(),
                        roles: rec.roles.clone(),
                        scopes: rec.scopes.clone(),
                        claims: json!({"sub": rec.subject}),
                    });
                }
            }
            None
        }
        AuthSchemeKind::Hmac {
            secret,
            header: sig_header,
            subject,
            roles,
            scopes,
        } => {
            if secret.is_empty() {
                return None;
            }
            let raw_sig = headers.get(sig_header.as_str())?.to_str().ok()?.trim();
            let provided_hex = raw_sig
                .strip_prefix("sha256=")
                .unwrap_or(raw_sig)
                .to_ascii_lowercase();
            let expected = hmac_sha256_hex(secret.as_bytes(), raw_body.unwrap_or(&[]));
            if constant_time_eq(provided_hex.as_bytes(), expected.as_bytes()) {
                return Some(AuthContext {
                    authenticated: true,
                    scheme: scheme.name.clone(),
                    auth_type: "hmac".to_string(),
                    sub: subject.clone(),
                    roles: roles.clone(),
                    scopes: scopes.clone(),
                    claims: json!({"verified": true, "header": sig_header}),
                });
            }
            None
        }
        AuthSchemeKind::Cookie {
            name,
            secret,
            tokens,
        } => {
            let cookie_val = parse_cookie(headers, name)?;
            for rec in tokens {
                if constant_time_eq(cookie_val.as_bytes(), rec.secret_value.as_bytes()) {
                    return Some(AuthContext {
                        authenticated: true,
                        scheme: scheme.name.clone(),
                        auth_type: "cookie".to_string(),
                        sub: rec.subject.clone(),
                        roles: rec.roles.clone(),
                        scopes: rec.scopes.clone(),
                        claims: json!({"sub": rec.subject}),
                    });
                }
            }
            if let Some(sec) = secret {
                let (encoded, sig) = cookie_val.split_once('.')?;
                let expected = hmac_sha256_hex(sec.as_bytes(), encoded.as_bytes());
                if !constant_time_eq(sig.to_ascii_lowercase().as_bytes(), expected.as_bytes()) {
                    return None;
                }
                let raw = BASE64URL.decode(encoded).ok()?;
                let claims: JsonValue = serde_json::from_slice(&raw).ok()?;
                if let Some(exp) = claims.get("exp").and_then(JsonValue::as_i64) {
                    if Utc::now().timestamp() > exp {
                        return None;
                    }
                }
                return Some(claims_to_auth_context(&scheme.name, "cookie", claims));
            }
            None
        }
    }
}

fn www_authenticate_header(schemes: &[AuthScheme]) -> Option<HeaderValue> {
    for s in schemes {
        match &s.kind {
            AuthSchemeKind::Basic { realm, .. } => {
                let safe_realm = realm.replace('"', "'");
                return HeaderValue::from_str(&format!("Basic realm=\"{safe_realm}\"")).ok();
            }
            AuthSchemeKind::Jwt { .. }
            | AuthSchemeKind::Bearer { .. }
            | AuthSchemeKind::OAuth2 { .. } => {
                return HeaderValue::from_str(&format!("Bearer realm=\"{}\"", s.name)).ok();
            }
            _ => {}
        }
    }
    None
}

pub async fn auth_middleware(
    mut req: Request<Body>,
    next: Next,
    policy: RouteAuthPolicy,
) -> Response {
    let needs_body = policy
        .schemes
        .iter()
        .any(|s| matches!(s.kind, AuthSchemeKind::Hmac { .. }));

    let body_bytes = if needs_body {
        let (parts, body) = req.into_parts();
        let bytes = match axum::body::to_bytes(body, 2 * 1024 * 1024).await {
            Ok(b) => b,
            Err(_) => {
                return (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    json!({"error": "payload_too_large", "message": "Request body exceeds 2 MiB HMAC verification limit"}).to_string(),
                )
                    .into_response();
            }
        };
        req = Request::from_parts(parts, Body::from(bytes.clone()));
        Some(bytes)
    } else {
        None
    };

    let query = req.uri().query().map(str::to_string);
    let headers = req.headers().clone();

    let mut matched: Option<AuthContext> = None;
    for scheme in &policy.schemes {
        if let Some(ctx) =
            try_authenticate(scheme, &headers, query.as_deref(), body_bytes.as_deref()).await
        {
            matched = Some(ctx);
            break;
        }
    }

    let Some(auth_ctx) = matched else {
        let mut resp = (
            StatusCode::UNAUTHORIZED,
            [(header::CONTENT_TYPE, "application/json")],
            json!({
                "error": "unauthorized",
                "message": "Authentication required",
            })
            .to_string(),
        )
            .into_response();
        if let Some(hdr) = www_authenticate_header(&policy.schemes) {
            resp.headers_mut().insert(header::WWW_AUTHENTICATE, hdr);
        }
        return resp;
    };

    if !policy.required_roles.is_empty()
        && !policy
            .required_roles
            .iter()
            .any(|req_role| auth_ctx.roles.iter().any(|r| r == req_role))
    {
        return (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, "application/json")],
            json!({
                "error": "forbidden",
                "message": "Insufficient role for this route",
                "required_roles": policy.required_roles,
            })
            .to_string(),
        )
            .into_response();
    }

    if !policy.required_scopes.is_empty()
        && !policy
            .required_scopes
            .iter()
            .all(|req_scope| auth_ctx.scopes.iter().any(|s| s == req_scope))
    {
        return (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, "application/json")],
            json!({
                "error": "forbidden",
                "message": "Missing required OAuth2/API scope",
                "required_scopes": policy.required_scopes,
            })
            .to_string(),
        )
            .into_response();
    }

    req.extensions_mut().insert(auth_ctx);
    next.run(req).await
}

fn rate_limit_key(req: &Request<Body>, key_mode: &str) -> String {
    if key_mode == "global" {
        return "global".to_string();
    }
    if key_mode == "auth" {
        if let Some(auth) = req.extensions().get::<AuthContext>() {
            if auth.authenticated && !auth.sub.is_empty() {
                return format!("auth:{}:{}", auth.scheme, auth.sub);
            }
        }
    }
    if let Some(hdr_name) = key_mode.strip_prefix("header:") {
        if let Some(val) = req
            .headers()
            .get(hdr_name.trim())
            .and_then(|v| v.to_str().ok())
        {
            return format!("hdr:{}:{val}", hdr_name.trim());
        }
    }
    if let Some(xff) = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(first) = xff
            .split(',')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("ip:{first}");
        }
    }
    if let Some(ip) = req.headers().get("x-real-ip").and_then(|v| v.to_str().ok()) {
        return format!("ip:{}", ip.trim());
    }
    "ip:local".to_string()
}

pub async fn rate_limit_middleware(
    req: Request<Body>,
    next: Next,
    limiter: RateLimiter,
) -> Response {
    let key = rate_limit_key(&req, &limiter.config.key);
    let (allowed, limit, remaining, reset_secs) = limiter.check(&key);
    let mut resp = if allowed {
        next.run(req).await
    } else {
        let mut r = (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::CONTENT_TYPE, "application/json")],
            json!({
                "error": "rate_limited",
                "message": "Too many requests",
                "retry_after": reset_secs,
            })
            .to_string(),
        )
            .into_response();
        if let Ok(v) = HeaderValue::from_str(&reset_secs.to_string()) {
            r.headers_mut().insert(header::RETRY_AFTER, v);
        }
        r
    };
    if let Ok(v) = HeaderValue::from_str(&limit.to_string()) {
        resp.headers_mut().insert("X-RateLimit-Limit", v);
    }
    if let Ok(v) = HeaderValue::from_str(&remaining.to_string()) {
        resp.headers_mut().insert("X-RateLimit-Remaining", v);
    }
    if let Ok(v) = HeaderValue::from_str(&reset_secs.to_string()) {
        resp.headers_mut().insert("X-RateLimit-Reset", v);
    }
    resp
}

pub async fn jwt_token_handler(req: Request<Body>, scheme: AuthScheme) -> Response {
    let AuthSchemeKind::Jwt {
        algorithm,
        secret,
        private_key,
        issuer,
        audience,
        subject,
        token_expiry,
        users,
        legacy_raw_token,
        ..
    } = scheme.kind
    else {
        return (StatusCode::NOT_FOUND, "Not a JWT auth scheme").into_response();
    };

    let (parts, body) = req.into_parts();
    let headers = parts.headers;
    let body_bytes = axum::body::to_bytes(body, 64 * 1024)
        .await
        .unwrap_or_default();

    let mut matched_user: Option<UserRecord> = None;
    if !users.is_empty() {
        let mut creds: Option<(String, String)> = None;
        if let Some(auth_str) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
        {
            if let Some(basic) = auth_str.strip_prefix("Basic ") {
                if let Ok(decoded) = BASE64.decode(basic.trim()) {
                    if let Ok(s) = std::str::from_utf8(&decoded) {
                        if let Some((u, p)) = s.split_once(':') {
                            creds = Some((u.to_string(), p.to_string()));
                        }
                    }
                }
            }
        }
        if creds.is_none() && !body_bytes.is_empty() {
            if let Ok(j) = serde_json::from_slice::<JsonValue>(&body_bytes) {
                if let (Some(u), Some(p)) = (
                    j.get("username").and_then(JsonValue::as_str),
                    j.get("password").and_then(JsonValue::as_str),
                ) {
                    creds = Some((u.to_string(), p.to_string()));
                }
            }
        }

        let Some((u, p)) = creds else {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, "application/json")],
                json!({"error": "unauthorized", "message": "Missing credentials"}).to_string(),
            )
                .into_response();
        };
        for rec in &users {
            if constant_time_eq(u.as_bytes(), rec.username.as_bytes())
                && verify_password(&p, &rec.password)
            {
                matched_user = Some(rec.clone());
                break;
            }
        }
        if matched_user.is_none() {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, "application/json")],
                json!({"error": "unauthorized", "message": "Invalid credentials"}).to_string(),
            )
                .into_response();
        }
    }

    let now = Utc::now().timestamp();
    let mut claims = serde_json::Map::new();
    claims.insert("iat".into(), json!(now));
    claims.insert("exp".into(), json!(now + token_expiry));
    if let Some(iss) = issuer {
        claims.insert("iss".into(), json!(iss));
    }
    if let Some(aud) = audience {
        claims.insert("aud".into(), json!(aud));
    }
    if let Some(user) = matched_user {
        claims.insert("sub".into(), json!(user.username));
        if !user.roles.is_empty() {
            claims.insert("roles".into(), json!(user.roles));
        }
        if !user.scopes.is_empty() {
            claims.insert("scopes".into(), json!(user.scopes));
            claims.insert("scope".into(), json!(user.scopes.join(" ")));
        }
    } else if let Some(sub) = subject {
        claims.insert("sub".into(), json!(sub));
    }

    let encoding_key = if matches!(algorithm, Algorithm::RS256) {
        match private_key
            .as_deref()
            .and_then(|pem| EncodingKey::from_rsa_pem(pem.as_bytes()).ok())
        {
            Some(k) => k,
            None => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error": "config_error", "message": "RS256 token issuance requires private_key PEM"}).to_string(),
                )
                    .into_response();
            }
        }
    } else if matches!(algorithm, Algorithm::ES256) {
        match private_key
            .as_deref()
            .and_then(|pem| EncodingKey::from_ec_pem(pem.as_bytes()).ok())
        {
            Some(k) => k,
            None => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error": "config_error", "message": "ES256 token issuance requires private_key PEM"}).to_string(),
                )
                    .into_response();
            }
        }
    } else {
        match EncodingKey::from_secret(secret.as_bytes()) {
            Ok(key) => key,
            Err(_) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error": "config_error", "message": "HMAC token issuance requires a non-empty secret"}).to_string(),
                )
                    .into_response();
            }
        }
    };

    let Ok(token) = jsonwebtoken::encode(
        &Header::new(algorithm),
        &JsonValue::Object(claims),
        &encoding_key,
    ) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"error": "sign_error", "message": "Failed to sign JWT"}).to_string(),
        )
            .into_response();
    };

    if legacy_raw_token
        && headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|a| a.contains("text/plain"))
    {
        return (StatusCode::OK, token).into_response();
    }

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        json!({
            "access_token": token,
            "token_type": "Bearer",
            "expires_in": token_expiry,
        })
        .to_string(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt_scheme(algorithm: Algorithm, secret: &str, private_key: Option<&str>) -> AuthScheme {
        AuthScheme {
            name: "test".into(),
            type_name: "jwt".into(),
            kind: AuthSchemeKind::Jwt {
                algorithm,
                secret: secret.into(),
                private_key: private_key.map(str::to_string),
                public_key: None,
                jwks_url: None,
                jwks_cache: Arc::new(RwLock::new(None)),
                issuer: None,
                audience: None,
                subject: Some("test-user".into()),
                leeway: 0,
                token_endpoint: None,
                token_expiry: 3600,
                users: vec![],
                legacy_raw_token: false,
            },
        }
    }

    #[tokio::test]
    async fn rsa_jwt_issuance_and_verification() {
        use rsa::{
            pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding},
            Generate, PrivateKey,
        };
        let key = PrivateKey::generate();
        let private_key = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        let public_key = key
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap();
        let response = jwt_token_handler(
            Request::new(Body::empty()),
            jwt_scheme(Algorithm::RS256, "", Some(&private_key)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: JsonValue = serde_json::from_slice(&body).unwrap();
        let token = body["access_token"].as_str().unwrap();
        let claims = verify_jwt_token(
            token,
            Algorithm::RS256,
            "",
            Some(&public_key),
            None,
            &Arc::new(RwLock::new(None)),
            None,
            None,
            0,
        )
        .await
        .unwrap();
        assert_eq!(claims["sub"], "test-user");
    }

    #[tokio::test]
    async fn jwt_empty_hmac_secret_is_rejected() {
        let response = jwt_token_handler(
            Request::new(Body::empty()),
            jwt_scheme(Algorithm::HS256, "", None),
        )
        .await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: JsonValue = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"], "config_error");
        assert_eq!(
            body["message"],
            "HMAC token issuance requires a non-empty secret"
        );
        let header = BASE64URL.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
        let payload = BASE64URL.encode(r#"{"sub":"test-user","exp":4102444800}"#);
        let message = format!("{header}.{payload}");
        let hex = hmac_sha256_hex(b"", message.as_bytes());
        let signature: Vec<u8> = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let token = format!("{message}.{}", BASE64URL.encode(signature));
        assert!(verify_jwt_token(
            &token,
            Algorithm::HS256,
            "",
            None,
            None,
            &Arc::new(RwLock::new(None)),
            None,
            None,
            0,
        )
        .await
        .is_none());
    }
}
