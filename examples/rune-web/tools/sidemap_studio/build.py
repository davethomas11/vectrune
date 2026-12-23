"""Bundle an optional project with the standalone Rune-Web editor."""
import argparse
import base64
from html import escape
import json
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def read_manifest(binary, manifest):
    """Use Vectrune's data parser for both hosted and standalone projects."""
    document = json.loads(subprocess.check_output([binary, manifest, '-o', 'json']))
    project = document.get('SideMapProject')
    if not isinstance(project, dict) or not isinstance(project.get('files'), dict):
        raise ValueError(f'Expected @SideMapProject with a files object in {manifest}')
    files = project['files']
    for key in ('assets', 'levels'):
        if not isinstance(files.get(key), list) or not all(isinstance(p, str) for p in files[key]):
            raise ValueError(f'Expected files.{key} to be a list of paths in {manifest}')
    return {**project, 'playtest': document.get('Playtest')}


def bundle(manifest, spec):
    game = (manifest.parent / spec['root']).resolve()
    levels = [path for pattern in spec['files']['levels'] for path in sorted(game.glob(pattern))]
    if not levels:
        raise ValueError('No matching level files')
    return dict(name=spec['name'], spawn=spec.get('spawn', ''),
                assets='\n'.join((game / path).read_text() for path in spec['files']['assets']),
                levels=[dict(name=p.stem, source=p.read_text()) for p in levels])


def package_engine(binary, manifest, project, spec):
    play = spec['playtest']
    if not play:
        return {}, b''
    if play['engine'] != 'pixel-3d':
        raise ValueError('Unsupported playtest engine')
    entry = (manifest.parent / spec['root'] / play['entry']).resolve()
    html = subprocess.check_output([binary, entry, '-o', 'html'])
    if b'__RunePixel3DRuntime.boot(' not in html or b'bootSession' not in html:
        raise ValueError('Expected a Pixel 3D HTML build with session support')
    profile = stage_profile(project, play)
    before, call = html.rsplit(b'__RunePixel3DRuntime.boot(', 1)
    game = before + b'__RunePixel3DRuntime.bootSession(' + call
    return profile, base64.b64encode(game)


def stage_profile(project, play):
    stages = []
    for i, level in enumerate(project['levels']):
        maps = re.findall(r'^@SideMap/([\w/-]+)', level['source'], re.M)
        if not maps:
            raise ValueError('No SideMap in ' + level['name'])
        stage = play.get('stages', {}).get(level['name'], {})
        stages.append(dict(fg=stage.get('foreground', maps[0]), maps=maps,
                           args=stage.get('args', [i])))
    return dict(name=project['name'], action=play['action'], stages=stages)


def compile_editor(binary, project, profile, catalog='', flags=()):
    with tempfile.TemporaryDirectory() as folder:
        app = Path(folder) / 'sidemap_studio.rune'
        shutil.copy(HERE / app.name, app)
        parts = app.parent / 'parts'
        shutil.copytree(HERE / 'parts', parts)
        (parts / 'bundle.rune').write_text(
            '@Logic/atlas\n\nfunc bundled_project():\n    return ' +
            json.dumps(project, ensure_ascii=False) + '\n\nfunc game_profile():\n    return ' +
            json.dumps(profile) + '\n\nfunc hosted_catalog():\n    return ' +
            json.dumps(catalog) + '\n')
        return subprocess.check_output([binary, app, '-o', 'html', *flags])


def site_projects(binary):
    """Only manifests explicitly marked for publication enter the site."""
    projects = {}
    for path in sorted((HERE / 'projects').glob('*.rune')):
        spec = read_manifest(binary, path)
        if spec.get('site') is True:
            if not spec['playtest']:
                raise ValueError(f'Hosted project requires @Playtest in {path}')
            entry = (path.parent / spec['root'] / spec['playtest']['entry']).resolve(strict=True)
            if not re.fullmatch('[a-z0-9-]+', path.stem) or spec['playtest']['engine'] != 'pixel-3d':
                raise ValueError(f'Invalid hosted project {path}')
            projects[path.stem] = (path, entry)
    return projects


def build_hosted(binary, assets, base, flags, exports, publish):
    """Use the same compiler output as each standalone game, with sandbox startup."""
    dest = assets / 'tools/sidemap-studio'
    catalog = []
    tags = ['<link rel="license" href="../license.txt">', '<link rel="license" href="../../games/license.txt">']
    for slug, (manifest, html) in sorted(exports.items()):
        spec = read_manifest(binary, manifest)
        project = bundle(manifest, spec)
        if any(p['name'] == project['name'] for p in catalog):
            raise ValueError(f'Duplicate hosted project name in {manifest}')
        if html.count('<script data-pixel3d-game ') != 1:
            raise ValueError(f'{slug} needs shared Pixel 3D game resources')
        session = html.replace('<script data-pixel3d-game ', '<script data-pixel3d-game data-session ', 1)
        game = assets / 'games' / slug
        shell = publish(game, 'session', '.html', session.encode())
        url = f'{base}assets/games/{slug}/'
        profile = stage_profile(project, spec['playtest'])
        for level, stage in zip(project['levels'], profile['stages'], strict=True):
            body = json.dumps(level, ensure_ascii=False).encode()
            stage['source'] = url + publish(game, 'level', '.json', body)
            del level['source']
        source = publish(game, 'library', '.json', json.dumps(project, ensure_ascii=False).encode())
        profile.update(resource='engine-' + slug, source=url + source)
        catalog.append(profile)
        tags.append(f'<script type="application/x-pixel3d" id="engine-{slug}" data-src="{escape(url + shell)}"></script>')
    index = publish(dest, 'catalog', '.json', json.dumps(catalog, ensure_ascii=False).encode())
    html = compile_editor(binary, '', {}, f'{base}assets/tools/sidemap-studio/{index}', flags)
    head, tail = html.rsplit(b'</head>', 1)
    (dest / 'index.html').write_bytes(head + '\n'.join(tags).encode() + b'</head>' + tail)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest', type=Path)
    parser.add_argument('--output', type=Path, default=ROOT / 'dist/sidemap-studio')
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/vectrune')
    args = parser.parse_args()
    spec = read_manifest(args.binary, args.manifest)
    data = bundle(args.manifest, spec)
    profile, engine = package_engine(args.binary, args.manifest, data, spec)
    project = json.dumps(data, ensure_ascii=False)
    dest = args.output
    dest.mkdir(parents=True, exist_ok=True)
    html = compile_editor(args.binary, project, profile)
    if engine:
        head, tail = html.rsplit(b'</body>', 1)
        html = (head + b'<script type="application/x-pixel3d" id="engine-data">' +
                engine + b'</script></body>' + tail)
    (dest / 'index.html').write_bytes(html)
    (dest / (args.manifest.stem + '.studio.json')).write_text(project)
    for name in ['README.md', 'LICENSE.txt']:
        shutil.copy(HERE / name, dest)
    shutil.copytree(HERE / 'legends', dest / 'legends', dirs_exist_ok=True)
    game = (args.manifest.parent / spec['root']).resolve()
    if game.is_relative_to(ROOT / 'examples/games'):
        shutil.copy(ROOT / 'examples/games/LICENSE.txt', dest / 'GAME-LICENSE.txt')


if __name__ == '__main__':
    main()
