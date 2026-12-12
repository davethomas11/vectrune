# Game engine practice projects

These original games use the [Vectrune game license](../LICENSE.txt). Each
is a self-contained Rune file, with no external art or packages. On teaching-site
builds with the browser compiler enabled, **Run edits** compiles the whole edited
file and restarts the game in the lesson. You can change the rules, controls,
visuals, and shell. Use the CLI for imports, external assets, and Ascii3D.

For the five browser projects, export the edited file and reload its HTML:

```sh
vectrune firefly-tap.rune -o html > firefly-tap.html
```

Use the corresponding filename for Moon Basket, Kite Courier, Beacon Garden,
or Comet Sweep. Lantern Maze is an Ascii3D terminal project. Press Q to exit
and rerun it after changing the source.

```sh
vectrune ascii run lantern-maze.rune
```
