"""Generate static machine-readable AI documentation artifacts at the site root.

Outputs:
  - /docs-index.json : Structured index of all library entries, fields, chapters, and guides.
  - /llms.txt        : Curated Markdown map of the 11 library chapters and 9 guides.
  - /llms-full.txt   : Concatenated Markdown reference for single-fetch ingestion.
"""
import json
from pathlib import Path
import re

from reference_inventory import ROOT


def _slug(value):
    return re.sub(r'[^a-z0-9]+', '-', value.lower()).strip('-')


def _full_url(site_url, path):
    origin = site_url.rstrip('/')
    if not path.startswith('/'):
        path = '/' + path
    return origin + path


def _normalize_guide(page, base, site_url):
    sections = []
    for section in page.get('sections', []):
        entry = {
            'id': _slug(section['title']),
            'title': section['title'],
            'paragraphs': list(section.get('paragraphs', [])),
        }
        if section.get('items'):
            entry['items'] = list(section['items'])
        if section.get('command'):
            entry['command'] = section['command']
        if section.get('source'):
            source_path = section['source']
            entry['source_path'] = source_path
            entry['source_code'] = (ROOT / source_path).read_text(encoding='utf-8')
        if section.get('links'):
            links = []
            for link in section['links']:
                href = base + link['route'] + '/' if 'route' in link else base.rstrip('/') + link['href']
                links.append({'label': link['label'], 'url': _full_url(site_url, href)})
            entry['links'] = links
        sections.append(entry)
    return {
        'route': page['route'],
        'label': page['label'],
        'title': page['title'],
        'description': page['description'],
        'url': _full_url(site_url, base + page['route'] + '/'),
        'sections': sections,
    }


def _normalize_entry(entry, category_map, base, site_url):
    docs_base = base + 'docs/'
    rel_url = docs_base + 'library/' + entry['category'] + '/#' + entry['id']
    canonical_url = _full_url(site_url, rel_url)
    fields = []
    for field in entry.get('fields', []):
        anchor = entry['id'] + '--' + _slug(field['name'])
        fields.append({
            'name': field['name'],
            'type': field['type'],
            'default': field['default'],
            'description': field['description'],
            'url': _full_url(site_url, docs_base + 'library/' + entry['category'] + '/#' + anchor),
        })
    record = {
        'id': entry['id'],
        'name': entry['name'],
        'aliases': list(entry.get('aliases', [])),
        'category': entry['category'],
        'category_title': category_map[entry['category']]['title'],
        'runtime': entry['runtime'],
        'signature': entry['signature'],
        'summary': entry['summary'],
        'parameters': list(entry.get('parameters', [])),
        'returns': entry.get('returns', ''),
        'errors': entry.get('errors', ''),
        'notes': list(entry.get('notes', [])),
        'fields': fields,
        'example': entry.get('example', ''),
        'sources': list(entry.get('sources', [])),
        'url': canonical_url,
    }
    if entry.get('help'):
        record['help'] = entry['help']
    return record


def build_docs_index_payload(catalog, guides, base='/', site_url='https://vectrune.com'):
    base = '/' + base.strip('/') + '/' if base.strip('/') else '/'
    docs_base = base + 'docs/'
    categories = catalog['categories']
    category_map = {category['id']: category for category in categories}
    raw_entries = catalog['entries']

    entries = [
        _normalize_entry(entry, category_map, base, site_url)
        for entry in sorted(raw_entries, key=lambda item: (item['category'], item['name'].casefold(), item['id']))
    ]
    field_count = sum(len(entry['fields']) for entry in entries)

    chapters = []
    for category in categories:
        count = sum(1 for entry in entries if entry['category'] == category['id'])
        chapters.append({
            'id': category['id'],
            'title': category['title'],
            'description': category['description'],
            'url': _full_url(site_url, docs_base + 'library/' + category['id'] + '/'),
            'entry_count': count,
        })

    normalized_guides = [_normalize_guide(page, base, site_url) for page in guides]

    return {
        'schema_version': 1,
        'site_url': site_url.rstrip('/'),
        'base': base,
        'docs_url': _full_url(site_url, docs_base),
        'counts': {
            'primary_entries': len(entries),
            'field_entries': field_count,
            'total_entries': len(entries) + field_count,
            'chapters': len(chapters),
            'guides': len(normalized_guides),
        },
        'coverage': dict(catalog.get('coverage', {})),
        'chapters': chapters,
        'entries': entries,
        'guides': normalized_guides,
    }


