"""Build every teaching-site route and locale for static hosting.

    python3 teaching_website/build_site.py --binary target/release/vectrune --output _site
"""
import argparse
from functools import partial
from hashlib import sha256
from html import escape
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile
from artifacts_metadata import ARTIFACTS, GENERATED_IMPORT, read_catalog, render_catalog
from practice_exports import BROWSER_ENGINES, export_settings, wrap_payloads
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo
from release_metadata import sync_release

SITE = Path(__file__).resolve().parent
LOCALES = [("en_us", ""), ("es", "es"), ("fr", "fr")]


def localized_urls(route, base, site_url):
    urls = {
        locale.partition("_")[0]: f"{site_url.rstrip('/')}{base}{folder + '/' if folder else ''}{route}/"
        for locale, folder in LOCALES
    }
    return {**urls, "x-default": urls["en"]}


def add_artifact_seo(html, route, locale, base, site_url):
    urls = localized_urls(route, base, site_url)
    canonical = escape(urls[locale.partition("_")[0]], quote=True)
    head, separator, body = html.partition("</head>")
    head = re.sub(
        r'(<meta (?:property="og:image"|name="twitter:image") content=")(/[^"]*)(">)',
        lambda match: match[1] + escape(site_url.rstrip("/"), quote=True) + match[2] + match[3],
        head,
    )
    alternates = "".join(
        f'<link rel="alternate" hreflang="{lang}" href="{escape(url, quote=True)}">'
        for lang, url in urls.items()
    )
    return head + f'<link rel="canonical" href="{canonical}"><meta property="og:url" content="{canonical}">' + alternates + separator + body


def write_artifact_sitemaps(destination, artifact_routes, base, site_url):
    origin = site_url.rstrip("/") + base
    xml = '<?xml version="1.0" encoding="UTF-8"?>\n'
    namespace = 'xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"'
    entries = []
    for route in artifact_routes:
        urls = localized_urls(route, base, site_url)
        alternates = "".join(
            f'<xhtml:link rel="alternate" hreflang="{lang}" href="{escape(url, quote=True)}"/>'
            for lang, url in urls.items()
        )
        entries.extend(
            f"<url><loc>{escape(url)}</loc>{alternates}</url>\n"
            for lang, url in urls.items() if lang != "x-default"
        )
    (destination / "artifacts/sitemap.xml").write_text(
        xml + f'<urlset {namespace} xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + "".join(entries) + "</urlset>\n", encoding="utf-8",
    )
    sitemaps = ["artifacts/sitemap.xml", "docs/sitemap.xml"]
    if (destination / "blog/sitemap.xml").is_file():
        sitemaps.append("blog/sitemap.xml")
    (destination / "sitemap.xml").write_text(
        xml + f"<sitemapindex {namespace}>\n"
        + "".join(f"<sitemap><loc>{escape(origin + path)}</loc></sitemap>\n" for path in sitemaps)
        + "</sitemapindex>\n", encoding="utf-8",
    )
    (destination / "robots.txt").write_text(f"Sitemap: {origin}sitemap.xml\n", encoding="utf-8")


def check_compiler(binary):
    try:
        release_version, _ = sync_release()
    except (KeyError, OSError, ValueError) as error:
        raise RuntimeError(str(error)) from error
    minimum = tuple(map(int, release_version.split(".")))
    result = subprocess.run([str(binary), "--version"], capture_output=True, text=True, check=True)
    version = re.search(r'\b(\d+)\.(\d+)\.(\d+)\b', result.stdout)
    if not version or tuple(map(int, version.groups())) < minimum:
        raise RuntimeError(
            f"{binary} embeds an older browser runtime ({result.stdout.strip()}). "
            f"This site requires Vectrune {release_version} or newer. "
            "Omit --binary to build the compiler from this checkout; "
            "do not use an older Homebrew binary to render the updated teaching templates."
        )
    help_text = subprocess.run([str(binary), "--help"], capture_output=True, text=True, check=True).stdout
    if any(flag not in help_text for flag in ("--runtime-dir", "--runtime-url", "--preview-map", "--game-bundles")):
        raise RuntimeError(
            f"{binary} does not support shared Rune-Web runtime and preview exports. "
            "Omit --binary to build the compiler from this checkout."
        )


