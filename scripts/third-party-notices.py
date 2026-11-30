#!/usr/bin/env python3
"""Keeps THIRD_PARTY_NOTICES true to Cargo.lock's all-target dependency graph.

    python3 scripts/third-party-notices.py          rewrites it
    python3 scripts/third-party-notices.py --check  exits 1, naming what differs, if stale

An entry whose package and version are still locked is kept as it is, with its resolved
features refreshed: entries hold notices audited by hand (embedded notices, two-face's
syntax definitions). A newly locked package gets its root license texts from the cached
source and the copyright lines found elsewhere in it; read those, and add any embedded
notice they point to by hand. Entries for what is not a crate (the npm dictionary) stay after
the entry they follow.
"""
import hashlib
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NOTICES = os.path.join(ROOT, 'THIRD_PARTY_NOTICES')
SEP = '=' * 72
FEATURES = 'Resolved features (all targets): '
LICENSE_FILE = re.compile(r'(licen[cs]e|copying|copyright|unlicense|notice)', re.I)
COPYRIGHT = re.compile(r'copyright\s*(\(c\)|©|\d{4})', re.I)
TEXT_SUFFIXES = ('.rs', '.c', '.h', '.cc', '.S', '.s', '.pl', '.xml', '.toml', '.md', '.txt', '.in')

HEADER = """THIRD-PARTY NOTICES

Inventory of the {packages} packages in the Cargo.lock all-target dependency graph, with
{texts} license texts, kept by scripts/third-party-notices.py from `cargo metadata`; Git
history has when each joined. Root license texts and embedded notices are reproduced below.
Some are built for other platforms only (macOS's core-foundation and security-framework,
Windows' schannel and windows-* crates, wasi). version_check, autocfg, cc,
find-msvc-tools, pkg-config and shlex are build dependencies, not evidence of runtime shipment.
onig_sys compiles the Oniguruma C library it bundles into the binary: its COPYING follows the
crate's own license. ring compiles C and assembly derived from BoringSSL and OpenSSL into the
binary, under its LICENSE-BoringSSL and LICENSE-other-bits. two-face embeds bat's syntax
definitions: the licenses its acknowledgement listing gives for them follow its own.
image's JPEG encoder derives from the Independent JPEG Group's libjpeg. This software is based
in part on the work of the Independent JPEG Group.
sha2's asm features are not enabled; its inactive aarch64 sources say "Implementation
adapted from mbedtls" without naming its revision or license: re-audit before enabling asm.
zlib-rs is locked only through flate2's weak `zlib-rs?/std` feature and is not built
(`cargo tree --target all -i zlib-rs` prints nothing); its sources were not audited for
embedded notices.
The en_US dictionary built into the binary is not a crate: dictionary-en 4.0.0 from npm,
SCOWL's, under the terms its license gives, reproduced after spellbook's entry.
This inventory is not a legal clearance guarantee. libc identifies standard ioctl ABI
helpers adapted from a GPL-2.0-tagged Linux Rust file; the equivalent UAPI header has
Linux-syscall-note. Upstream publishes the crate under MIT OR Apache-2.0. The qualified
provenance review is in Git history (`git show d5ae40e:docs/PROGRESS-ARCHIVE.md`).
The application itself incorporates no copied kernel implementation.

"""


def graph():
    meta = json.loads(subprocess.run(
        ['cargo', 'metadata', '--offline', '--locked', '--format-version', '1'],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    features = {node['id']: node['features'] for node in meta['resolve']['nodes']}
    return {(p['name'], p['version']): (p, features.get(p['id'], []))
            for p in meta['packages'] if p['source']}


def old_entries():
    """The current file's entries, in order, as (key or None, lines)."""
    with open(NOTICES, encoding='utf-8') as file:
        lines = file.read().split('\n')
    entries, current = [], None
    for line in lines:
        if line == SEP:
            current = []
            entries.append(current)
        elif current is not None:
            current.append(line)
    result = []
    for entry in entries:
        words = entry[0].split(' ')
        key = (words[0], words[1]) if len(words) == 2 else None
        result.append((key, entry))
    return result


def features_line(features):
    return FEATURES + (', '.join(sorted(features)) or '(none)')


def read_text(path):
    with open(path, 'rb') as file:
        data = file.read()
    return data, data.decode('utf-8', errors='replace').replace('\r\n', '\n')


def new_entry(package, features):
    directory = os.path.dirname(package['manifest_path'])
    lines = ['%s %s' % (package['name'], package['version']),
             'Declared license: %s' % package['license'], features_line(features), '']
    licenses = sorted(name for name in os.listdir(directory)
                      if LICENSE_FILE.match(name) and os.path.isfile(os.path.join(directory, name)))
    for name in licenses:
        data, text = read_text(os.path.join(directory, name))
        lines.append('--- %s; SHA-256 %s ---' % (name, hashlib.sha256(data).hexdigest()))
        lines.extend(text.rstrip('\n').split('\n'))
        lines.extend(['', ''])
    found = []
    for base, dirs, files in os.walk(directory):
        dirs.sort()
        for name in sorted(files):
            path = os.path.join(base, name)
            relative = os.path.relpath(path, directory)
            if relative in licenses or not name.endswith(TEXT_SUFFIXES):
                continue
            for line in read_text(path)[1].split('\n'):
                if COPYRIGHT.search(line):
                    found.append('%s: %s' % (relative, line.strip().lstrip('/#*;! ').strip()))
    if found:
        lines.append('--- Additional embedded copyright lines (cached source; conservative inventory) ---')
        lines.extend(dict.fromkeys(found))
        lines.extend(['', ''])
    return lines


def rebuild():
    locked = graph()
    old = old_entries()
    kept = {key: entry for key, entry in old if key}
    followers = {}
    for index, (key, entry) in enumerate(old):
        if key is None and index > 0 and old[index - 1][0]:
            followers.setdefault(old[index - 1][0], []).append(entry)
    entries = []
    for key in sorted(locked):
        package, features = locked[key]
        if key in kept:
            entry = [features_line(features) if line.startswith(FEATURES) else line
                     for line in kept[key]]
        else:
            entry = new_entry(package, features)
        entries.append(entry)
        entries.extend(followers.get(key, []))
    texts = sum(1 for entry in entries for line in entry
                if line.startswith('--- ') and '; SHA-256 ' in line)
    body = '\n'.join('\n'.join([SEP] + entry) for entry in entries)
    return HEADER.format(packages=len(locked), texts=texts) + body, locked, set(kept)


def main():
    text, locked, kept = rebuild()
    with open(NOTICES, encoding='utf-8') as file:
        current = file.read()
    if '--check' in sys.argv[1:]:
        if text == current:
            return
        for name, version in sorted(set(locked) - kept):
            print('not inventoried: %s %s' % (name, version))
        for name, version in sorted(kept - set(locked)):
            print('no longer locked: %s %s' % (name, version))
        sys.exit('THIRD_PARTY_NOTICES is stale: run python3 scripts/third-party-notices.py')
    with open(NOTICES, 'w', encoding='utf-8') as file:
        file.write(text)
    for name, version in sorted(set(locked) - kept):
        print('added %s %s: read its entry for embedded notices' % (name, version))
    for name, version in sorted(kept - set(locked)):
        print('removed %s %s' % (name, version))


if __name__ == '__main__':
    main()
