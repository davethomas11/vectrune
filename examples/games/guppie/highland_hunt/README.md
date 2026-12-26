# Highland Hunt

A first-person medieval rabbit hunting game across rolling sunlit highland hills, targeting **Guppie (native & web)**.

This standalone game is licensed under the [Vectrune game license](../../LICENSE.txt).

## Features

- **True 3D Game Models (`@GameModel`)**:
  - Real glTF 2.0 `.glb` models (`rabbit.glb`, `rabbit_hop.glb`, `rabbit_ko.glb`, `longbow.glb` with archer hands, `arrow.glb`, `oak_tree.glb`, `pine_tree.glb`, `boulder.glb`, `watchtower.glb`, `camp_tent.glb`, `campfire.glb`, `chef.glb`, `feast_table.glb`, `dancer.glb`, `mountain_ring.glb`, `loch.glb`, `stone_arch.glb`, `wildflowers.glb`, `camp_fence.glb`, `roast_spit.glb`, `ember.glb`) compiled into Guppie's GPU-rasterized mesh pipeline for both native `wgpu` and browser WebGPU.
  - High-fidelity rolling grassy hills heightfield (`@GameModel/hills` with 4-wave terrain, analytic normals, world-space micro-detail, contact shadows, dynamic flickering campfire point light, gentle wind sway on trees/wildflowers, and highland atmospheric fog).
- **Medieval `@SampledVoice` & `@PCM` Soundtrack**:
  - Declarative `@PCM` instruments for **highland bagpipes** (chanter + harmonic drone), **medieval flute**, **plucked lute**, **bowed fiddle**, and **hunting horn**, plus a festive **Camp Feast** dance theme and shared `@AudioEffects` hall reverb and delay on both native and web.
- **First-person hunting & camp feast loop**:
  - Click **START HUNT** (or press **Enter**) to begin.
  - Move with **WASD**, look around with the **Mouse** (or **Arrow keys** / **Q/E**), and jump with **Space**.
  - Hold **Left Click** (or **F**) to draw your yew longbow (with a nocked arrow that visibly slides back on the bowstring) and release to loose a gravity-arcing arrow.
  - **Material-aware persistent arrows**: 12 arrows **stick** into rabbits, oak/pine trees, the camp tent, and the grassy hills, and **ricochet / bounce off** stone boulders, the watchtower, and the ancient stone arch — walk close to any landed or stuck arrow to pick it back up.
  - **Hunt, bag, and deliver**: Hopping rabbits animate mid-stride; hit rabbits tumble into a cross-eyed KO pose. Walk over KO'd rabbits to bag them, then return to the **Camp Chef** by the campfire to hand them over.
  - **Victory Camp Feast**: Once all 8 rabbits are delivered to the Chef, the camera orbits the sunlit highland camp as villagers dance around the feast table to festive medieval music.

## Run, export, and test

```sh
# Native GPU preview
vectrune examples/games/guppie/highland_hunt/highland_hunt.rune

# Browser WebGPU export
vectrune examples/games/guppie/highland_hunt/highland_hunt.rune -o html > highland-hunt.html

# Language-level logic tests
vectrune test examples/games/guppie/highland_hunt/highland_hunt.logic.test.rune --type logic
```