def render_llms_txt(payload):
    base = payload['base']
    site_url = payload['site_url']
    counts = payload['counts']
    lines = [
        '# Vectrune',
        '',
        '> Vectrune is a declarative structured-data language and runtime for REST/GraphQL/WebSocket APIs, Rune-Web UI apps, Pixel/3D games, ASCII animations, and CLI pipelines.',
        '',
        f'This alpha reference uses stable, unversioned URLs and covers {counts["total_entries"]} searchable entries ({counts["primary_entries"]} primary entries and {counts["field_entries"]} declaration fields) across {counts["chapters"]} library chapters and {counts["guides"]} guides.',
        '',
        'Runtime note: Native server functions and Rune-Web frontend commands execute in separate runtimes. Check each entry\'s `runtime` field before using it in a handler or browser action.',
        '',
        '## Machine-Readable Documentation',
        '',
        f'- [Structured Docs Index (JSON)]({_full_url(site_url, base + "docs-index.json")}): Complete machine-readable catalog of all {counts["total_entries"]} entries, fields, chapters, and guides.',
        f'- [Full Markdown Reference]({_full_url(site_url, base + "llms-full.txt")}): Concatenated single-fetch Markdown reference covering every chapter and guide.',
        f'- [A–Z Dictionary]({_full_url(site_url, base + "docs/index/")}): Alphabetical HTML index of all entries, fields, and aliases.',
        f'- [Coverage and Implementation]({_full_url(site_url, base + "docs/coverage/")}): How entries are derived from Rust, TypeScript, and CLI help sources.',
        '',
        '## Library Reference',
        '',
    ]
    for chapter in payload['chapters']:
        lines.append(f'- [{chapter["title"]}]({chapter["url"]}) ({chapter["entry_count"]} entries): {chapter["description"]}')
    lines.extend([
        '',
        '## Guides',
        '',
    ])
    for guide in payload['guides']:
        lines.append(f'- [{guide["label"]} — {guide["title"]}]({guide["url"]}): {guide["description"]}')
    lines.extend([
        '',
        '## Contributing',
        '',
        f'- [Build an add-on]({_full_url(site_url, base + "artifacts/authoring/")}): Build and test a Rune library, a native C ABI connector, or a package command, then publish it.',
        f'- [Add-on catalog]({_full_url(site_url, base + "artifacts/")}): Find Rune libraries and native connectors.',
        '- [CONTRIBUTING.md](https://github.com/davethomas11/vectrune/blob/main/CONTRIBUTING.md): Contribution and review guidelines.',
        '',
    ])
    return '\n'.join(lines)


def _md_escape_cell(value):
    return str(value).replace('|', '\\|').replace('\n', ' ')


