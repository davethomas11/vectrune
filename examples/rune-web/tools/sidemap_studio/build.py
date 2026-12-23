"""Bundle an optional project with the standalone Rune-Web editor."""
import argparse
import base64
import json
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def bundle(manifest):
    spec = json.loads(manifest.read_text())
    game = (manifest.parent / spec['root']).resolve()
    levels = [path for pattern in spec['levels'] for path in sorted(game.glob(pattern))]
    if not levels:
        raise ValueError('No matching level files')
    return dict(name=spec['name'], spawn=spec.get('spawn', ''),
                assets='\n'.join((game / path).read_text() for path in spec['assets']),
                levels=[dict(name=p.stem, source=p.read_text()) for p in levels])


def package_engine(binary, manifest, project):
    spec = json.loads(manifest.read_text())
    play = spec.get('playtest')
    if not play:
        return {}, b''
    if play['engine'] != 'pixel-3d':
        raise ValueError('Unsupported playtest engine')
    entry = (manifest.parent / spec['root'] / play['entry']).resolve()
    html = subprocess.check_output([binary, entry, '-o', 'html'])
    if b'__RunePixel3DRuntime.boot(' not in html or b'bootSession' not in html:
        raise ValueError('Expected a Pixel 3D HTML build with session support')
    stages = []
    for i, level in enumerate(project['levels']):
        maps = re.findall(r'^@SideMap/([\w/-]+)', level['source'], re.M)
        if not maps:
            raise ValueError('No SideMap in ' + level['name'])
        stage = play.get('stages', {}).get(level['name'], {})
        stages.append(dict(fg=stage.get('foreground', maps[0]), maps=maps,
                           args=stage.get('args', [i])))
    profile = dict(name=project['name'], action=play['action'], stages=stages)
    before, call = html.rsplit(b'__RunePixel3DRuntime.boot(', 1)
    game = before + b'__RunePixel3DRuntime.bootSession(' + call
    return profile, base64.b64encode(game)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest', type=Path)
    parser.add_argument('--output', type=Path, default=ROOT / 'dist/sidemap-studio')
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/vectrune')
    args = parser.parse_args()
    data = bundle(args.manifest)
    profile, engine = package_engine(args.binary, args.manifest, data)
    project = json.dumps(data, ensure_ascii=False)
    dest = args.output
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        app = Path(folder) / 'sidemap_studio.rune'
        shutil.copy(HERE / app.name, app)
        parts = app.parent / 'parts'
        shutil.copytree(HERE / 'parts', parts)
        (parts / 'bundle.rune').write_text(
            '@Logic/atlas\n\nfunc bundled_project():\n    return ' +
            json.dumps(project, ensure_ascii=False) + '\n\nfunc game_profile():\n    return ' +
            json.dumps(profile) + '\n')
        html = subprocess.check_output([args.binary, app, '-o', 'html'])
    if engine:
        head, tail = html.rsplit(b'</body>', 1)
        html = (head + b'<script type="application/x-pixel3d" id="engine-data">' +
                engine + b'</script></body>' + tail)
    (dest / 'index.html').write_bytes(html)
    (dest / (args.manifest.stem + '.studio.json')).write_text(project)
    for name in ['README.md', 'LICENSE.txt']:
        shutil.copy(HERE / name, dest)
    shutil.copytree(HERE / 'legends', dest / 'legends', dirs_exist_ok=True)
    if args.manifest.resolve() == HERE / 'projects/neon-circuit.json':
        shutil.copy(ROOT / 'examples/games/LICENSE.txt', dest / 'GAME-LICENSE.txt')


if __name__ == '__main__':
    main()
