#!/usr/bin/env python3
"""physics-burndown.py [--save FILE | --against FILE]: what is left of the original's memory and call structure.

Per physics module, over crates/rbr-physics/src/<module> and crates/rbr-physics/src/step/<module>*:
  frame   reads and writes of an emulated stack frame slot (`f + 0x..`, `frame + 0x..`)
  slot    addresses at an offset from a stack or frame pointer, however they are used (`frame + 0x..`,
          `sp.wrapping_sub(0x..)`, `self.entry - 0x..`, `f.at(F::HIT)`): frame structs and staged arguments count here
  model   the other reads and writes of the image at an address (`mem.f32(..)`, `mem.set_u32(..)`, ...) outside
          the `layout` files: memory access in the model code itself
  layout  the same in the `layout` files (`layout.rs`, `layout/`), where the image's offsets belong: it reaches 0
          only when the subsystem's state no longer lives in the image
  sp      call-trait methods that take the callee's stack pointer (`sp: u32`)
  host    calls of an original function by address (`host.call`, `call_at`, `call_direct`, `call_wheel`)
  bind    bindings of an original address (`bind(`)
A last line counts the image's readers outside the physics (crates other than rbr-physics): raw reads
and `Mem` parameters.
--save writes the counts as JSON; --against prints each count's change from a saved file and exits 1 if any grew.
"""
import json, os, re, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates')
MODULES = ['car_body', 'collision', 'engine_driveline', 'entities', 'physics_core', 'rigid_body', 'spring_damper',
           'stage', 'tyre', 'vcu', 'wheel', 'ngp']
ACCESS = r'\b\w*mem\w*\.(?:set_)?(?:f32|u32|u16|u8|f64)s?\('
COUNTS = {
    'frame': re.compile(ACCESS + r'\s*(?:f|frame)\s*[+-]\s*0x'),
    'slot': re.compile(r'(?:\b(?:f|frame|sp|esp|entry)|\bself\.scratch)\s*(?:\.wrapping_(?:add|sub)\(\s*|[+-]\s*)0x'
                       r'|\b(?:f|frame)\.at\('),
    'model': re.compile(ACCESS),
    'layout': re.compile(ACCESS),
    'sp': re.compile(r'\bsp: u32\b'),
    'host': re.compile(r'\bhost\w*\.call\w*\(|\.call_at\(|\.call_direct\(|\bcall_wheel\('),
    'bind': re.compile(r'\bbind\('),
}


def sources(module):
    for src in (os.path.join(ROOT, 'rbr-physics', 'src'),
                os.path.join(ROOT, 'rbr-physics', 'src', 'step')):
        for path in (os.path.join(src, module), os.path.join(src, module + '.rs')):
            if os.path.isfile(path):
                yield path
            for folder, _, files in os.walk(path):
                yield from (os.path.join(folder, f) for f in files if f.endswith('.rs'))


def code(path):
    """The file without its comments and its unit tests."""
    text = open(path).read().split('#[cfg(test)]')[0]
    return '\n'.join(line.split('//')[0] for line in text.splitlines())


def is_layout(path):
    return '/layout/' in path or path.endswith('layout.rs')


def count():
    out = {}
    for module in MODULES:
        paths = list(sources(module))
        texts = {side: '\n'.join(code(p) for p in paths if is_layout(p) == side) for side in (False, True)}
        both = texts[False] + '\n' + texts[True]
        row = {name: len(pattern.findall(both)) for name, pattern in COUNTS.items()}
        row['model'] = len(COUNTS['model'].findall(texts[False])) - len(COUNTS['frame'].findall(texts[False]))
        row['layout'] = len(COUNTS['layout'].findall(texts[True])) - len(COUNTS['frame'].findall(texts[True]))
        out[module] = row
    return out


def outside():
    """The image's raw reads and `Mem` parameters in the crates other than the physics'."""
    reads = params = 0
    for crate in sorted(os.listdir(ROOT)):
        if crate == 'rbr-physics':
            continue
        for folder, _, files in os.walk(os.path.join(ROOT, crate, 'src')):
            for f in files:
                if f.endswith('.rs'):
                    text = code(os.path.join(folder, f))
                    reads += len(COUNTS['model'].findall(text))
                    params += len(re.findall(r'&(?:mut )?Mem\b', text))
    return reads, params


def main():
    args = sys.argv[1:]
    if len(args) not in (0, 2) or (args and args[0] not in ('--save', '--against')):
        sys.exit(__doc__)
    now = count()
    if args and args[0] == '--save':
        json.dump(now, open(args[1], 'w'), indent=1, sort_keys=True)
        return
    base = json.load(open(args[1])) if args else None
    names = list(COUNTS)
    print(f"{'module':18}" + ''.join(f'{n:>14}' for n in names))
    grew = False
    total = dict.fromkeys(names, 0)
    for module, row in list(now.items()) + [('total', total)]:
        cells = []
        for n in names:
            if module != 'total':
                total[n] += row[n]
            rows = [] if base is None else [base.get(module, {})] if module != 'total' else list(base.values())
            was = sum(b[n] for b in rows if n in b) if any(n in b for b in rows) else None
            change = '' if was is None or was == row[n] else f' ({row[n] - was:+})'
            grew |= was is not None and row[n] > was and module != 'total'
            cells.append(f'{str(row[n]) + change:>14}')
        print(f'{module:18}' + ''.join(cells))
    print('outside the physics: %d image reads, %d Mem parameters' % outside())
    sys.exit(1 if grew else 0)


main()
