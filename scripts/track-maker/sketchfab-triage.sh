#!/usr/bin/env bash
# Triage of the downloaded Sketchfab vegetation for TM_chevron's November look.
#
#   scripts/track-maker/sketchfab-triage.sh [--folder NAME ...]
#
# Bakes every vegetation folder of ~/rerbr-tracks/assets/sketchfab (or $SKETCHFAB) through the stage's own card path
# (`triage` example: our glTF loader, the CARD_STYLE atlas views) into TRIAGE_DIR (default the assets' `triage/`
# subfolder, local data, never committed), then assembles `triage.jpg` (contact sheet) and `TRIAGE.md` (facts table
# with empty verdict columns, filled in by eye).
#
# Needs python3 with PIL. Bakes run one folder at a time under the caller's scope (`systemd-run --user --scope
# -p MemoryMax=6G`, like any other build); facts append per folder, so reruns resume where the last run died.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SKETCHFAB=${SKETCHFAB:-$HOME/rerbr-tracks/assets/sketchfab}
TRIAGE_DIR=${TRIAGE_DIR:-$SKETCHFAB/triage}
FOLDERS=()
while [[ $# -gt 0 ]]; do
    case $1 in
        --folder) FOLDERS+=("$2"); shift 2 ;;
        *) echo "usage: sketchfab-triage.sh [--folder NAME ...]" >&2; exit 2 ;;
    esac
done

(cd "$ROOT" && cargo build --release -q -j 3 -p rbr-track-maker --example triage)
mkdir -p "$TRIAGE_DIR"
# shellcheck disable=SC2086
if [[ ${#FOLDERS[@]} -gt 0 ]]; then
    "$ROOT/target/release/examples/triage" "$TRIAGE_DIR" ${FOLDERS[@]}
else
    "$ROOT/target/release/examples/triage" "$TRIAGE_DIR"
fi

python3 -I - "$TRIAGE_DIR" <<'EOF'
import json, os, sys
from PIL import Image, ImageDraw

out = sys.argv[1]
facts = [json.loads(l) for l in open(os.path.join(out, 'facts.jsonl')) if l.strip()]
# Reruns append: keep the last line per unit.
seen = {}
for f in facts:
    seen[(f['folder'], f['unit'])] = f
facts = sorted(seen.values(), key=lambda f: (f['folder'], f['unit']))

# Contact sheet: 3 columns of atlas thumbnails with labels.
thumbs = []
for f in facts:
    png = os.path.join(out, f"{f['folder']}__{f['unit']}.png")
    if not os.path.exists(png):
        continue
    im = Image.open(png).convert('RGB')
    w = 520
    im = im.resize((w, max(1, round(im.height * w / im.width))))
    thumbs.append((f, im))
cols, pad, label = 3, 8, 22
rows = (len(thumbs) + cols - 1) // cols
cw = max(im.width for _, im in thumbs) + pad * 2
rh = [max(im.height for _, im in thumbs[i * cols:(i + 1) * cols]) + label + pad * 2 for i in range(rows)]
sheet = Image.new('RGB', (cw * cols, sum(rh)), (24, 24, 24))
d = ImageDraw.Draw(sheet)
for i, (f, im) in enumerate(thumbs):
    x, y = (i % cols) * cw + pad, sum(rh[:i // cols]) + pad
    sheet.paste(im, (x, y + label))
    d.text((x + 2, y + 2), f"{f['folder']}__{f['unit']}", fill=(255, 255, 0))
sheet.save(os.path.join(out, 'triage.jpg'), quality=80)

# TRIAGE.md skeleton: the measured facts, verdict columns left empty for the eye pass.
lines = ['# Sketchfab vegetation triage for TM_chevron (Ardennes, November)', '',
         'Baked through the stage card path (`triage` example, CARD_STYLE atlas views, no grade).',
         'Heights are the mesh in file units (metres unless flagged). Verdicts filled in by eye from `triage.jpg`.', '',
         '| folder / unit | tris | height | materials / alpha | textures | bake | verdict | role |',
         '| --- | --- | --- | --- | --- | --- | --- | --- |']
for f in facts:
    mats = '; '.join(
        f"{m['name'] or '?'} [{m['alphaMode']}] alb {m['albedo'] or '?'} cut {m['cutout_share'] if m['cutout_share'] is not None else '?'}"
        for m in f['materials'][:4])
    tex = '; '.join(f"{i['uri'].split('/')[-1]}: {i['status']}" for i in f['images'][:6])
    if len(f['images']) > 6:
        tex += f" (+{len(f['images']) - 6} more)"
    if f['textures_missing']:
        tex += f" **{f['textures_missing']} MISSING**"
    lines.append(
        f"| {f['folder']} / {f['unit']} | {f['triangles']} | {f['height_m']:.1f} m ({f['width_m']:.1f} wide) "
        f"| {mats} | {tex} | {f['bake']} |  |  |")
open(os.path.join(out, 'TRIAGE.md'), 'w').write('\n'.join(lines) + '\n')
print(f'{len(facts)} units, sheet and TRIAGE.md in {out}')
EOF
