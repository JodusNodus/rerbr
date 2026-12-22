#!/usr/bin/env python3
"""Publish a contact sheet of the prepared Playground. See notes/playground.md."""
import argparse
import html
import json
from datetime import datetime
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SHOTS = [
    ('overview', 'Whole compound', '333.3333,840.0000,-266.6667,0,-1,0.06'),
    ('pit', 'The quarry', '488.0000,31.3333,-286.6667,0.28,-0.38,1'),
    ('hook', 'The Hook', '504.0000,2.0967,-238.6667,-0.83,-0.024,0.56'),
    ('north', 'North gate', '394,1.4,-73.3333,1,0.018,0'),
    ('west', 'West Bend', '212.0000,1.3000,-52.0000,0.49,-0.04,0.87'),
    ('drift', 'Inner drift circuit', '280,175,-302,0,-1,0.77'),
    ('westrail', 'Drift loop west entry', '217,1.48,-142,-0.87,-0.045,-0.5'),
    ('eastrail', 'Drift loop east turn', '337,1.45,-135,0.84,-0.04,-0.57'),
    ('returnrail', 'Drift loop tight return', '193,1.5,-185,0.1,-0.036,1'),
    ('jump', 'Big jump', '437,10,-344,0.12,-0.23,1'),
    ('ribs', 'Washboard from the driver’s seat', '300,1.35,-341,1,-0.09,-0.14'),
    ('brake', 'Braking strips', '333.3333,6.0000,-387.3333,1,-0.1,0'),
    ('sealed', 'Tarmac at speed', '462,1.3,-402,-1,-0.032,0'),
    ('loose', 'Gravel approach', '178,1.3,-372.6667,1,-0.032,0'),
    ('markers', 'Braking distance boards', '315,1.3,-402,1,-0.032,0'),
    ('service', 'Service area', '572,1.6,-405,-0.53,0.045,1'),
    ('watch', 'Jump lookout', '398,1.7,-315,-0.68,-0.02,-1'),
    ('timber', 'North timber stacks', '412,1.8,-73,0.73,-0.13,1'),
    ('pasture', 'Pasture gate', '159,1.65,-86.5,-0.58,-0.1,-1'),
    ('power', 'Service entrance', '561,1.75,-403,-0.65,0.093,1'),
    ('pins', 'Transformer connections', '543,6.6,-392,1,0.12,0.96'),
    ('run', 'Median power line', '551,3.8,-398,-1,0.11,0.43'),
    ('woods', 'Woodland approach', '350,5,-405,-0.79,0.14,-1'),
    ('meadow', 'Meadow and oxeye daisies', '423,0.64,-400,0.45,-0.13,1'),
    ('verge', 'Timber verge', '411,0.67,-73,0.81,-0.09,1'),
    ('bend', 'Quarry grass', '487,1.52,-228,-0.9,-0.11,0.39'),
    ('ridge', 'Across the valley', '490,86,-288,-0.79,-0.07,0.64'),
    ('hill', 'North ridge', '336,38,-190,0.35,0.01,1'),
    ('skyline', 'Distant woods', '239,12,-382,0.83,0.07,0.55'),
    ('parkmap', 'Site map', '583.333,1.35,-402,-6,0,11'),
    ('driftturn', 'Turn for Drift Park', '397.333,1.35,-247.333,-16,0,25'),
    ('driftgate', 'Drift Park entrance', '374.667,1.35,-224.667,-18,0,21'),
    ('jumpline', 'Jump Line approach', '138,1.35,-313.333,22,0,11'),
    ('roughsign', 'Rough Road entrance', '194,1.35,-343.333,23,0,-11'),
    ('tractor', 'Farm machinery', '145.333,1.35,-108.667,-10,0,1'),
    ('start', 'Starting straight', '583.33,1.35,-402,-1,0.02,0.23'),
]


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True).strip()


def capture(folder, viewer):
    stage = ROOT / 'target/playground/Kiln_Yard-stage/track-1999999_M'
    for name, _, camera in SHOTS:
        subprocess.run([viewer, stage, '--enhance', 'grass', '--clouds', 'clear', '--camera', camera,
                        '--size', '1600x1000', '--screenshot', folder / (name + '.png')], check=True)