def workspace_compiler():
    root = SITE.parent
    subprocess.run(["npm", "run", "build"], cwd=root / "runtime/rune-web", check=True)
    subprocess.run(["cargo", "build", "--bin", "vectrune"], cwd=root, check=True)
    return root / "target/debug/vectrune"


def routes():
    """Use the actual navigation cases as the inventory, including aliases."""
    layout = (SITE / "parts/components/layout.rune").read_text(encoding="utf-8")
    return sorted(set(re.findall(r'^\s*"([\w/-]+)"\s*->', layout, re.MULTILINE)))


def write_hashed_asset(directory, stem, suffix, body):
    filename = f"{stem}.{sha256(body).hexdigest()}{suffix}"
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / filename
    if not path.is_file() or path.read_bytes() != body:
        with tempfile.TemporaryDirectory(dir=directory) as staging:
            pending = Path(staging) / filename
            pending.write_bytes(body)
            pending.replace(path)
    return filename


def build_previews(binary, assets, base):
    sources = {
        (file.parent / relative.strip()).resolve(strict=True)
        for file in (SITE / "parts").rglob("*.rune")
        for relative in re.findall(r'\{preview ([^{}\n]+)\}', file.read_text(encoding="utf-8"))
    }
    previews = {}
    for source in sorted(sources):
        html = subprocess.check_output([
            binary, str(source), "-o", "html", "--runtime-dir", str(assets / "runtime"),
            "--runtime-url", f"{base}assets/runtime/",
        ])
        filename = write_hashed_asset(assets / "previews", source.stem, ".html", html)
        previews[str(source)] = f"/assets/previews/{filename}"
    return previews


def build_engine_practice(binary, assets, runtime_flags, browser_compiler):
    output = assets / "practice"
    output.mkdir(parents=True, exist_ok=True)
    compiler = None
    if browser_compiler:
        compiler = write_hashed_asset(output, "compiler", ".wasm", Path(browser_compiler).read_bytes())
    sources = SITE.parent / "examples/games/engine_practice"
    for source in sorted(sources.glob("*.rune")):
        shutil.copyfile(source, output / source.name)
        settings = export_settings(source)
        if compiler and source.stem in BROWSER_ENGINES:
            settings.update(compiler=compiler, engine=BROWSER_ENGINES[source.stem])
        (output / f"{source.stem}.json").write_text(json.dumps(settings), encoding="utf-8")
        if source.stem == "lantern-maze":
            # This example uses the native Ascii3D renderer.
            continue
        result = subprocess.run(
            [binary, str(source), "-o", "html", *runtime_flags],
            capture_output=True, text=True, encoding="utf-8",
        )
        if result.returncode:
            raise RuntimeError(f"Could not export {source.name}: {result.stderr.strip()}")
        html = wrap_payloads(result.stdout, settings).replace(
            "</head>", '<link rel="license" href="../games/license.txt"></head>', 1,
        )
        (output / f"{source.stem}.html").write_text(html, encoding="utf-8")


def share_shell_assets(html, assets, style_url):
    """Share the stylesheet of the site's fixed Rune-Web page and its locale data."""
    head, separator, body = html.partition("</head>")
    style = re.search(r'<style>(.*?)</style>', head, re.S)
    if style is None:
        raise RuntimeError("Teaching shell is missing its compiled stylesheet")
    if style_url is None:
        # Every route and locale is rendered through the same @Page and @Style.
        # Keep the compiler's cascade order from the first page for the whole build.
        filename = write_hashed_asset(assets / "shell", "teaching", ".css", style[1].encode())
        style_url = f"/assets/shell/{filename}"
    head = head[:style.start()] + f'<link rel="stylesheet" href="{style_url}">' + head[style.end():]

    boot = body.index("\n__RuneWeb.boot({")
    inline_script = body.rindex("<script>", 0, boot)
    inline_end = body.index("</script>", boot)
    match = re.search(r'^  i18nData: (.+),$', body[boot:inline_end], re.M)
    if match is None:
        raise RuntimeError("Teaching shell is missing its compiled locale data")
    identifier = "__runeWebExportLocale"
    filename = write_hashed_asset(
        assets / "shell", "locale", ".js", f"const {identifier} = {match[1]};\n".encode(),
    )
    body = body[:boot + match.start(1)] + identifier + body[boot + match.end(1):]
    body = body[:inline_script] + f'<script src="/assets/shell/{filename}"></script>\n' + body[inline_script:]
    return head + separator + body, style_url


