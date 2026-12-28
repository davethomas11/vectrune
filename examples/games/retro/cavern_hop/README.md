# Cavern Hop (Vectrune Retro Example)

A starter declarative retro platformer targeting both **NES** and **Sega Genesis**
from a single `.rune` source file (`@App type = retro`, `supported = [nes, genesis]`).

## Commands

```sh
vectrune retro check examples/games/retro/cavern_hop/cavern_hop.rune
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes -o cavern_hop.nes
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset genesis -o cavern_hop.bin
vectrune retro run cavern_hop.nes
```

## License

This standalone game example is covered by the Vectrune Games Source-Available
License ([`examples/games/LICENSE.txt`](../../LICENSE.txt)).
