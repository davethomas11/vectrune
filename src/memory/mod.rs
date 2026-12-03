use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub mod reactive;
pub mod hooks;
pub mod hook_parser;
pub mod hook_context;

#[allow(dead_code, unused_imports)]
pub use reactive::{ReactiveMemoryBackend, ReactiveMemoryConfig, BroadcastMode};
#[allow(dead_code, unused_imports)]
pub use hooks::{
    HookRegistry, HookConfig, MemorySignal, MemoryObserver,
    WebSocketObserver, WebhookObserver, SSEObserver, LocalObserver,
    ReactivityProvider, ReactivityConfig,
};
#[allow(dead_code, unused_imports)]
pub use hook_parser::{ParsedHook, parse_hooks_from_document, register_hooks};
#[allow(dead_code, unused_imports)]
pub use hook_context::HookContextManager;

#[derive(Clone, Copy, Debug)]
struct ClockStamp(
    #[cfg(not(target_arch = "wasm32"))] std::time::Instant,
    #[cfg(target_arch = "wasm32")] f64,
);

impl ClockStamp {
    fn now() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self(std::time::Instant::now())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self(js_sys::Date::now())
        }
    }

    fn deadline(ttl: Duration) -> Option<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::time::Instant::now().checked_add(ttl).map(Self)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let target = js_sys::Date::now() + ttl.as_secs_f64() * 1000.0;
            target.is_finite().then_some(Self(target))
        }
    }

    fn is_expired(self, now: Self) -> bool {
        now.0 >= self.0
    }
}

struct MemoryEntry {
    value: serde_json::Value,
    expires_at: Option<ClockStamp>,
}

impl MemoryEntry {
    fn is_expired(&self, now: ClockStamp) -> bool {
        self.expires_at.is_some_and(|deadline| deadline.is_expired(now))
    }
}

#[async_trait]
pub trait MemoryBackend: Send + Sync {
    async fn get(&self, key: &str) -> Option<serde_json::Value>;
    async fn set(&self, key: &str, value: serde_json::Value) {
        self.set_with_ttl(key, value, None).await;
    }
    async fn set_with_ttl(&self, key: &str, value: serde_json::Value, ttl: Option<Duration>);
    async fn push(
        &self,
        key: &str,
        value: serde_json::Value,
        ttl: Option<Duration>,
    ) -> Result<serde_json::Value, String>;
    async fn compare_and_set(
        &self,
        key: &str,
        expected: &serde_json::Value,
        new_value: serde_json::Value,
        ttl: Option<Duration>,
    ) -> bool;
    async fn delete(&self, key: &str);
    async fn clear(&self);
}

pub type MemoryBackendRef = Arc<dyn MemoryBackend + Send + Sync>;

pub struct InMemoryBackend {
    store: tokio::sync::RwLock<HashMap<String, MemoryEntry>>,
}

impl InMemoryBackend {
    pub fn new() -> Self {
        Self {
            store: tokio::sync::RwLock::new(HashMap::new()),
        }
    }

    fn prune_expired(store: &mut HashMap<String, MemoryEntry>, now: ClockStamp) {
        store.retain(|_, entry| !entry.is_expired(now));
    }
}

#[async_trait]
impl MemoryBackend for InMemoryBackend {
    async fn get(&self, key: &str) -> Option<serde_json::Value> {
        let now = ClockStamp::now();
        let store = self.store.read().await;
        match store.get(key) {
            Some(entry) if !entry.is_expired(now) => Some(entry.value.clone()),
            _ => None,
        }
    }

    async fn set_with_ttl(&self, key: &str, value: serde_json::Value, ttl: Option<Duration>) {
        let now = ClockStamp::now();
        let expires_at = ttl.and_then(ClockStamp::deadline);
        let mut store = self.store.write().await;
        Self::prune_expired(&mut store, now);
        store.insert(key.to_string(), MemoryEntry { value, expires_at });
    }

    async fn push(
        &self,
        key: &str,
        value: serde_json::Value,
        ttl: Option<Duration>,
    ) -> Result<serde_json::Value, String> {
        let now = ClockStamp::now();
        let mut store = self.store.write().await;
        Self::prune_expired(&mut store, now);
        match store.get_mut(key) {
            Some(entry) => match &mut entry.value {
                serde_json::Value::Array(items) => {
                    items.push(value);
                    if let Some(ttl) = ttl {
                        entry.expires_at = ClockStamp::deadline(ttl);
                    }
                    Ok(entry.value.clone())
                }
                _ => Err(format!(
                    "memory.push: key '{key}' does not hold a list"
                )),
            },
            None => {
                let updated = serde_json::Value::Array(vec![value]);
                let expires_at = ttl.and_then(ClockStamp::deadline);
                store.insert(
                    key.to_string(),
                    MemoryEntry {
                        value: updated.clone(),
                        expires_at,
                    },
                );
                Ok(updated)
            }
        }
    }

    async fn compare_and_set(
        &self,
        key: &str,
        expected: &serde_json::Value,
        new_value: serde_json::Value,
        ttl: Option<Duration>,
    ) -> bool {
        let now = ClockStamp::now();
        let mut store = self.store.write().await;
        Self::prune_expired(&mut store, now);
        let current = store
            .get(key)
            .map(|entry| &entry.value)
            .unwrap_or(&serde_json::Value::Null);
        if current != expected {
            return false;
        }
        let expires_at = ttl.and_then(ClockStamp::deadline);
        store.insert(
            key.to_string(),
            MemoryEntry {
                value: new_value,
                expires_at,
            },
        );
        true
    }

    async fn delete(&self, key: &str) {
        let now = ClockStamp::now();
        let mut store = self.store.write().await;
        Self::prune_expired(&mut store, now);
        store.remove(key);
    }

    async fn clear(&self) {
        let mut store = self.store.write().await;
        store.clear();
    }
}

/// Selects and initializes the memory backend based on env/config.
pub async fn init_memory_backend() -> MemoryBackendRef {
    let backend = std::env::var("VECTRUNE_MEMORY_BACKEND").unwrap_or_else(|_| "memory".to_string());
    match backend.as_str() {
        "memory" => Arc::new(InMemoryBackend::new()),
        // Future: add "dynamodb", "s3", "redis" here
        other => {
            panic!("Unsupported memory backend: {}", other);
        }
    }
}