def starfall_web_app(html, directory):
    """Give the standalone game a Home Screen launch with no browser chrome."""
    html = re.sub(r'''<link\b[^>]*\brel=["']apple-touch-icon["'][^>]*>\s*''', '', html, flags=re.IGNORECASE)
    manifest = {
        "id": "./", "name": "Starfall Protocol", "short_name": "Starfall",
        "start_url": "./index.html?launch=homescreen", "scope": "./",
        "display": "fullscreen", "display_override": ["fullscreen", "standalone"],
        "orientation": "landscape", "theme_color": "#080d1b", "background_color": "#080d1b",
        "icons": [{"src": "../../rune-logo.png", "sizes": "1024x1024", "type": "image/png", "purpose": "any"}],
    }
    (directory / 'manifest.webmanifest').write_text(json.dumps(manifest, indent=2) + '\n', encoding='utf-8')
    metadata = '''<link rel="manifest" href="./manifest.webmanifest">
<link rel="apple-touch-icon" href="../../rune-logo.png">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-title" content="Starfall">
<meta name="apple-mobile-web-app-status-bar-style" content="black">
<meta name="theme-color" content="#080d1b">
'''
    return html.replace('</head>', metadata + '</head>', 1)


def build_site(destination, binary, base="/", selected_routes=None, site_url="https://vectrune.com", browser_compiler=None):
    destination = Path(destination).resolve()
    binary = str(Path(binary).resolve())
    check_compiler(binary)
    if (SITE / "vectrune.lock").exists() and not (SITE / ".vectrune/packages").exists():
        subprocess.run([binary, "deps", "install", "--locked", "--project", str(SITE)], check=True)
    try:
        catalog_json, catalog_view = render_catalog(read_catalog())
    except (KeyError, OSError, ValueError) as error:
        raise RuntimeError(str(error)) from error
    base = "/" + base.strip("/") + "/" if base.strip("/") else "/"
    navigation = routes()
    requested = selected_routes if selected_routes is not None else navigation
    inventory = [route for route in requested if route != 'docs' and not route.startswith('docs/')]
    artifact_routes = [route for route in inventory if route == "artifacts" or route.startswith("artifacts/")]
    assets = destination / "assets"
    runtime_flags = ["--runtime-dir", str(assets / "runtime"), "--runtime-url", f"{base}assets/runtime/"]
    chunks = assets / "routes"
    chunks.mkdir(parents=True, exist_ok=True)
    # Chunk export writes <route>.json; nested docs routes need parent folders.
    for route in navigation:
        (chunks / route).parent.mkdir(parents=True, exist_ok=True)
    source = (SITE / "teaching.rune").read_text(encoding="utf-8")
    # Render from this build's entries even if a local native preview module exists.
    source = source.replace(GENERATED_IMPORT + "\n", "", 1) + "\n" + catalog_view
    with tempfile.NamedTemporaryFile(dir=SITE, suffix=".rune", delete=False) as file:
        temporary = Path(file.name)
    preview_map = temporary.with_suffix(".previews.json")
    style_url = None
    try:
        preview_map.write_text(json.dumps(build_previews(binary, assets, base)), encoding="utf-8")
        for locale, folder in LOCALES:
            temporary.write_text(source.replace("locale = en_us", f"locale = {locale}"), encoding="utf-8")
            for route in dict.fromkeys(["home", *inventory]):
                prefix = f"/{folder}" if folder else ""
                request = prefix + (f"/{route}" if route != "home" else "/")
                command = [binary, str(temporary), "-o", "html", "--path", request, *runtime_flags,
                           "--preview-map", str(preview_map)]
                if route == "home":
                    command += ["--chunks-dir", str(chunks)]
                result = subprocess.run(
                    command,
                    capture_output=True, text=True, encoding="utf-8", check=True,
                )
                if route == "home" and (
                    f'"header":"{base}assets/runtime/vectormetal.' not in result.stdout
                    or 'data-vectormetal-canvas' not in result.stdout
                    or 'data-vectormetal-fallback' not in result.stdout
                ):
                    raise RuntimeError(f"{binary} did not compile the teaching site's VectorMetal hero. "
                                       "Build the compiler from this checkout (omit --binary).")
                output = destination / folder / (route if route != "home" else "")
                output.mkdir(parents=True, exist_ok=True)
                html, style_url = share_shell_assets(result.stdout, assets, style_url)
                if base != "/":
                    html = re.sub(r'(src|content)="(/assets/[^\"]*)"', lambda match: match[1] + '="' + base.rstrip('/') + match[2] + '"', html)
                    html = re.sub(r'href="(/(?!/)[^"]*)"', lambda match: 'href="' + (match[1] if match[1].startswith(base) else base.rstrip('/') + match[1]) + '"', html)
                    html = html.replace("<head>", f'<head><meta name="rune-base-path" content="{base}">', 1)
                if route in artifact_routes:
                    html = add_artifact_seo(html, route, locale, base, site_url)
                (output / "index.html").write_text(html, encoding="utf-8")
    finally:
        temporary.unlink(missing_ok=True)
        preview_map.unlink(missing_ok=True)
    for pattern in ["*.js", "*.css", "*.png", "*.ico"]:
        for asset in SITE.glob(pattern):
            shutil.copyfile(asset, assets / asset.name)
    shutil.copyfile(SITE / "guppie-pie.svg", assets / "guppie-pie.svg")
    for name in ["favicon.ico", "favicon.png"]:
        if (SITE / name).exists():
            shutil.copyfile(SITE / name, destination / name)
    # A stable same-origin game URL preserves localStorage across locale changes
    # and reloads; data-URI previews have opaque origins and cannot do that.
    games = assets / "games"
    games.mkdir(parents=True, exist_ok=True)
    game_runtime_flags = ["--runtime-dir", str(assets / "runtime"), "--runtime-url", f"{base}assets/runtime/"]
    shutil.copyfile(SITE.parent / "examples/games/LICENSE.txt", games / "license.txt")
    studio = runpy.run_path(str(SITE.parent / "examples/rune-web/tools/sidemap_studio/build.py"))
    projects = studio["site_projects"](binary)
    project_exports = {}
    game_entries = [("cavern-hop", "retro/cavern_hop/cavern_hop.rune"),
                        ("guppie-pong", "guppie/pong/pong.rune"),
                        ("highland-hunt", "guppie/highland_hunt/highland_hunt.rune"),
                        ("vectraiders", "rune-web/space_invaders/space_invaders.rune"),
                        ("vectworms", "rune-web/vectworms/vectworms.rune"),
                        ("tic-tac-toe", "rune-web/tic_tac_toe/tic_tac_toe.rune"),
                        ("monster-city", "pixel/monster_city/site_shell.rune"),
                        ("jetpack-post", "pixel/jetpack_post/site_shell.rune"),
                        ("tin-can-rodeo", "pixel/tin_can_rodeo/site_shell.rune"),
                        ("tidepool-chef", "pixel/tidepool_chef/site_shell.rune"),
                        ("vect-breach", "pixel-3d/vect_breach/site_shell.rune"),
                        ("rune-crypt", "pixel-3d/rune_crypt/rune_crypt.rune"),
                        ("skybound-2", "pixel-3d/skybound_2/skybound_2.rune"),
                        ("starfall", "pixel-3d/starfall/starfall.rune"),
                        ("marble-run", "pixel-3d/marble_run/marble_run.rune"),
                        ("dog-walker", "pixel-3d/dog_walker/dog_walker.rune"),
                        ("neon-circuit", "pixel-3d/neon_circuit/neon_circuit.rune"),
                        ("glowtide-aquarium", "pixel-3d/idle_aquarium/idle_aquarium.rune"),
                        ("star-viper", "sprite2d/star_viper/star_viper.rune"),
                        ("evergreen", "sprite2d/evergreen/evergreen.rune")]
    for slug, (_, entry) in projects.items():
        if slug not in dict(game_entries):
            game_entries.append((slug, entry.relative_to(SITE.parent / "examples/games")))
    for slug, entry in game_entries:
        game = games / slug
        game.mkdir(parents=True, exist_ok=True)
        options = ([*game_runtime_flags, "--show-web-fallback", "--show-alternate-renders"]
                   if slug in {"guppie-pong", "highland-hunt"} else game_runtime_flags)
        if slug in projects:
            if (SITE.parent / "examples/games" / entry).resolve() != projects[slug][1]:
                raise ValueError(f"SideMap project conflicts with game {slug}")
            options = [*options, "--game-bundles"]
        result = subprocess.run(
            [binary, str(SITE.parent / "examples/games" / entry), "-o", "html", *options],
            capture_output=True, text=True, encoding="utf-8", check=True,
        )
        if slug == "guppie-pong" and not all(f"Use {name}" in result.stdout for name in ("Canvas 2D", "ascii", "gpu3d", "pixel", "pixel3d")):
            raise RuntimeError(f"{binary} did not compile Guppie Pong's renderer switches.")
        if slug == "highland-hunt" and not all(f"Use {name}" in result.stdout for name in ("Canvas 2D", "ascii", "pixel", "pixel3d", "sprite2d")):
            raise RuntimeError(f"{binary} did not compile Highland Hunt's renderer switches.")
        if slug in projects:
            project_exports[slug] = (projects[slug][0], result.stdout)
        elif slug not in {"cavern-hop", "guppie-pong", "highland-hunt", "vectraiders", "vectworms", "tic-tac-toe"} and not re.search(r'"controls"\s*:\s*\{', result.stdout):
            raise RuntimeError(f"{binary} did not compile {slug}'s @Controls profile. "
                               "Build the compiler from this checkout (omit --binary).")
        html = starfall_web_app(result.stdout, game) if slug == 'starfall' else result.stdout
        head, head_end, body = html.partition('</head>')
        head = re.sub(r'''<link\b[^>]*\srel=["'](?:shortcut )?icon["'][^>]*>\s*''', '', head, flags=re.IGNORECASE)
        html = (head + '<link rel="icon" type="image/png" href="../../rune-logo-small.png">\n'
                '<link rel="license" href="../license.txt">\n'
                '<link rel="stylesheet" href="../../game-controls.css?v=2">' + head_end + body)
        if slug in {'neon-circuit', 'marble-run', 'dog-walker'}:
            html = html.replace('</body>', '<script src="../../mobile-game-rotation.js?v=1"></script></body>', 1)
        (game / "index.html").write_text(html, encoding="utf-8")
    ascii_demos = assets / "ascii"
    ascii_demos.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(SITE.parent / "LICENSE", ascii_demos / "license.txt")
    for slug in ("starfield", "aquarium", "observatory", "meteors"):
        demo = ascii_demos / slug
        demo.mkdir(exist_ok=True)
        source = SITE.parent / "examples/ascii" / f"{slug}.rune"
        result = subprocess.run(
            [binary, str(source), "-o", "html", *game_runtime_flags],
            capture_output=True, text=True, encoding="utf-8",
        )
        if result.returncode:
            raise RuntimeError(f"Could not export ASCII demo {slug}: {result.stderr.strip()}")
        license_url = "../../games/license.txt" if slug == "meteors" else "../license.txt"
        html = result.stdout.replace(
            "</head>",
            f'<link rel="icon" href="../../rune-logo-small.png"><link rel="license" href="{license_url}"></head>',
            1,
        )
        (demo / "index.html").write_text(html, encoding="utf-8")
    build_engine_practice(binary, assets, game_runtime_flags, browser_compiler)
    tools = assets / "tools"
    tools.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(SITE.parent / "tools/LICENSE.txt", tools / "license.txt")
    studio["build_hosted"](binary, assets, base, game_runtime_flags, project_exports, write_hashed_asset)
    for slug, entry in [("rune-studio", "studio/rune_studio.rune"),
                        ("model-studio", "model_studio/model_studio.rune"),
                        ("voice-modeler", "voice_modeler/voice_modeler.rune"),
                        ("api-studio", "api_studio/api_studio.rune")]:
        tool = tools / slug
        tool.mkdir(parents=True, exist_ok=True)
        result = subprocess.run([binary, str(SITE.parent / "examples/rune-web/tools" / entry), "-o", "html", *game_runtime_flags], capture_output=True, text=True, encoding="utf-8", check=True)
        html = result.stdout.replace('</head>', '<link rel="license" href="../license.txt"></head>', 1)
        (tool / "index.html").write_text(html, encoding="utf-8")
    legacy_voice = tools / "voice-studio"
    legacy_voice.mkdir(exist_ok=True)
    (legacy_voice / "index.html").write_text(
        '<!doctype html><html lang="en"><head><meta charset="utf-8">'
        '<title>Voice Modeler</title>'
        '<meta http-equiv="refresh" content="0; url=../voice-modeler/index.html">'
        '<link rel="canonical" href="../voice-modeler/index.html"></head>'
        '<body><a href="../voice-modeler/index.html">Open Voice Modeler</a></body></html>\n',
        encoding="utf-8",
    )
    from build_developer_starter import archive
    developer = assets / 'content/developer'
    developer.mkdir(parents=True, exist_ok=True)
    (developer / 'starter.zip').write_bytes(archive())
    shutil.copyfile(SITE / "content/quickstart/app.rune", assets / "first-api.rune")
    (assets / 'content/quickstart').mkdir(parents=True, exist_ok=True)
    shutil.copyfile(SITE / 'content/quickstart/app.rune', assets / 'content/quickstart/app.rune')
    if (SITE / "pkg").exists():
        shutil.copytree(SITE / "pkg", assets / "pkg", dirs_exist_ok=True)
    catalog = destination / "artifacts"
    catalog.mkdir(exist_ok=True)
    (catalog / "index.json").write_text(catalog_json, encoding="utf-8")
    for name in ("index-v1.schema.json", "protocol.md"):
        shutil.copyfile(ARTIFACTS / name, catalog / name)
    shutil.copyfile(SITE.parent / "examples/packages/print-message/vectrune.toml", catalog / "print-message.toml")
    echo = SITE.parent / "examples/packages/native-echo"
    with ZipFile(catalog / "native-echo.zip", "w") as archive:
        sources = {name: echo / name for name in (
            "Cargo.toml", "README.md", "consumer/app.rune", "src/lib.rs", "tool.rune", "vectrune.toml",
        )}
        sources["LICENSE"] = SITE.parent / "LICENSE"
        sources["v1.h"] = SITE.parent / "native/extensions/v1.h"
        for name, source in sorted(sources.items()):
            archive.writestr(ZipInfo(f"native-echo/{name}"), source.read_bytes(), ZIP_DEFLATED)
    shutil.copyfile(destination / "index.html", destination / "404.html")
    (destination / ".nojekyll").touch()
    from build_api_docs import build_docs
    docs_selected = None if selected_routes is None else [route for route in selected_routes if route == 'docs' or route.startswith('docs/')]
    docs_routes = build_docs(destination, binary, base, site_url, docs_selected)
    if selected_routes is None or any(route == "blog" or route.startswith("blog/") for route in selected_routes):
        build_blog(destination, binary, base, site_url)
    if artifact_routes:
        write_artifact_sitemaps(destination, artifact_routes, base, site_url)
    manifest = {"locales": [folder for _, folder in LOCALES], "routes": list(dict.fromkeys(["home", *inventory, *docs_routes]))}
    (destination / "routes.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def locate_blog_builder():
    """Find build.vect from the locked vectrune-blog add-on (or sibling checkout)."""
    packages_dir = SITE / ".vectrune/packages"
    if packages_dir.is_dir():
        for manifest in sorted(packages_dir.glob("*/vectrune.toml")):
            try:
                text = manifest.read_text(encoding="utf-8")
            except OSError:
                continue
            if 'name = "vectrune-blog"' in text and (manifest.parent / "build.vect").is_file():
                return manifest.parent / "build.vect"
    sibling = SITE.parent.parent / "vectrune-blog/build.vect"
    if sibling.is_file():
        return sibling
    return None


def build_blog(destination, binary, base, site_url):
    """Build the mounted vectrune-blog subtree into <destination>/blog."""
    blog_dir = SITE / "blog"
    site_rune = blog_dir / "site.rune"
    posts_dir = blog_dir / "posts"
    builder = locate_blog_builder()
    if not site_rune.is_file() or not posts_dir.is_dir() or builder is None:
        return False
    origin = site_url.rstrip("/") + base
    blog_url = origin + "blog/"
    source = site_rune.read_text(encoding="utf-8")
    replacements = {
        "url": blog_url,
        "home_url": base,
        "output": "blog",
        "posts_dir": str(posts_dir.resolve()).replace("\\", "/"),
    }
    for key, value in replacements.items():
        source = re.sub(
            rf"(?m)^({re.escape(key)}\s*=\s*).*$",
            lambda match, val=value: match.group(1) + val,
            source,
            count=1,
        )
    with tempfile.TemporaryDirectory() as staging:
        stage = Path(staging)
        shutil.copyfile(builder, stage / "build.vect")
        (stage / "site.rune").write_text(source, encoding="utf-8")
        subprocess.run([str(binary), str(stage / "build.vect")], check=True)
        target = destination / "blog"
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(stage / "blog", target)
        media_dir = blog_dir / "media"
        if media_dir.is_dir():
            shutil.copytree(media_dir, target / "media", dirs_exist_ok=True)
    return True


def serve_site(destination, port, base="/"):
    """Preview the generated routes with the same 404 fallback as Pages."""
    prefix = '/' + base.strip('/') if base.strip('/') else ''

    class Handler(SimpleHTTPRequestHandler):
        def translate_path(self, path):
            if prefix and (path == prefix or path.startswith(prefix + '/')):
                path = path[len(prefix):] or '/'
            return super().translate_path(path)

        def send_error(self, code, message=None, explain=None):
            if code != 404:
                return super().send_error(code, message, explain)
            body = (Path(self.directory) / '404.html').read_bytes()
            self.send_response(404)
            self.send_header('Content-Type', 'text/html; charset=utf-8')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            if self.command != 'HEAD':
                self.wfile.write(body)

    server = ThreadingHTTPServer(('127.0.0.1', port), partial(Handler, directory=str(Path(destination).resolve())))
    print(f"Preview: http://127.0.0.1:{server.server_port}{prefix}/", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", help="Use a compiler at least as new as release.json; otherwise build this checkout")
    parser.add_argument("--output", required=True)
    parser.add_argument("--base", default="/")
    parser.add_argument("--site-url", default="https://vectrune.com", help="Public site origin for canonical URLs and sitemaps")
    parser.add_argument("--browser-compiler", type=Path, help="Publish the browser compiler built for wasm32-unknown-unknown")
    parser.add_argument("--serve", action="store_true", help="Serve the generated site on localhost")
    parser.add_argument("--port", type=int, default=8000)
    args = parser.parse_args()
    try:
        binary = args.binary or workspace_compiler()
        manifest = build_site(args.output, binary, args.base, site_url=args.site_url, browser_compiler=args.browser_compiler)
    except (RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(2, str(error) + "\n")
    print(f"Rendered {len(manifest['routes'])} routes in {len(LOCALES)} locales to {args.output}")
    if args.serve:
        serve_site(args.output, args.port, args.base)
