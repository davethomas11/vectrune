import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { createRestApp, parse } from '../src/rest';

const WORKER_RUNE_PATH = path.resolve(__dirname, '../../../tools/mcp-worker/worker.rune');

const SAMPLE_DOCS_INDEX = {
  schema_version: 1,
  site_url: 'https://vectrune.com',
  base: '/',
  docs_url: 'https://vectrune.com/docs/',
  counts: {
    primary_entries: 3,
    field_entries: 2,
    total_entries: 5,
    chapters: 3,
    guides: 2,
  },
  chapters: [
    { id: 'native', title: 'Native functions', description: 'Server builtins.', url: 'https://vectrune.com/docs/library/native/', entry_count: 1 },
    { id: 'web', title: 'Rune-Web commands', description: 'Frontend commands.', url: 'https://vectrune.com/docs/library/web/', entry_count: 1 },
    { id: 'declarations', title: 'Application declarations', description: 'Named sections.', url: 'https://vectrune.com/docs/library/declarations/', entry_count: 1 },
  ],
  entries: [
    {
      id: 'memory-set',
      name: 'memory.set',
      aliases: ['set-memory'],
      category: 'native',
      category_title: 'Native functions',
      runtime: 'Native / server',
      signature: 'memory.set <key> <value>',
      summary: 'Write a value into shared native server memory.',
      parameters: [{ name: 'key', description: 'Memory key.' }],
      returns: 'Updates shared memory.',
      errors: 'None.',
      notes: ['Native server only.'],
      fields: [],
      example: 'memory.set count 1',
      sources: ['src/builtins.rs'],
      url: 'https://vectrune.com/docs/library/native/#memory-set',
    },
    {
      id: 'increment',
      name: 'increment',
      aliases: ['++'],
      category: 'web',
      category_title: 'Rune-Web commands',
      runtime: 'Rune-Web',
      signature: 'increment <path> [by <amount>]',
      summary: 'Increase a numeric value in frontend memory state.',
      parameters: [],
      returns: 'Updated number.',
      errors: 'None.',
      notes: ['Browser only.'],
      fields: [],
      example: 'increment score by 1',
      sources: ['runtime/rune-web/src/builtins/math.ts'],
      url: 'https://vectrune.com/docs/library/web/#increment',
    },
    {
      id: 'background-job',
      name: '@BackgroundJob',
      aliases: [],
      category: 'declarations',
      category_title: 'Application declarations',
      runtime: 'Experimental native REST and GraphQL CLI servers',
      signature: '@BackgroundJob/name',
      summary: 'Run a supervised background job alongside a native server.',
      parameters: [],
      returns: '',
      errors: '',
      notes: [],
      fields: [
        {
          name: 'mode',
          type: 'once | interval',
          default: 'required',
          description: 'Explicit scheduling mode.',
          url: 'https://vectrune.com/docs/library/declarations/#background-job--mode',
        },
        {
          name: 'interval_ms',
          type: 'integer',
          default: 'required for interval',
          description: 'Delay in milliseconds after each completed run.',
          url: 'https://vectrune.com/docs/library/declarations/#background-job--interval-ms',
        },
      ],
      example: '',
      sources: ['src/background_jobs/mod.rs'],
      url: 'https://vectrune.com/docs/library/declarations/#background-job',
    },
  ],
  guides: [
    {
      route: 'docs/getting-started',
      label: 'Quickstart',
      title: 'Build a REST API in Vectrune',
      description: 'Create a declarative REST API in one Rune file.',
      url: 'https://vectrune.com/docs/getting-started/',
      sections: [
        { id: 'install', title: '1. Install', paragraphs: ['Install via Homebrew.'], command: 'vectrune --version' },
      ],
    },
    {
      route: 'docs/rest',
      label: 'REST API',
      title: 'HTTP routing reference',
      description: 'Routes, parameters, and JSON responses.',
      url: 'https://vectrune.com/docs/rest/',
      sections: [
        { id: 'routes', title: 'Routes', paragraphs: ['Declare @Route sections.'] },
      ],
    },
  ],
};

