# Vectrune Overview

Vectrune is a declarative language and runtime for structured data, HTTP applications, reactive interfaces, automation, and pixel games.
It aims for mass adoption by making common application workflows easier to read, easier to trust, and easier to ship.

## Positioning

Vectrune combines:
- a declarative `.rune` document format
- a lightweight execution model for route handlers and workflows
- a runtime with builtins for IO, validation, memory, and response handling
- app hosting modes such as REST, GraphQL, WebSocket, static frontend hosting, and AWS Lambda packaging/runtime support

The current product direction favors:
- clear, copy-pasteable workflows over highly abstract configuration
- predictable generated/runtime behavior over implicit magic
- fast onboarding for first-time users
- a narrow, teachable path to useful apps before broader ecosystem expansion

## What users do with it today

Common use cases in this repository include:
- building REST APIs from `.rune` route definitions
- serving GraphQL APIs
- prototyping descriptive AI-generated sites and JSON endpoints with the experimental `dynamic-ai-web` mode
- working with CSV and JSON-backed data flows
- using schema validation in request handlers
- packaging Vectrune apps for AWS Lambda
- compiling experimental VectorMetal integer instruction programs to Linux and macOS executables
- building experimental standalone VectorMetal GPU apps from declarative resources and embedded WGSL shaders
- building reactive Rune-Web interfaces with components, state, actions, forms, and localization
- building browser pixel games and Pixel 3D environments with shared game logic, input, and synthesized audio; native desktop hosting is opt-in
- exploring complete applications such as Rune Studio, Vect Breach, Rune Crypt, and Monster City

## Public entry points

- `README.md` introduces the project, provides a complete greeting API quickstart, and links to runnable examples and live applications.
- [vectrune.com](https://vectrune.com/) provides the interactive learning site.
- Its landing-page starfield compiles the VectorMetal scene in `examples/vectormetal/graphics/header-starfield.rune` for WebGPU, with the site's separate Canvas 2D fallback in `teaching_website/starfield-veil.js`. Both animate nebula clouds, lightning and energy blooms and respond to scrolling; the wordmark has an independent shine and reduced-motion users see a still image.
- [vectrune.com/docs/](https://vectrune.com/docs/) provides the searchable language and library reference, including runtime availability and implementation limits.
- The repository is alpha; examples on `main` may use features ahead of the latest release.

Current near-term adoption priority:
- make REST-style API creation the fastest path to first success
- make small Rune-Web examples understandable enough to teach the product story
- keep examples realistic enough for users to reuse in internal tools or prototypes

## Product mental model

At a high level, users:
1. write a `.rune` file with sections such as `@App`, `@Route`, and `@Schema`
2. run it with the `vectrune` CLI or package it for another runtime
3. rely on the Vectrune runtime to populate context like `body` or `path.params`
4. compose builtin commands inside `run:` blocks to produce responses or mutate state

## Current capability areas

- Core language: sections, kv pairs, series, records, inline objects, inline lists
- Runtime/context: assignment, path resolution, arithmetic, conditional execution, builtin dispatch
- App types: REST, GraphQL, WebSocket, static/frontend hosting, Lambda-oriented deployment paths
- CLI: script execution, transform/calculate/merge helpers, AI prompt integration, Lambda/SAM tooling
- Utilities: logging, validation, CSV/JSON IO, memory helpers, docs generation hooks

## Mass-adoption lens

When choosing between valid implementation or documentation options, prefer the one that most improves:
- clarity of the `.rune` language and generated output
- onboarding speed and time-to-first-success
- trust through safe defaults and readable behavior
- examples, templates, and workflows users can copy directly
- low-friction use in common developer environments

See `mass-adoption.md` for a more explicit strategy and growth backlog framing.

## Important limits of this page

This page is a high-level orientation only.
For behavior details, prefer the focused pages and structured reference files in this directory:
- `../language/core-language.md`
- `../runtime/cli.md`
- `../reference/builtins.yaml`
- `../reference/runtime-context.yaml`
- `../reference/app-types.yaml`
