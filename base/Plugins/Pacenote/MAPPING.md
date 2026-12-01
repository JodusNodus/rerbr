# Built-in co-driver: RBR note ids to clips

The pack in this folder is SentientMattress's "Rally Co-Driver Pacenote Cues"
(Freesound 833028, CC BY 4.0), split by `scripts/split-codriver-pack.py` into
`sounds/sentient-mattress/`. Names below are clip files without `.ogg`.
"Uses" counts the effective call id over 1038 MyPacenotes note files (197849
notes) plus, for the core tags, the `.dls` census over 171 retail and prepared
stages (BTB's generator emits tags 0-11, 13, 16, 20, 25, 26 with `long` and
`tightens` flags).

Rules (user, 2026-12-01): no exact clip maps to the nearest MORE cautious
call (grade 6 and flat say 5, never faster); modifiers the voice lacks
(`long`, `narrows`, `keep left/right`, bumps, ...) are skipped, never
invented; distances round to the nearest available number (40-200 in tens).

Corners use the Descriptive convention (hairpin, 1-5, the 90 as "two"): that
is what every note source readable locally emits. Retail `.dls` tag 1 is the
90 (grade 2), BTB's generator emits 1/10 for its 90 corners, and Tanner's
LuppisV3 set uses 112 ("one") beside 1 ("two") in the same file. So id 1/10
says "two". The square clips ship with the pack but no Descriptive-convention
note can reach them (the 90 and the square share id 1/10 in the Numeric
convention); a Numeric-convention style file could map them later.

## Corners (all with `link=INTO`, into/and variants as extra takes)

| RBR id | Meaning | Clip takes | Uses |
| --- | --- | --- | --- |
| 0 / 11 | hairpin | `hairpin_left/right`, `into_`, `and_` | 1974 / 1748 |
| 102 / 112 | "one" (Descriptive TWO) | `one_left/right` + variants | 908 / 879 |
| 1 / 10 | "two" (the 90) | `two_left/right` + variants | 3394 / 3373 |
| 2 / 9 | "three" (K) | `three_left/right` + variants | 5840 / 5793 |
| 3 / 8 | "four" (medium) | `four_left/right` + variants | 7211 / 7308 |
| 4 / 7 | "five" (fast) | `five_left/right` + variants | 7334 / 7138 |
| 5 / 6 | "six" (easy) → 5 | `five_left/right` + variants | 6626 / 6684 |
| 26 / 25 | flat → 5 | `five_left/right` + variants | 2886 / 2695 |
| 2050 / 2056 | flat-minus → 5 | `five_` takes | 81 / 86 |
| 2051 / 2057 | quick (fast) → 5 | `five_` takes | 96 / 110 |
| 2052 / 2058 | em (medium) → 4 | `four_` takes | 275 / 281 |
| 2053 / 2059 | plus (K) → 3 | `three_` takes | 446 / 385 |
| 2054 / 2060 | minus (hairpin) | `hairpin_` takes | 120 / 100 |
| 2055 / 2061 | very slow (hairpin) | `hairpin_` takes | 24 / 14 |
| 2040 / 2041 | acute (hairpin) | `hairpin_` takes | 143 / 128 |
| 2262 / 2263 | square-plus (90) → 2 | `two_` takes | 239 / 179 |
| 2405 / 2406 | leftish/rightish → 5 | `five_` takes | 22 / 43 |

## Crests and jumps (`link=INTO`, except the `_NOLINK` calls)

| RBR id | Meaning | Clip takes | Uses |
| --- | --- | --- | --- |
| 340 | crest! | `crest`, `into_crest`, `and_crest` | 1015 |
| 16 | over crest | `over_crest`, `over_crest_2` | 4400 |
| 2269 | over crest, no link | `over_crest`, `over_crest_2` | 4014 |
| 2090, 2109, 2191-2195, 2225, 2029, 2089, 2257, 2258, 2245, 2246 | long/small/double/early/late/to crest | `over_crest` takes | 2109: 380, 2029: 158, rest under 170 each |
| 20 | jump! | `jump`, `jump_2/3`, `into_jump[_2]`, `and_jump[_2]` (7) | 1758 |
| 2087, 2107, 2196, 2188, 2516 | small/dab/double/maybe/big jump | `jump` takes (7) | 45+153+12+15+15 |
| 2108, 2190, 2189, 2088 | over jump (+dab/small/big) | `over_jump` | 64+10+17+5 |

## Cautions (`link=INTO`, except the `_NOLINK` calls)

| RBR id | Meaning | Clip | Uses |
| --- | --- | --- | --- |
| 18 | care! | `care` | 1198 |
| 2270, 2021, 2022, 299 | care, no link / in / out / fake | `care` | 484+94+43+38 |
| 32 | caution! | `caution` | 1266 |
| 2271 | caution, no link | `caution` | 1255 |
| 303 / 304 | double / triple caution | `double/triple_caution` | 457 / 1 |
| 301 / 302 | hidden / blind | `caution` | 12 / 13 |
| 268, 277, 2217, 2260 | slippery / slippy / very slippy / black ice | `caution` | 78+23+6+4 |
| 217 | brake! | `caution` | 566 |
| CAUTION_WATER (0xfed) | water on road | `caution` | 17 |

