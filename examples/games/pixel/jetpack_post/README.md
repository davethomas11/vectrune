# Jetpack Post

**Jetpack Post** is an original Pixel 2D side-scrolling sky-courier arcade game built in Vectrune (`384x216`, 30fps).

## Gameplay

- Hold thrust (`Space`, `ArrowUp`, `W`, left mouse button, or **tap and hold anywhere on screen** on touch devices) to fire your jetpack upward; release to glide down.
- Thread past storm clouds, floating windmills, and brass airships.
- Fly through golden rings (`+50`) and drop into glowing rooftop mail chutes (`+100`) to complete your route and earn coins.
- Visit the **Hangar Shop** (`B`) to unlock new courier jetpacks (`BRASS`, `FALCON`, and `COMET`), each with its own flight perk.

## Running & Testing

```sh
cargo run --bin vectrune -- test examples/games/pixel/jetpack_post
cargo run --bin vectrune -- examples/games/pixel/jetpack_post/site_shell.rune -o html > /dev/null
```

## License

This game is licensed under the [Vectrune Games Source-Available License](../../LICENSE.txt).