def render_llms_full_txt(payload):
    counts = payload['counts']
    lines = [
        '# Vectrune Complete Reference Manual',
        '',
        f'> Canonical reference: {payload["docs_url"]}',
        f'> Machine-readable JSON index: {_full_url(payload["site_url"], payload["base"] + "docs-index.json")}',
        f'> Coverage: {counts["primary_entries"]} primary entries, {counts["field_entries"]} fields ({counts["total_entries"]} total) across {counts["chapters"]} chapters and {counts["guides"]} guides.',
        '',
        'Runtime matters: Native server functions and Rune-Web commands have separate interpreters. Each entry specifies its runtime.',
        '',
    ]

    entries_by_chapter = {}
    for entry in payload['entries']:
        entries_by_chapter.setdefault(entry['category'], []).append(entry)

    lines.append('---')
    lines.append('')
    lines.append('# Library Reference')
    lines.append('')

    for chapter in payload['chapters']:
        lines.append(f'## {chapter["title"]}')
        lines.append('')
        lines.append(f'{chapter["description"]}')
        lines.append(f'URL: {chapter["url"]}')
        lines.append('')
        chapter_entries = sorted(entries_by_chapter.get(chapter['id'], []), key=lambda item: item['name'].casefold())
        for entry in chapter_entries:
            lines.append(f'### `{entry["name"]}`')
            lines.append('')
            lines.append(f'- **URL:** {entry["url"]}')
            lines.append(f'- **Runtime:** {entry["runtime"]}')
            if entry['aliases']:
                aliases = ', '.join(f'`{alias}`' for alias in entry['aliases'])
                lines.append(f'- **Aliases:** {aliases}')
            lines.append('')
            lines.append('```rune')
            lines.append(entry['signature'])
            lines.append('```')
            lines.append('')
            lines.append(entry['summary'])
            lines.append('')
            if entry['parameters']:
                lines.append('**Parameters:**')
                for param in entry['parameters']:
                    lines.append(f'- `{param["name"]}`: {param["description"]}')
                lines.append('')
            if entry['returns']:
                lines.append(f'**Returns / effects:** {entry["returns"]}')
                lines.append('')
            if entry['errors']:
                lines.append(f'**Errors / edge cases:** {entry["errors"]}')
                lines.append('')
            if entry['fields']:
                lines.append('**Fields:**')
                lines.append('')
                lines.append('| Field | Type | Default | Meaning |')
                lines.append('| --- | --- | --- | --- |')
                for field in entry['fields']:
                    lines.append(
                        f'| `{_md_escape_cell(field["name"])}` | {_md_escape_cell(field["type"])} '
                        f'| `{_md_escape_cell(field["default"])}` | {_md_escape_cell(field["description"])} |'
                    )
                lines.append('')
            if entry['notes']:
                lines.append('**Notes:**')
                for note in entry['notes']:
                    lines.append(f'- {note}')
                lines.append('')
            if entry['example']:
                lines.append('**Example:**')
                lines.append('')
                lines.append('```rune')
                lines.append(entry['example'].rstrip())
                lines.append('```')
                lines.append('')
            if entry.get('help'):
                lines.append('**Command help:**')
                lines.append('')
                lines.append('```text')
                lines.append(entry['help'].rstrip())
                lines.append('```')
                lines.append('')
            if entry['sources']:
                lines.append('**Implementation:** ' + ', '.join(f'`{src}`' for src in entry['sources']))
                lines.append('')

    lines.append('---')
    lines.append('')
    lines.append('# Guides')
    lines.append('')

    for guide in payload['guides']:
        lines.append(f'## {guide["title"]}')
        lines.append('')
        lines.append(f'- **Label:** {guide["label"]}')
        lines.append(f'- **URL:** {guide["url"]}')
        lines.append('')
        lines.append(guide['description'])
        lines.append('')
        for section in guide['sections']:
            lines.append(f'### {section["title"]}')
            lines.append('')
            for paragraph in section.get('paragraphs', []):
                lines.append(paragraph)
                lines.append('')
            if section.get('items'):
                for item in section['items']:
                    lines.append(f'- {item}')
                lines.append('')
            if section.get('source_code'):
                lines.append(f'Source (`{section["source_path"]}`):')
                lines.append('')
                lines.append('```rune')
                lines.append(section['source_code'].rstrip())
                lines.append('```')
                lines.append('')
            if section.get('command'):
                lines.append('```sh')
                lines.append(section['command'].rstrip())
                lines.append('```')
                lines.append('')
            for link in section.get('links', []):
                lines.append(f'- [{link["label"]}]({link["url"]})')
            if section.get('links'):
                lines.append('')

    return '\n'.join(lines).rstrip() + '\n'


def write_ai_docs(destination, catalog, guides, base='/', site_url='https://vectrune.com'):
    destination = Path(destination)
    destination.mkdir(parents=True, exist_ok=True)
    payload = build_docs_index_payload(catalog, guides, base=base, site_url=site_url)
    (destination / 'docs-index.json').write_text(
        json.dumps(payload, ensure_ascii=False, separators=(',', ':')) + '\n',
        encoding='utf-8',
    )
    (destination / 'llms.txt').write_text(render_llms_txt(payload), encoding='utf-8')
    (destination / 'llms-full.txt').write_text(render_llms_full_txt(payload), encoding='utf-8')
    return payload