## Cut, tightens, opens (no link: they qualify the corner before them)

| RBR id | Meaning | Clip | Uses |
| --- | --- | --- | --- |
| DONTCUT (0xffb), CUT (0xffa), 218, 2016, 2017 | don't / cut / light cut / early / late | `dont_cut` (cutting is forbidden: the more cautious call) | 2181+1378+45+5+64 |
| TIGHTENS (0xff8) | tightens | `tightens`, `and_tightens` | 4383 |
| TIGHTENSBAD (0xff9), 2015, 2043, 251, 2002-2007, 2027, 2065, 2066, 2264, 2018, 2019, 2250 | tightens-bad / late / little / tight / to-1..6 / opens-and-tightens / emphatic (side-less: the warning stands, the target grade is dropped) | `tightens` | 166+455+203+58+9+99+398+399+178+19+5+16+21+41+325+57+2 |
| OPENS (298), 2032, 2033, 2252 | opens (+little/long/emphatic) | `opens`, `and_opens` (298 only) | 446+44+15+12 |

## Surfaces and finish (no link)

| RBR id | Meaning | Clip | Uses |
| --- | --- | --- | --- |
| 541 / 545 | onto tarmac / snow | `onto_tarmac` / `onto_snow` | 82 / 26 |
| 22 / 2105 | finish / to finish | `to_finish` | 1038 / 87 |

## Distances

The range set holds 40 to 200 in tens (`forty` … `two_hundred`). A note's
distance rounds to the nearest one (a 300 to two hundred, a gap of 35 to
forty); under 11 m the next call's link is said, 11-30 m an AND would be
(the pack has no standalone and: silence, see below).

## Silent by design (the format's own machinery, not missing vocabulary)

Start/split/end keys (21/23/24), the distance key (13), setting and file
calls (SOUND_INDEX, CALLOUT_*, STANDARD_CALL, RANGES_FILE, PACENOTES_FILE,
PLACEHOLDER; 2527+2362+370+15 uses), the empty call (0xfeb, 411), the raw
sound file call (0xfee), and the link words AND (0xff4, 11546), INTO (0xff3,
4047) and ONTO (0xff2, 98): the voice only says into/and prefixed to a call
(they ride along as extra takes), so a standalone link says nothing.

## Skipped: no clip, never invented (modifiers stay silent with the call)

The corner still says its grade; only the missing word is dropped.

- `long` modifier and LONG calls (0xffc, 4403; `.dls` flag 0x400: 1072):
  the voice has no "long" (its "opens" belongs to OPENS, 298).
- `narrows` (14: 293; flag 0x1: 16), `wideout` (15: 303; flag 0x2: 8),
  `keep right/left/middle` (29: 908, 30: 890, 31: 1222), `go straight`
  (28: 432), `twisty` (12: 605), `ford` (17: 177), `bridge` (27: 749;
  ONTO_BRIDGE 2210: 36; OVER_BRIDGE 200), `bump(s)` (19: 1767; 300: 155;
  2237, 2092), `short` (264: 3258; 2202/2203), `sumppu` family (2185: 2457;
  2187: 38; 2219: 29; 2220: 91), `maybe` (0xffd: 47), `grit`/grip/from/posts
  and other rare editorial calls (under ~90 uses each).
- `cut` permissions (CUT, LIGHT_CUT) map to `dont_cut` instead: forbidding
  a cut the notes allow is the more cautious call.
- Grade transitions without a side (TIGHTENSTO*, TO*, 2009-2013, 2071/2072,
  2265): a sided clip cannot say them; TIGHTENSTO* keeps the `tightens`
  warning above, the rest stay silent.
- Surfaces without an id or a clip: onto gravel (540: 104), concrete,
  cobbles, field, and the voice's `onto_mud`, `onto_dirt`, `onto_asphalt`
  (no RBR ids); surface nouns (gravel, tarmac, snow, dirt, muddy, dirty,
  ruts) and `surface change` notes.
- Side-less mild notes (SHORT 264 is usually a prefix at the corner's own
  distance: the corner itself still calls).

## Unmapped clips (shipped, no RBR id in this style)

`count_5` … `count_1`, `go` (the format has no countdown; 1.02's stays),
`square_left/right` + into/and takes (no square id in the
Descriptive-convention notes; see above), `onto_mud`, `onto_dirt`,
`onto_asphalt` (no onto-mud/dirt/asphalt ids exist).

## Assumptions (unverified by ear)

The clips are cut by position and duration and named by the order the
uploader lists them; nothing here was checked by listening. In particular:
the countdown is five..one plus go; each "*" call runs base, into, and in
that order; the numbers are forty to two hundred in tens; the onto surfaces
run mud, dirt, snow, asphalt, tarmac; the crest block's extra clip is a
second over-crest take; the 2:22 jump repeat holds two base takes. If the
source's order differs, the mapping above mislabels the corresponding
calls.