function makeApp() {
  const source = fs.readFileSync(WORKER_RUNE_PATH, 'utf8');
  return createRestApp(parse(source), { memory: { docs_index: SAMPLE_DOCS_INDEX } });
}

function rpc(app: ReturnType<typeof makeApp>, payload: Record<string, unknown>) {
  return app.request({
    method: 'POST',
    path: '/mcp',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
}

describe('tools/mcp-worker/worker.rune', () => {
  it('serves discovery metadata on GET / and GET /mcp', () => {
    const app = makeApp();
    for (const route of ['/', '/mcp']) {
      const res = app.request({ method: 'GET', path: route });
      expect(res.status).toBe(200);
      const body = res.body as Record<string, unknown>;
      expect(body.name).toBe('vectrune-mcp-rune');
      expect(body.counts).toEqual(SAMPLE_DOCS_INDEX.counts);
      expect(body.tools).toEqual([
        'search_vectrune_docs',
        'get_vectrune_entry',
        'list_vectrune_guides',
        'get_vectrune_guide',
      ]);
    }
  });

  it('handles initialize, notifications/initialized, ping, and tools/list', () => {
    const app = makeApp();

    const init = rpc(app, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2024-11-05' } });
    expect(init.status).toBe(200);
    expect((init.body as any).result.protocolVersion).toBe('2024-11-05');

    const fallback = rpc(app, { jsonrpc: '2.0', id: 2, method: 'initialize', params: { protocolVersion: '1999-01-01' } });
    expect((fallback.body as any).result.protocolVersion).toBe('2025-03-26');

    const notif = rpc(app, { jsonrpc: '2.0', method: 'notifications/initialized' });
    expect(notif.status).toBe(202);

    const ping = rpc(app, { jsonrpc: '2.0', id: 3, method: 'ping' });
    expect((ping.body as any).result).toEqual({});

    const tools = rpc(app, { jsonrpc: '2.0', id: 4, method: 'tools/list' });
    expect((tools.body as any).result.tools).toHaveLength(4);
  });

  it('searches entries and nested fields with scoring, runtime/chapter filters, and limit', () => {
    const app = makeApp();

    // Exact match ranks first
    const exact = rpc(app, {
      jsonrpc: '2.0',
      id: 10,
      method: 'tools/call',
      params: { name: 'search_vectrune_docs', arguments: { query: 'memory.set' } },
    });
    const exactData = JSON.parse((exact.body as any).result.content[0].text);
    expect(exactData.results[0].name).toBe('memory.set');
    expect(exactData.results[0].score).toBeGreaterThanOrEqual(1000);

    // Runtime filter isolates Rune-Web vs Native
    const webOnly = rpc(app, {
      jsonrpc: '2.0',
      id: 11,
      method: 'tools/call',
      params: { name: 'search_vectrune_docs', arguments: { query: 'memory', runtime: 'Rune-Web' } },
    });
    const webData = JSON.parse((webOnly.body as any).result.content[0].text);
    expect(webData.results.map((r: any) => r.name)).toEqual(['increment']);

    // Chapter filter by id + nested field hit
    const declField = rpc(app, {
      jsonrpc: '2.0',
      id: 12,
      method: 'tools/call',
      params: { name: 'search_vectrune_docs', arguments: { query: 'interval_ms', chapter: 'declarations' } },
    });
    const declData = JSON.parse((declField.body as any).result.content[0].text);
    expect(declData.results[0].kind).toBe('field');
    expect(declData.results[0].name).toBe('@BackgroundJob.interval_ms');

    // Limit respected
    const limited = rpc(app, {
      jsonrpc: '2.0',
      id: 13,
      method: 'tools/call',
      params: { name: 'search_vectrune_docs', arguments: { query: 'e', limit: 2 } },
    });
    const limData = JSON.parse((limited.body as any).result.content[0].text);
    expect(limData.results).toHaveLength(2);
    expect(limData.total_matches).toBeGreaterThan(2);
  });

  it('fetches entries by name, id, alias, and Entry.field (case-insensitive)', () => {
    const app = makeApp();

    const byName = rpc(app, {
      jsonrpc: '2.0',
      id: 20,
      method: 'tools/call',
      params: { name: 'get_vectrune_entry', arguments: { name: 'MEMORY.SET' } },
    });
    expect(JSON.parse((byName.body as any).result.content[0].text).name).toBe('memory.set');

    const byAlias = rpc(app, {
      jsonrpc: '2.0',
      id: 21,
      method: 'tools/call',
      params: { name: 'get_vectrune_entry', arguments: { name: '++' } },
    });
    expect(JSON.parse((byAlias.body as any).result.content[0].text).name).toBe('increment');

    const byField = rpc(app, {
      jsonrpc: '2.0',
      id: 22,
      method: 'tools/call',
      params: { name: 'get_vectrune_entry', arguments: { name: '@backgroundjob.mode' } },
    });
    const fieldData = JSON.parse((byField.body as any).result.content[0].text);
    expect(fieldData.parent).toBe('@BackgroundJob');
    expect(fieldData.field.type).toBe('once | interval');

    const missing = rpc(app, {
      jsonrpc: '2.0',
      id: 23,
      method: 'tools/call',
      params: { name: 'get_vectrune_entry', arguments: { name: 'does-not-exist' } },
    });
    expect((missing.body as any).result.isError).toBe(true);
  });

  it('lists and retrieves guides by route, short route, or label, and rejects unknown methods/tools', () => {
    const app = makeApp();

    const list = rpc(app, {
      jsonrpc: '2.0',
      id: 30,
      method: 'tools/call',
      params: { name: 'list_vectrune_guides', arguments: {} },
    });
    const listData = JSON.parse((list.body as any).result.content[0].text);
    expect(listData.total).toBe(2);

    const byShort = rpc(app, {
      jsonrpc: '2.0',
      id: 31,
      method: 'tools/call',
      params: { name: 'get_vectrune_guide', arguments: { route: 'rest' } },
    });
    expect(JSON.parse((byShort.body as any).result.content[0].text).title).toBe('HTTP routing reference');

    const byLabel = rpc(app, {
      jsonrpc: '2.0',
      id: 32,
      method: 'tools/call',
      params: { name: 'get_vectrune_guide', arguments: { route: 'Quickstart' } },
    });
    expect(JSON.parse((byLabel.body as any).result.content[0].text).route).toBe('docs/getting-started');

    const badTool = rpc(app, {
      jsonrpc: '2.0',
      id: 33,
      method: 'tools/call',
      params: { name: 'unknown_tool', arguments: {} },
    });
    expect((badTool.body as any).error.code).toBe(-32602);

    const badMethod = rpc(app, { jsonrpc: '2.0', id: 34, method: 'nope/method' });
    expect((badMethod.body as any).error.code).toBe(-32601);
  });

  it('rejects malformed payloads and caps excessive search terms cleanly', () => {
    const app = makeApp();

    const malformed = app.request({
      method: 'POST',
      path: '/mcp',
      headers: { 'Content-Type': 'application/json' },
      body: 'not-valid-json',
    });
    expect(malformed.status).toBe(400);
    expect((malformed.body as any).error.code).toBe(-32600);

    // 50 repeated terms are capped to 8 without timing out or throwing
    const hugeQuery = Array.from({ length: 50 }, () => 'memory').join(' ');
    const capped = rpc(app, {
      jsonrpc: '2.0',
      id: 40,
      method: 'tools/call',
      params: { name: 'search_vectrune_docs', arguments: { query: hugeQuery } },
    });
    expect(capped.status).toBe(200);
    const data = JSON.parse((capped.body as any).result.content[0].text);
    expect(data.results.length).toBeGreaterThan(0);
    expect(data.truncated).toBe(true);
    expect(data.terms_used).toBe(8);
    expect(data.max_terms).toBe(8);
    expect(data.note).toContain('8-term limit');
  });
});
