import { describe, it, expect } from 'vitest';
import { createRequestContext } from '../src/engine/context';
import { executeSteps } from '../src/engine/executor';
import type { RunStep } from '../src/types';
import { createApp, parse } from '../src/index';

it('keeps the deployed emulator features when rebuilding from source', () => {
  const app = createApp(parse(`#!RUNE
@App
type = REST
@Route/GET /test
run:
    # Indented comments do not become execution steps.
    number = to-number "42"
    text = to-string number
    active = to-bool "true"
    id = uuid.v4
    time = now millis
    data = {
        value: number,
        tags: ["hello, world", "second"]
    }
    respond 200 { data: data, text: text, active: active, id: id, time: time }
`));
  const response = app.request({ method: 'GET', path: '/test' });
  expect(response.status).toBe(200);
  expect(response.body).toMatchObject({
    data: { value: 42, tags: ['hello, world', 'second'] },
    text: '42', active: true,
    id: expect.stringMatching(/^[\da-f-]{36}$/),
    time: expect.any(Number),
  });
});

function makeCtx(body?: string, pathParams?: Record<string, string>) {
  return createRequestContext(
    { method: 'GET', path: '/test', body },
    pathParams ?? {},
    {},
    {},
    {},
  );
}

describe('list.map', () => {
  it('maps nested fields through a REST route', () => {
    const app = createApp(parse(`#!RUNE
@App
type = REST
@Route/POST /map
run:
    data = parse-json
    ids = list.map data.items "Item.ItemID"
    respond 200 { ids: ids }
`));
    const response = app.request({
      method: 'POST', path: '/map',
      body: JSON.stringify({ items: [{ Item: { ItemID: "a" } }, { Item: { ItemID: null } }] }),
    });
    expect(response.status).toBe(200);
    expect(response.body).toEqual({ ids: ['a', null] });
  });

  it('rejects missing fields without updating the target', () => {
    const ctx = makeCtx();
    ctx.state.items = [{ Item: {} }];
    ctx.state.ids = 'unchanged';
    const steps: RunStep[] = [{ kind: 'assignment', lhs: 'ids', rhs: 'list.map items "Item.ItemID"' }];
    expect(() => executeSteps(steps, ctx)).toThrow('list.map');
    expect(ctx.state.ids).toBe('unchanged');
  });
});

// ---------------------------------------------------------------------------
// log builtin
// ---------------------------------------------------------------------------

describe('executor — log', () => {
  it('appends a plain message to logs', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'log', args: ['"Hello world"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.logs).toContain('Hello world');
  });

  it('expands {placeholder} in log messages', () => {
    const ctx = makeCtx(undefined, { id: '42' });
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'log', args: ['"Fetching', 'user', 'ID:', '{id}"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.logs[0]).toContain('42');
  });
});

// ---------------------------------------------------------------------------
// respond builtin
// ---------------------------------------------------------------------------

describe('executor — respond', () => {
  it('interpolates context paths and pretty JSON in response text', () => {
    const app = createApp(parse(`#!RUNE
@App
type = REST
@Route/POST /echo/{id}
run:
    data = parse-json
    respond 200 "Echoed {id}: {data.name} {pretty data} {missing}"
`));
    const response = app.request({
      method: 'POST', path: '/echo/42', body: '{"name":"Ada","scores":[1,2]}',
    });
    expect(response.status).toBe(200);
    expect(response.body).toBe('Echoed 42: Ada {\n  "name": "Ada",\n  "scores": [\n    1,\n    2\n  ]\n} {missing}');
  });

  it('preserves escaped braces and does not interpolate returned variables', () => {
    const ctx = makeCtx(undefined, { id: '42' });
    ctx.state.message = '{id}';
    executeSteps([{ kind: 'builtin', name: 'respond', args: ['200', '"\\{id\\} {id} {message}"'] }], ctx);
    expect(ctx.response!.body).toBe('{id} 42 {id}');
    const unquoted = makeCtx(undefined, { id: '42' });
    executeSteps([{ kind: 'builtin', name: 'respond', args: ['200', 'Hello', '{id}'] }], unquoted);
    expect(unquoted.response!.body).toBe('Hello 42');
    const raw = makeCtx();
    raw.state.data = { message: '{id}' };
    executeSteps([{ kind: 'builtin', name: 'respond', args: ['200', 'data'] }], raw);
    expect(raw.response!.body).toEqual({ message: '{id}' });
  });

  it('sets response with status and body', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'respond', args: ['200', '"OK"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.response).not.toBeNull();
    expect(ctx.response!.status).toBe(200);
    expect(ctx.response!.body).toBe('OK');
  });

  it('stops execution after respond', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'respond', args: ['200', '"First"'] },
      { kind: 'builtin', name: 'log', args: ['"Should not run"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.logs).toHaveLength(0);
  });

  it('supports 404 respond', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'respond', args: ['404', '"Not found"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.response!.status).toBe(404);
  });
});

// ---------------------------------------------------------------------------
// parse-json builtin
// ---------------------------------------------------------------------------

describe('executor — parse-json', () => {
  it('parses body string into object', () => {
    const ctx = makeCtx('{"name":"Alice","email":"a@ex.com"}');
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'parse-json', args: [] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.parsedBody).toMatchObject({ name: 'Alice', email: 'a@ex.com' });
  });

  it('parsed body accessible as body in expressions', () => {
    const ctx = makeCtx('{"score":99}');
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'parse-json', args: [] },
      { kind: 'assignment', lhs: 'score', rhs: 'body.score' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['score']).toBe(99);
  });
});

