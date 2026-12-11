# REST Authentication, Authorization, CORS, and Rate Limiting

Vectrune's native REST runtime (`src/apps/rest/auth.rs`, `src/apps/rest/mod.rs`, `src/apps/rest/swagger/`) provides declarative authentication across 7 schemes, multi-scheme OR fallback, role and scope authorization, CORS, fixed-window rate limiting, and OpenAPI 3.0 security schema generation.

## Supported `@Authentication/<Name>` Schemes

| `type` | Mechanism | Key Fields |
|---|---|---|
| `jwt` | Bearer JWT (`HS256`, `HS384`, `HS512`, `RS256`, `ES256`) | `algorithm`, `secret`, `public_key`, `jwks_url`, `issuer`, `audience`, `leeway`, `expiration`, `token_endpoint`, `roles_claim`, `scopes_claim`, `users:` |
| `oauth2` | RFC 7662 token introspection, JWKS/JWT verification, or local `tokens:` | `introspection_url`, `client_id`, `client_secret`, `jwks_url`, `issuer`, `audience`, `authorization_url`, `token_url`, `tokens:` |
| `api_key` | Constant-time API key lookup in header and/or query param | `header` (default `X-API-Key`), `query`, `key`, `keys:` |
| `basic` | HTTP Basic Auth with `WWW-Authenticate: Basic realm=...` | `realm`, `username`/`password`, `users:` (supports `sha256:<hex>` hashes) |
| `bearer` | Constant-time opaque `Authorization: Bearer` tokens | `token`, `tokens:` |
| `hmac` | RFC 2104 HMAC-SHA256 request body signature verification (webhooks) | `header`, `secret`, `prefix` (e.g. `sha256=`), `encoding` (`hex` \| `base64`), `sub`, `roles`, `scopes` |
| `cookie` | Signed HMAC-SHA256 session cookie or static session token lookup | `cookie_name`, `secret`, `tokens:` |

Native JWT `HS256`, `HS384`, and `HS512` require a non-empty `secret`.
An empty secret rejects verification; token issuance returns a configuration error.
This applies to both REST and GraphQL authentication.

## `@App` Security Settings

```rune
@App
name = OrdersAPI
version = 1.0.0
type = REST
port = 8080
swagger = true
cors = ["https://app.example.com", "http://localhost:3000"]   # or cors = true
default_auth = JWTAuth
rate_limit = {"requests": 60, "window": 60, "key": "ip"}
```

- `default_auth`: Applies to every `@Route` that does not explicitly specify `auth`.
- `cors`: `true` allows any origin; a string array restricts allowed origins.
- `rate_limit`: Fixed-window limiter keyed by `ip`, `auth` (authenticated `auth.sub`, falling back to IP), `global`, or `header:<HeaderName>`. Emits `X-RateLimit-Limit`, `X-RateLimit-Remaining`, `X-RateLimit-Reset`, and `429 Too Many Requests` + `Retry-After` when exceeded.

## `@Route` Security Overrides & Injected `auth` Context

```rune
@Route/GET /health
auth = none
rate_limit = none
run:
    return {"status": "ok", "auth": auth.authenticated}

@Route/GET /orders
auth = [JWTAuth, OAuth2IdP, PartnerKey]
scopes = ["orders:read"]
run:
    return {"caller": auth.sub, "scheme": auth.scheme, "roles": auth.roles}

@Route/PATCH /orders/{id}
roles = ["admin", "editor"]
scopes = ["orders:write"]
expect = OrderPatch
rate_limit = {"requests": 20, "window": 60, "key": "auth"}
run:
    return {"updated": id, "actor": auth.sub, "patch": body}
```

- `auth = none` exempts a route from `@App default_auth`.
- `auth = [SchemeA, SchemeB]` accepts any listed scheme (OR fallback).
- `roles` requires at least one matching role (`403 Forbidden` otherwise).
- `scopes` requires every listed scope (`403 Forbidden` otherwise).
- Every handler receives `auth` in context: `auth.authenticated`, `auth.scheme`, `auth.type`, `auth.sub`, `auth.roles`, `auth.scopes`, and `auth.claims`.

## GraphQL Authentication, RBAC & Rate Limiting

`@App` with `type = GraphQL` shares the same `@Authentication/*` schemes, `default_auth`, `cors`, `rate_limit`, and JWT `token_endpoint` middleware on `POST /graphql`:

- `@App default_auth = JWTAuth` protects `/graphql` at the HTTP layer (`401 Unauthorized` when missing/invalid credentials) and injects `auth.*` (`auth.sub`, `auth.roles`, `auth.scopes`, `auth.scheme`) into every `@GraphQL/Query` and `@GraphQL/Mutation` resolver.
- Individual `@GraphQL/Query` and `@GraphQL/Mutation` sections accept `roles = [...]` and `scopes = [...]`. Unauthorized callers receive a GraphQL `"Forbidden"` error without executing the resolver steps.
- `@App rate_limit` enforces rate limiting and `X-RateLimit-*` / `Retry-After` headers on `/graphql` (returning `429 Too Many Requests` when exceeded).
- `@vectrune/rune-emulator` (`runtime/rune-emulator/src/engine/graphql_lite.ts`) and **Rune API Studio** (via the **REST | GraphQL** switcher in the top bar) support GraphQL resolvers, SDL export, `@Memory` collections, and live GraphQL Console testing in the browser.
- See `tests/graphql_auth_and_rate_limit.rs` and `examples/rune-web/tools/api_studio/api_studio.logic.test.rune` for executable verification.

## OpenAPI 3.0 & Visual Builder

- `/openapi.json` automatically emits `components.securitySchemes` for all configured `@Authentication` blocks, per-route `security`, `PATCH` request bodies, and `401` / `403` / `429` responses.
- **Browser Emulator Parity**: `@vectrune/rune-emulator` (`runtime/rune-emulator/src/engine/auth.ts`, `runtime/rune-emulator/src/rest.ts`) mirrors all 7 auth schemes (including HS256 JWT minting/verification, HMAC-SHA256, Basic `sha256:`, cookies), RBAC/scopes, CORS, and rate limiting synchronously in the browser and is exposed to Rune-Web via `rune.emulate(source, req)` / `rune.emulate_reset()` (`runtime/rune-web/src/emulator.ts`).
- **Rune API Studio** (`examples/rune-web/tools/api_studio/api_studio.rune`, hosted at `/api-studio/`) executes the live generated `.rune` directly through `rune.emulate(...)` in its **Try It** tester.
- See `tests/rest_auth_and_rate_limit.rs` and `examples/rune-web/tools/api_studio/api_studio.logic.test.rune` for executable verification.

### Try the Secure Orders example

Run `vectrune examples/rune-web/tools/api_studio/api_studio.rune` and open
`http://localhost:3003/`. Select **Secure Orders** and open **Try It · Live Tester**.
The quick demos show anonymous rejection (401), a successful request (200), a
missing role (403), and a burst that exceeds the route limit (429). The browser
models auth and rate limits with example credentials and previews simple handler
responses. Use an exported API and the native runtime to verify real credentials,
external identity providers, and arbitrary handlers. The curl output is a
template for making a request against a running API.

Save the generated `.test.rune` alongside the exported `.rune` file, then run
`vectrune test` in that directory. Save stores a project in the current browser.
An endpoint set to **Choose Schemes** with an empty selection exports as explicitly
public (`auth = none`).

CRUD routes require a schema and a `data_source` binding to a `@DataSource` in
the exported Rune app. Configure the data source in Rune and test it with the
native runtime.
