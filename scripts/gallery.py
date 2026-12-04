# /// script
# requires-python = ">=3.10"
# dependencies = ["pyte>=0.8", "pillow>=10", "wcwidth"]
# ///
"""A scripted session's screens in every look and theme, for the user to compare the looks.

    uv run scripts/gallery.py OUTDIR [--scenario scripts/screens/signals.json]
                              [--looks classic,rails,...] [--bottoms pi,boxed,...]
                              [--themes scramjet-dark,...] [--binary target/release/scramjet]
                              [--references DIR]

Each look and theme's shots are written by scripts/screens.py under OUTDIR/LOOK/THEME/; then
OUTDIR/LOOK-SHOT.png puts a shot's themes side by side, and OUTDIR/index.html shows them all,
a look to a section. With bottoms other than pi, each look and bottom is a section of its own,
LOOK-BOTTOM; scripts/screens/bottom.json shows the bottom busy:

    uv run scripts/gallery.py OUTDIR --scenario scripts/screens/bottom.json --looks panels --bottoms all

--references DIR shows, at the head of a section, the screens of the harness its look or bottom is
modelled on: DIR/SECTION/*.ansi (a bottom's DIR/BOTTOM/ for each LOOK-BOTTOM), as `tmux capture-pane -e -p` writes them, or *.png. They are
captured by hand and never committed (docs/MAINTAINING.md)."""
import argparse
import concurrent.futures
import glob
import html
import importlib.util
import json
import os
import re
import subprocess
import sys

import wcwidth
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOOKS = ['panels', 'classic', 'rails', 'margin', 'cards', 'tinted', 'ribbons', 'outline', 'timeline', 'mono']
BOTTOMS = ['pi', 'boxed', 'composer', 'bar']
THEMES = ['scramjet-dark', 'scramjet-light', 'pi-light', 'terminal-colors']


def capture(options, section, theme):
    look, _, bottom = section.partition('-')
    outdir = os.path.join(options.outdir, section, theme)
    command = ['uv', 'run', '-q', os.path.join(ROOT, 'scripts/screens.py'), options.scenario, outdir,
               '--binary', options.binary, '--set', 'look=' + look, '--set', 'bottom=' + (bottom or 'pi'),
               '--set', 'theme=' + theme]
    run = subprocess.run(command, capture_output=True, text=True)
    if run.returncode:
        sys.exit('gallery: %s in %s failed:\n%s%s' % (section, theme, run.stdout[-3000:], run.stderr[-3000:]))


def references(options, section):
    """The section's reference screens as PNGs in OUTDIR, rendering each capture as screens.py does."""
    directory = os.path.join(options.references or '', section)
    # A bottom's references serve each look's section with it, LOOK-BOTTOM.
    if '-' in section and not os.path.isdir(directory):
        directory = os.path.join(options.references or '', section.partition('-')[2])
    if not options.references or not os.path.isdir(directory):
        return []
    spec = importlib.util.spec_from_file_location('screens', os.path.join(ROOT, 'scripts/screens.py'))
    screens = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(screens)
    shots = []
    for path in sorted(glob.glob(os.path.join(directory, '*.ansi')) + glob.glob(os.path.join(directory, '*.png'))):
        name = 'reference-%s-%s.png' % (section, os.path.splitext(os.path.basename(path))[0])
        target = os.path.join(options.outdir, name)
        if path.endswith('.png'):
            Image.open(path).save(target)
        else:
            rows = open(path, encoding='utf-8', errors='replace').read().rstrip('\n').split('\n')
            columns = max(wcwidth.wcswidth(re.sub(r'\x1b\[[0-9;:]*m', '', row)) for row in rows)
            screen = screens.Screen(max(columns, 1), len(rows))
            screens.pyte.Stream(screen).feed('\r\n'.join(rows))
            screens.png(screen, target)
        shots.append(name)
    return shots


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('outdir')
    parser.add_argument('--scenario', default=os.path.join(ROOT, 'scripts/screens/signals.json'))
    parser.add_argument('--looks', default=','.join(LOOKS))
    parser.add_argument('--bottoms', default='pi', help='"all" for every one')
    parser.add_argument('--themes', default=','.join(THEMES))
    parser.add_argument('--binary', default=os.path.join(ROOT, 'target/release/scramjet'))
    parser.add_argument('--references', help='a directory of reference screens, one subdirectory a section')
    options = parser.parse_args()
    looks, themes = options.looks.split(','), options.themes.split(',')
    bottoms = BOTTOMS if options.bottoms == 'all' else options.bottoms.split(',')
    looks = looks if bottoms == ['pi'] else ['%s-%s' % (look, bottom) for look in looks for bottom in bottoms]
    shots = [step['shot'] for step in json.load(open(options.scenario))['steps'] if 'shot' in step]
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for done in [pool.submit(capture, options, look, theme) for look in looks for theme in themes]:
            done.result()
    page = ['<!doctype html><meta charset="utf-8"><title>Looks</title>',
            '<style>body{background:#222;color:#ddd;font-family:sans-serif}img{max-width:100%}</style>',
            '<p>Themes left to right: %s.</p>' % html.escape(', '.join(themes))]
    for look in looks:
        page.append('<h2 id="%s">%s</h2>' % (look, look))
        for name in references(options, look):
            page.append('<h3>%s: reference %s</h3><img src="%s" alt="reference">' % (look, html.escape(name), name))
            print(os.path.join(options.outdir, name))
        for shot in shots:
            images = [Image.open(os.path.join(options.outdir, look, theme, shot + '.png')) for theme in themes]
            sheet = Image.new('RGB', (sum(image.width for image in images) + 8 * (len(images) - 1),
                                      max(image.height for image in images)), (34, 34, 34))
            left = 0
            for image in images:
                sheet.paste(image, (left, 0))
                left += image.width + 8
            name = '%s-%s.png' % (look, shot)
            sheet.save(os.path.join(options.outdir, name))
            page.append('<h3>%s: %s</h3><img src="%s" alt="%s %s">' % (look, shot, name, look, shot))
            print(os.path.join(options.outdir, name))
    with open(os.path.join(options.outdir, 'index.html'), 'w') as file:
        file.write('\n'.join(page) + '\n')


if __name__ == '__main__':
    main()
