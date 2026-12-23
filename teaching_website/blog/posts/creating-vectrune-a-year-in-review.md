---
title: "Creating Vectrune: A Year in Review"
slug: creating-vectrune-a-year-in-review
date: 2026-12-23
description: "A look back at a year of building Vectrune—from the first declarative CLI prototypes to Rune-Web, multiple game engines, Guppie, and native .vect publishing."
category: journal
tags: [vectrune, year-in-review, retrospective]
draft: true
---

<!--
  DRAFT CHECKLIST (remove this comment before publishing):
  1. Fill in the sections below in your own voice.
  2. Update `date` if needed (YYYY-MM-DD is midnight UTC, or use an offset like 2026-12-23T18:00:00-07:00).
  3. Change `draft: true` to `draft: false` when ready to publish on /blog/.
  4. Preview locally with:
     python3 teaching_website/build_site.py --binary target/debug/vectrune --output _site --serve
-->

## Why Vectrune started

_What sparked the idea for "structured data in motion," and what problem were you trying to solve when you wrote the first lines?_

## Early foundations (Feb–Mar 2026 · v0.1.x)

- **v0.1.1 – v0.1.3**: Document merging, GraphQL, early auth/frontend generation, and Gemini integration.
- **v0.1.4 – v0.1.5**: AWS Lambda runtime foundations and Zig-based Linux cross-compilation.

_Notes / reflections on the early compiler & CLI experiments:_

## Reactive web & scripting (May 2026 · v0.2.0 – v0.2.5)

- **v0.2.0**: Rune-Web with reactive state, components, styles, WebSockets, multi-file imports, and Swagger.
- **v0.2.1 – v0.2.3**: Localization (`en_us`, `es`, `fr`), editor syntax highlighting, `.vect` scripting, `.vectrune`, hot reload, and reactive memory bindings.

_Notes / reflections on building the teaching site in Vectrune itself:_

## Data, games, and audio (Nov–Dec 2026 · v0.2.6 – v0.3.20)

- **Data & tooling**: Grouped `summarize` reports, portable object syntax, `@Mapper`, backend loops, `@Environment` profiles, offline man pages, and the add-on/package ecosystem.
- **Game engines & studios**: Pixel 2D, Sprite2D, Pixel 3D, ASCII Animator / Ascii3D, Rune Studio, Model Studio, Voice Modeler, API Studio, and playable showcases (*The Last Light of Evergreen*, *Starfall*, *Neon Circuit*, *Jetpack Post*, *Tin Can Rodeo*, *Tidepool Chef*, and more).
- **WebAssembly & VectorMetal**: In-browser WASM compiler for Learn lessons, shared content-hashed runtimes, and WebGPU VectorMetal graphics.

_Favorite game or tool moment from the 0.3 series:_

## Guppie, SideMap Studio & native `.vect` builds (Dec 2026 · v0.4.0 – v0.4.1)

- **v0.4.0**: Introducing Guppie (GPU-focused game engine) and Guppie Pong with live renderer switching.
- **v0.4.1**: Dynamic Guppie scenes, Neon Circuit & Starfall on Guppie, SideMap Studio 2D level editor, and native `.vect` filesystem & document publishing APIs—powering this very blog!

_What surprised you most about dogfooding Vectrune to build its own blog?_

## What's next for Year 2

_Where Vectrune, Guppie, and the add-on ecosystem are headed next._