def sheet(folder, revision, date):
    cmd = ['magick', '-size', f'1984x{114 + 474 * ((len(SHOTS) + 2) // 3)}', 'xc:#102421', '-font', 'DejaVu-Sans-Bold',
           '-fill', 'white', '-pointsize', '49', '-annotate', '+32+72', 'Playground (rerbr)',
           '-font', 'DejaVu-Sans-Mono', '-pointsize', '23', '-fill', '#d2ea94',
           '-gravity', 'NorthEast', '-annotate', '+32+43', f'{date}    /    {revision}',
           '-gravity', 'NorthWest']
    for i, (name, title, _) in enumerate(SHOTS):
        x, y = 16 + 656 * (i % 3), 110 + 474 * (i // 3)
        cmd += ['(', str(folder / (name + '.png')), '-resize', '640x400', ')',
                '-geometry', f'+{x}+{y}', '-composite', '-fill', '#d2ea94',
                '-annotate', f'+{x+8}+{y+414}', f'{i+1:02}', '-fill', 'white',
                '-font', 'DejaVu-Sans-Bold', '-annotate', f'+{x+58}+{y+414}', title]
    subprocess.run(cmd + ['-quality', '93', str(folder / 'sheet.jpg')], check=True)


def page(entries):
    current = entries[0]
    key = current['key']
    cards = ''.join(
        f'<a href="{key}/{name}.png"><img width="1600" height="1000" src="{key}/{name}.jpg" '
        f'alt=""><span><b>{i:02}</b> {title}</span></a>'
        for i, (name, title, _) in enumerate(SHOTS, 1))
    history = ''.join(
        f'<a href="{entry["key"]}/sheet.jpg"><code>{entry["revision"]}</code>'
        f'<span>{html.escape(entry["note"])}</span><small>{entry["date"]} ↗</small></a>'
        for entry in entries)
    return f"""<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Playground (rerbr) · Progress</title>
<style>
*{{box-sizing:border-box}}body{{background:#102421;color:#f4f4e8;font:16px/1.5 system-ui;
margin:32px auto;max-width:1450px;padding:0 3vw}}a{{color:inherit;text-decoration:none}}
header,nav{{display:flex;align-items:center;gap:18px;flex-wrap:wrap}}header{{justify-content:space-between}}
h1{{font-size:clamp(28px,4vw,48px);letter-spacing:-.04em;margin:0}}
nav a,code,b,small{{color:#d2ea94}}nav a:hover,a:hover span{{text-decoration:underline}}
code,b,small{{font:14px monospace}}p{{margin:10px 0 24px}}main{{display:grid;grid-template-columns:repeat(3,1fr);gap:20px}}
img{{width:100%;height:auto;display:block;border-radius:4px}}main span{{display:block;margin-top:8px;font-weight:600}}
b{{margin-right:8px}}section a{{display:flex;align-items:baseline;gap:20px;border-top:1px solid #3b524c;padding:14px 0}}
small{{margin-left:auto;white-space:nowrap}}@media(max-width:900px){{main{{grid-template-columns:repeat(2,1fr)}}}}
@media(max-width:600px){{main{{grid-template-columns:1fr}}section a{{flex-wrap:wrap;gap:6px}}section span{{width:100%;order:3}}}}
</style>
<header><h1>Playground (rerbr)</h1><nav><a href="#history">History</a><a href="playground.svg">Track plan ↗</a>
<a download="playground-{key}.jpg" href="{key}/sheet.jpg">Download sheet ↓</a></nav></header>
<p><code>{current['date']} · {current['revision']}</code> &nbsp; {html.escape(current['note'])}</p>
<main>{cards}</main><section id="history"><h2>Progress history</h2>{history}</section>
<script>
setInterval(async () => {{
    if (document.hidden) return;
    try {{
        const result = await fetch('latest.txt', {{cache:'no-store'}});
        if (result.ok && (await result.text()).trim() !== '{key}') location.reload();
    }} catch {{ /* Server offline. Keep the current sheet visible. */ }}
}}, 60000);
</script></html>"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('note', help='What changed in this build')
    parser.add_argument('--out', type=Path, default=Path.home() / 'rerbr-tracks/playground-progress')
    parser.add_argument('--viewer', type=Path)
    args = parser.parse_args()
    viewer = args.viewer or Path(git('rev-parse', '--path-format=absolute', '--git-common-dir')).parent / 'target/release/viewer'
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    revision = git('log', '-1', '--format=%h', '--', 'crates/rerbr-playground', 'notes/playground.svg')
    now = datetime.now()
    key = now.strftime('%Y%m%d-%H%M%S-') + revision
    entry = dict(key=key, revision=revision, date=now.strftime('%d %b %Y %H:%M'), note=args.note)
    history = out / 'history.json'
    entries = [entry] + (json.loads(history.read_text()) if history.exists() else [])
    # Keep the last working page intact if the viewer or image conversion fails.
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        staging = Path(tmp)
        folder = staging / key
        folder.mkdir()
        capture(folder, viewer)
        sheet(folder, revision, entry['date'])
        for name, _, _ in SHOTS:
            subprocess.run(['magick', folder / (name + '.png'), '-resize', '800x500',
                            '-quality', '90', folder / (name + '.jpg')], check=True)
        shutil.copyfile(folder / 'sheet.jpg', staging / 'latest.jpg')
        shutil.copyfile(ROOT / 'notes/playground.svg', staging / 'playground.svg')
        (staging / 'history.json').write_text(json.dumps(entries, indent=2) + '\n')
        (staging / 'index.html').write_text(page(entries))
        (staging / 'latest.txt').write_text(key + '\n')
        for name in [key, 'playground.svg', 'latest.jpg', 'history.json', 'index.html', 'latest.txt']:
            (staging / name).replace(out / name)
    print(out / 'latest.jpg')


if __name__ == '__main__':
    main()
