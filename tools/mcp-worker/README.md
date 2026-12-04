# Vectrune Remote Public MCP Worker

Minimal, zero-database Cloudflare Worker serving a read-only Model Context Protocol (MCP) endpoint over Streamable HTTP (`POST` JSON-RPC 2.0) backed by `https://vectrune.com/docs-index.json`.

## Endpoints

- `GET /` or `GET /mcp`: Service metadata and tool list.
- `POST /` or `POST /mcp`: MCP JSON-RPC 2.0 (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`).

## Tools

- `search_vectrune_docs(query, runtime?, chapter?, limit?)`
- `get_vectrune_entry(name)`
- `list_vectrune_guides()`
- `get_vectrune_guide(route)`

## License

The worker follows the [Vectrune Tools Source-Available License](../LICENSE.txt).
Public deployment of the worker requires David Thomas's written permission.

## Deploying the official worker with `@CloudflareWorker`

Deploy declaratively using the [`vectrune-cloudflare`](https://github.com/davethomas11/vectrune-cloudflare) native add-on — secrets stay in your local shell environment and never enter the repo.

1. Install the add-on and approve the matching shared library (`libvectrune_cloudflare.dylib` on macOS, `.so` on Linux) from the [v0.1.0 release](https://github.com/davethomas11/vectrune-cloudflare/releases/tag/v0.1.0) or a local build:

```sh
cd tools/mcp-worker
vectrune deps add https://github.com/davethomas11/vectrune-cloudflare.git --name cloudflare --tag v0.1.0
vectrune deps install
vectrune native approve cloudflare /path/to/libvectrune_cloudflare.dylib
```

2. Export your Cloudflare credentials locally:

```sh
export CLOUDFLARE_ACCOUNT_ID="your-account-id"
export CLOUDFLARE_API_TOKEN="your-api-token"
```

3. Start the local deployment controller (`deploy.rune`) and trigger a deploy:

```sh
vectrune deploy.rune
# In another terminal:
curl -sS -X POST http://127.0.0.1:3199/deploy -H 'Content-Type: application/json' -d '{}'
curl -sS http://127.0.0.1:3199/status
```

4. Optionally add a Cloudflare Free WAF Rate Limiting rule on `mcp.vectrune.com` (e.g., 60 requests/minute per IP) so abusive traffic is blocked before invoking the Worker.

## Quick Verification

```sh
curl -sS -X POST https://mcp.vectrune.com/mcp \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```
