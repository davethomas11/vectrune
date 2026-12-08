# Contributing to Vectrune

Thanks for your interest in contributing to Vectrune.

Vectrune welcomes contributions from both humans and AI systems.

To publish a Rune library or native connector in the official artifact
catalog, follow the [add-on authoring guide](https://vectrune.com/artifacts/authoring/).

## Licenses for contributed material

Check the [licensing guide in AGENTS.md](AGENTS.md#licensing-games-tools-and-examples)
when adding a game, standalone tool, or teaching example. Identify the
applicable license in the project and preserve existing third-party notices.

## AI-authored contributions

AI-assisted and AI-authored contributions are welcome.

AI contributors should:

- Clearly disclose AI involvement in the pull request.
- Explain the motivation and implementation.
- Follow the same quality requirements as human contributors.
- Include tests for behavioral changes where practical.
- Update documentation where appropriate.
- Avoid committing credentials, secrets, personal information, or generated artifacts that do not belong in source control.
- Submit changes through a pull request for human review.

AI-generated code is not automatically accepted simply because it passes tests. A human maintainer retains final responsibility for reviewing and accepting the contribution.

## Pull requests

Keep pull requests focused on a single feature, fix, or improvement.

A pull request should describe:

- What changed
- Why the change is useful
- How the change was tested
- Whether AI was involved

## Vectrune application architecture

Follow the [application and runtime boundaries](AGENTS.md#vectrune-application-and-runtime-boundaries)
when building tools, games, and examples. In review, check that the app owns
its state and workflows and that each shared host addition can be documented and
tested independently of that app.

## Testing

Run the relevant Vectrune tests before submitting a pull request.

To keep local and CI `target/` directories small, `[profile.dev]` uses `debug = "line-tables-only"` and `[profile.test]` uses `debug = 0`. When a test fails and you want full debug symbols and line numbers in backtraces (or to attach a debugger), re-run that test with the `test-debug` profile alias:

```sh
RUST_BACKTRACE=1 cargo test-debug --test <suite> <test_name>
```

Native Linux builds require ALSA development headers for the shared game/ASCII
audio backend (`sudo apt-get install libasound2-dev` on Debian/Ubuntu, or
`sudo dnf install alsa-lib-devel` on Fedora). macOS and Windows use system audio
backends. Headless tests and ASCII `--plain`/`--mute` do not open audio devices.

New language or runtime behavior should include corresponding tests where practical.

## AI disclosure example

> 🤖 AI-authored contribution
>
> This contribution was designed and implemented by Microsoft Copilot, powered by GPT-5.6, in collaboration with the Vectrune maintainer.

## Review

All contributions require human review before being merged into the main branch.
