import { build } from 'esbuild';
import { readFile } from 'node:fs/promises';

const isMin = process.env.RUNE_MINIFY === '1';
const leafletLicense = (await readFile('node_modules/leaflet/LICENSE', 'utf8')).replace(/\r\n/g, '\n');

await build({
  entryPoints: ['src/index.ts'],
  bundle: true,
  minify: isMin,
  format: 'iife',
  globalName: '__RuneWeb',
  outfile: 'dist/rune-runtime.js',
  target: ['es2020'],
  loader: { '.css': 'text' },
  banner: { js: `/* Leaflet license:\n${leafletLicense}\n*/` },
});

console.log('Built dist/rune-runtime.js');

const staticMeshLicense = await readFile('vendor/staticmesh/LICENSE', 'utf8');
await build({
  entryPoints: ['src/staticmesh.ts'],
  bundle: true,
  minify: true,
  format: 'iife',
  globalName: '__RuneStaticMesh',
  outfile: 'dist/rune-staticmesh.js',
  target: ['es2020'],
  banner: { js: `/* StaticMesh license:\n${staticMeshLicense}\n*/` },
});
console.log('Built dist/rune-staticmesh.js');

// The embedded runner shares production expressions/actions; only browser effects differ.
const { resolve } = await import('node:path');
await build({
  entryPoints: ['src/testing/index.ts'],
  bundle: true,
  minify: isMin,
  format: 'iife',
  globalName: '__RuneWeb',
  outfile: 'dist/rune-logic-test.js',
  target: ['es2020'],
  plugins: [{
    name: 'logic-test-host',
    setup(builder) {
      builder.onResolve({ filter: /^\.\/(audio|effects)$/ }, () => ({
        path: resolve('src/testing/host.ts'),
      }));
    },
  }],
});
console.log('Built dist/rune-logic-test.js');

await build({
  entryPoints: ['src/pixel/index.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RunePixelRuntime', outfile: 'dist/rune-pixel.js', target: ['es2020'],
});
console.log('Built dist/rune-pixel.js');

await build({
  entryPoints: ['src/sprite2d/index.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RuneSprite2DRuntime', outfile: 'dist/rune-sprite2d.js', target: ['es2020'],
});
console.log('Built dist/rune-sprite2d.js');

await build({
  entryPoints: ['src/pixel3d/index.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RunePixel3DRuntime', outfile: 'dist/rune-pixel-3d.js', target: ['es2020'],
});
console.log('Built dist/rune-pixel-3d.js');

await build({
  entryPoints: ['src/pixel/native_audio.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RuneNativeAudio', outfile: 'dist/rune-native-audio.js', target: ['es2020'],
});
console.log('Built dist/rune-native-audio.js');

await build({
  entryPoints: ['src/guppie_audio.ts'], bundle: true, minify: isMin,
  format: 'iife', outfile: 'dist/rune-guppie-audio.js', target: ['es2020'],
});
console.log('Built dist/rune-guppie-audio.js');

await build({
  entryPoints: ['src/input/shared.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RuneSharedInput', outfile: 'dist/rune-shared-input.js', target: ['es2020'],
});
console.log('Built dist/rune-shared-input.js');

await build({
  entryPoints: ['src/ascii_audio.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RuneAsciiAudio', outfile: 'dist/rune-ascii-audio.js', target: ['es2020'],
});
console.log('Built dist/rune-ascii-audio.js');

await build({
  entryPoints: ['src/ascii_browser.ts'], bundle: true, minify: true,
  format: 'iife', globalName: '__RuneAsciiBrowser', outfile: 'dist/rune-ascii-browser.js', target: ['es2020'],
});
console.log('Built dist/rune-ascii-browser.js');

await build({
  entryPoints: ['src/vect.ts'], bundle: true, minify: isMin,
  format: 'iife', globalName: '__RuneVect', outfile: 'dist/rune-vect.js', target: ['es2020'],
});
console.log('Built dist/rune-vect.js');

await build({
  entryPoints: ['src/retro/rpg.js'],
  bundle: false,
  minifyWhitespace: isMin,
  minifySyntax: isMin,
  minifyIdentifiers: false,
  outfile: 'dist/rune-retro-rpg.js',
  target: ['es2020'],
});
console.log('Built dist/rune-retro-rpg.js');

await build({
  entryPoints: ['src/retro/gamepad.js'],
  bundle: false,
  minifyWhitespace: isMin,
  minifySyntax: isMin,
  minifyIdentifiers: false,
  outfile: 'dist/rune-retro-gamepad.js',
  target: ['es2020'],
});
console.log('Built dist/rune-retro-gamepad.js');

await build({
  entryPoints: ['src/retro/preview.js'],
  bundle: false,
  minifyWhitespace: isMin,
  minifySyntax: isMin,
  minifyIdentifiers: false,
  outfile: 'dist/rune-retro-preview.js',
  target: ['es2020'],
});
console.log('Built dist/rune-retro-preview.js');

await build({
  entryPoints: ['src/retro/cabinet.css'],
  bundle: false,
  minify: isMin,
  outfile: 'dist/rune-retro-cabinet.css',
});
console.log('Built dist/rune-retro-cabinet.css');
