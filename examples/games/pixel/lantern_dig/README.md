# Lantern Dig

A subterranean Dig Dug–style pixel arcade game built in Vectrune (`384x216`, 30fps, `type = pixel`).

Carve tunnels through layered earth strata, collect buried glowing relics and lantern oil flasks, and fire lantern flares to stun or banish cave beetles before your lantern burns out.

## Controls

- **Move & Dig:** `WASD` or Arrow keys (or 4-way thumbstick on touch devices)
- **Lantern Flare:** `Space` / Left Click / `FLARE` (`star` touch icon)
- **Pickaxe Swing:** `X` / Right Click / `pick` touch icon
- **Camp Shop:** `B`
- **Title Screen:** `T`
- **Pause / Mute / Fullscreen:** `P` / `M` / `F`

## Running & Testing

```sh
# Run logic tests
cargo run --bin vectrune -- test examples/games/pixel/lantern_dig

# Build standalone HTML cabinet
cargo run --bin vectrune -- examples/games/pixel/lantern_dig/site_shell.rune -o html > lantern_dig.html
```

## License

This game is licensed under the [Vectrune Games Source-Available License](../../LICENSE.txt).