// ---------------------------------------------------------------------------
// Assignments
// ---------------------------------------------------------------------------

describe('executor — assignments', () => {
  it('assigns a literal number', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'count', rhs: '42' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['count']).toBe(42);
  });

  it('assigns result of arithmetic expression', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'a', rhs: '10' },
      { kind: 'assignment', lhs: 'b', rhs: '5' },
      { kind: 'assignment', lhs: 'result', rhs: 'a + b' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['result']).toBe(15);
  });

  it('assigns subtraction result (emulator extension)', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'x', rhs: '10 - 3' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['x']).toBe(7);
  });

  it('resolves path reference', () => {
    const ctx = makeCtx();
    ctx.state['users'] = [{ id: 1, name: 'Alice' }, { id: 2, name: 'Bob' }];
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'user', rhs: 'users.find it.id == 1' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['user']).toMatchObject({ id: 1, name: 'Alice' });
  });
});

// ---------------------------------------------------------------------------
// if conditionals
// ---------------------------------------------------------------------------

describe('executor — if', () => {
  it('executes body when condition is true', () => {
    const ctx = makeCtx();
    ctx.state['x'] = 5;
    const steps: RunStep[] = [
      {
        kind: 'if',
        condition: 'x == 5',
        body: [{ kind: 'builtin', name: 'log', args: ['"hit"'] }],
      },
    ];
    executeSteps(steps, ctx);
    expect(ctx.logs).toContain('hit');
  });

  it('skips body when condition is false', () => {
    const ctx = makeCtx();
    ctx.state['x'] = 0;
    const steps: RunStep[] = [
      {
        kind: 'if',
        condition: 'x == 5',
        body: [{ kind: 'builtin', name: 'log', args: ['"hit"'] }],
      },
    ];
    executeSteps(steps, ctx);
    expect(ctx.logs).toHaveLength(0);
  });

  it('if with respond stops execution', () => {
    const ctx = makeCtx();
    ctx.state['found'] = null;
    const steps: RunStep[] = [
      {
        kind: 'if',
        condition: 'found == null',
        body: [{ kind: 'builtin', name: 'respond', args: ['404', '"Not found"'] }],
      },
      { kind: 'builtin', name: 'log', args: ['"after if"'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.response!.status).toBe(404);
    expect(ctx.logs).toHaveLength(0);
  });
});

// ---------------------------------------------------------------------------
// csv builtins
// ---------------------------------------------------------------------------

describe('executor — csv builtins', () => {
  it('csv.read returns seeded data', () => {
    const seeded = [{ id: 1, name: 'Alice' }];
    const ctx = createRequestContext(
      { method: 'GET', path: '/users' },
      {},
      {},
      { 'users.csv': seeded },
      {},
    );
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'users', rhs: 'csv.read "users.csv"' },
    ];
    executeSteps(steps, ctx);
    expect(ctx.state['users']).toEqual(seeded);
  });

  it('csv.append adds a record', () => {
    const ctx = createRequestContext(
      { method: 'POST', path: '/users' },
      {},
      {},
      { 'users.csv': [{ id: 1, name: 'Alice' }] },
      {},
    );
    ctx.parsedBody = { id: 2, name: 'Bob' };
    ctx.state['body'] = ctx.parsedBody;
    const steps: RunStep[] = [
      { kind: 'builtin', name: 'csv.append', args: ['"users.csv"', 'body'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.fileStore['users.csv']).toHaveLength(2);
  });
});

// ---------------------------------------------------------------------------
// memory builtins
// ---------------------------------------------------------------------------

describe('executor — memory builtins', () => {
  it('memory.set and memory.get round-trip', () => {
    const ctx = makeCtx();
    const steps: RunStep[] = [
      { kind: 'assignment', lhs: 'items', rhs: '["a","b","c"]' },
      { kind: 'builtin', name: 'memory.set', args: ['items', 'items'] },
    ];
    executeSteps(steps, ctx);
    expect(ctx.memoryStore['items']).toEqual(['a', 'b', 'c']);

    const ctx2 = createRequestContext({ method: 'GET', path: '/' }, {}, {}, {}, ctx.memoryStore);
    const steps2: RunStep[] = [
      { kind: 'assignment', lhs: 'result', rhs: 'memory.get items' },
    ];
    executeSteps(steps2, ctx2);
    expect(ctx2.state['result']).toEqual(['a', 'b', 'c']);
  });
});
