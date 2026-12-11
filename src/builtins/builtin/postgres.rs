// src/builtins/datasource_postgres.rs
use crate::builtins::builtin::data_source::SqlParam;
use crate::builtins::{BuiltinResult, Context};
use serde_json::{Map, Value as JsonValue};
use sqlx::{postgres::PgRow, AssertSqlSafe, Column, Pool, Postgres, Row};

use tokio::sync::OnceCell;

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

static POSTGRES_POOLS: OnceCell<Arc<Mutex<HashMap<String, Pool<Postgres>>>>> =
    OnceCell::const_new();

/// Create or reuse a PostgreSQL connection pool
pub async fn create_or_reuse_postgres_pool(
    connection_string: &str,
) -> Result<Pool<Postgres>, sqlx::Error> {
    let pools = POSTGRES_POOLS
        .get_or_init(|| async { Arc::new(Mutex::new(HashMap::new())) })
        .await;
    let mut pools_guard: tokio::sync::MutexGuard<HashMap<String, Pool<Postgres>>> =
        pools.lock().await;
    if !pools_guard.contains_key(connection_string) {
        let pool = Pool::<Postgres>::connect(connection_string).await?;
        pools_guard.insert(connection_string.to_string(), pool);
    }
    Ok(pools_guard.get(connection_string).unwrap().clone())
}

pub fn create_table_columns_string(columns: &[(String, String)]) -> String {
    columns
        .iter()
        .map(|(name, typ)| format!("{} {}", name, typ))
        .collect::<Vec<String>>()
        .join(", ")
}

pub async fn create_table_postgres(
    name: &str,
    args: &[String],
    pool: &Pool<Postgres>,
) -> BuiltinResult {
    if args.is_empty() {
        return BuiltinResult::Error("postgres.create_table: missing table schema".to_string());
    }
    let schema = &args[0];
    let create_table_query = format!("CREATE TABLE IF NOT EXISTS {} ({})", name, schema);
    // This low-level API executes caller-supplied SQL schema; callers must trust it.
    match sqlx::query(AssertSqlSafe(create_table_query.as_str()))
        .execute(pool)
        .await
    {
        Ok(_) => BuiltinResult::Ok,
        Err(e) => BuiltinResult::Error(format!("postgres.create_table error: {}", e)),
    }
}

/// Built-in to execute a PostgreSQL query and store results in context.
/// Expected args: ["query_string", "param1", "param2", ...]
#[allow(dead_code)]
pub async fn builtin_postgres_query(
    args: &[String],
    ctx: &mut Context,
    pool: &Pool<Postgres>,
    assign_to: Option<&str>,
) -> BuiltinResult {
    if args.is_empty() {
        return BuiltinResult::Error("postgres: missing query argument".to_string());
    }

    let query_str = &args[0];
    // This low-level API executes caller-supplied SQL; callers must trust the query text.
    let mut query = sqlx::query(AssertSqlSafe(query_str.as_str()));

    // Bind parameters from the remaining args
    for arg_name in &args[1..] {
        if let Some(val) = ctx.get(arg_name) {
            match val {
                JsonValue::String(s) => query = query.bind(s),
                JsonValue::Number(n) => {
                    if let Some(f) = n.as_f64() {
                        query = query.bind(f);
                    }
                }
                JsonValue::Bool(b) => query = query.bind(b),
                _ => {
                    return BuiltinResult::Error(format!("Unsupported param type for {}", arg_name))
                }
            }
        }
    }

    match query.fetch_all(pool).await {
        Ok(rows) => {
            let json_rows: Vec<JsonValue> = rows.iter().map(row_to_json).collect();
            if let Some(target) = assign_to {
                ctx.insert(target.to_string(), JsonValue::Array(json_rows));
            }
            BuiltinResult::Ok
        }
        Err(e) => BuiltinResult::Error(format!("Postgres error: {}", e)),
    }
}

pub(crate) async fn execute_datasource_query(
    sql: &str,
    params: &[SqlParam],
    ctx: &mut Context,
    pool: &Pool<Postgres>,
    assign_to: Option<&str>,
) -> BuiltinResult {
    // Datasource queries validate identifiers and bind all request values.
    let mut query = sqlx::query(AssertSqlSafe(sql));
    for param in params {
        query = match param {
            SqlParam::String(value) => query.bind(value),
            SqlParam::Integer(value) => query.bind(*value),
            SqlParam::Number(value) => query.bind(*value),
            SqlParam::Bool(value) => query.bind(*value),
            SqlParam::Id(value) => query.bind(*value),
        };
    }
    match query.fetch_all(pool).await {
        Ok(rows) => {
            if let Some(target) = assign_to {
                ctx.insert(
                    target.to_string(),
                    JsonValue::Array(rows.iter().map(row_to_json).collect()),
                );
            }
            BuiltinResult::Ok
        }
        Err(e) => BuiltinResult::Error(format!("Postgres error: {}", e)),
    }
}

/// Helper to convert a PgRow into a JSON Object
fn row_to_json(row: &PgRow) -> JsonValue {
    let mut map = Map::new();
    for column in row.columns() {
        let name = column.name();
        let val: JsonValue =
            // Try to extract as String
            row.try_get::<String, &str>(name).map(JsonValue::String)
            // Try to extract as i32
            .or_else(|_| row.try_get::<i32, &str>(name).map(|n| JsonValue::Number(n.into())))
            // Try to extract as i64
            .or_else(|_| row.try_get::<i64, &str>(name).map(|n| JsonValue::Number(n.into())))
            // Try to extract as f64
            .or_else(|_| row.try_get::<f64, &str>(name).map(|f| {
                serde_json::Number::from_f64(f)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null)
            }))
            // Try to extract as bool
            .or_else(|_| row.try_get::<bool, &str>(name).map(JsonValue::Bool))
            // Fallback to Null
            .unwrap_or(JsonValue::Null);

        map.insert(name.to_string(), val);
    }
    JsonValue::Object(map)
}
