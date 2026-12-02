# TTS co-driver (phase 5b)

The built-in pack: `build_pack.py` renders `calls.tsv` (every call id the Pacenote plugin's English styles define,
with its phrase)
in Kokoro's bm_daniel voice into `crates/rbr-sound/sounds/codriver/` (see its docstring). The rest of this
folder is the research that chose it.

Generator input + render script for one complete co-driver voice. Research
only in this batch: nothing rendered here goes in git, and the built-in pack,
the launcher and the runtime are untouched.

## Files

- `vocabulary.tsv`: one row per clip: stable `key`, the `phrase` to speak,
  `category`, the Pacenote-format call `ids` that use the clip (`R<n>` =
  range metres), `uses` (how often the word comes up), `sources`.
- `demo.txt`: the ~25-call sample set for voice auditions, in speaking order.
- `render.py`: renders rows of the vocabulary with an offline Piper voice into
  the Pacenote pack layout (`<out>/<voice>/<key>.wav`, OGG with `--ogg`).

## The vocabulary (712 clips)

Ranked by `uses`. Counts come from the SentientMattress pack's mapping notes (git history, `MAPPING.md`):
the MyPacenotes census over 1038 note files (197849 notes) for note ids, plus
the same census's modifier-flag counts (`flag` source: LONG 6984, DONTCUT+CUT
4827, TIGHTENS+TIGHTENSBAD 3773, NARROWS 1633, WIDEOUT 750, MAYBE 681). The
`.dls` census numbers (retail `.dls` tags, BTB generator flags) are not added;
same words, different corpus. `uses` 0 with source `copilot` = in RBR CoPilot's
vocabulary but not in our censused ids (long tail: construction, at-*, surface
variants, Numeric-convention synonyms); `range` = the range set (per-distance
counts were never censused); `pack` = needed by the format, in neither source
(standalone into/and/onto are `copilot` too).

Phrase wording follows RBR CoPilot's MIT English (`HighPriest/RBR_copilot_base`,
`src/Translation.csv`, MIT licence, vocabulary only; this file's derivation is
noted here, nothing of CoPilot's is vendored) except:

- corner grades as words (`One Left`, not `1 Left`): engine-proof TTS input;
- `Dons cut late` fixed to `Don't cut late` (upstream typo);
- digit range phrases (`30`, `100`) replaced by words (`Thirty`,
  `One hundred`): same reason;
- `Onto Gravel` / `Onto Tarmac` / `Onto Snow` added (pack rows): the format
  has onto-gravel/tarmac/snow call ids (540/541/545), CoPilot only the bare
  `Onto`;
- `Bumps` carries the bump ids (19/300/2237/2092): what a co-driver says;
  singular `Bump` stays as the CoPilot word.

Open (not this batch): which grade words the shipped pack says (numbers vs
Slow/K/Medium/Fast/Easy, `Flat Right` vs `Flat`), singular vs plural takes,
Numeric-convention aliases (`Square` is censused at 0: no Descriptive note
reaches it), the `AT_*` combinatorial set (one clip each as listed, or
composed), `Water` vs `Water on road` for 0xfed.

## Voices (licence table)

The TTS engine is a dev tool: `rhasspy/piper` is MIT, the `OHF-Voice/piper1-gpl`
fork GPL-3. Either is fine unshipped; the renders below used the `piper-tts`
1.8.0 PyPI package (MIT) with voices from `rhasspy/piper-voices` (repo claims
MIT; each voice checked against its model card + dataset licence).

Ship = rendered clips redistributed in an MIT/Apache project:

| Voice | Engine | Model licence | Data licence | Ship | Accent |
| --- | --- | --- | --- | --- | --- |
| en_US-bryce-medium | Piper | MIT | public domain (author's own voice) | yes | US male |
| en_US-norman-medium | Piper | MIT | public domain (LibriVox recordings) | yes | US male |
| en_US-john-medium | Piper | MIT | public domain (LibriVox recordings) | yes | US male |
| en_US-ljspeech-medium | Piper | MIT | public domain (LJSpeech) | yes | US female |
| en_US-kristin-medium | Piper | MIT | public domain (LibriVox recordings) | yes | US female |
| en_US-joe-medium | Piper | MIT | CC0 (OHF/Nabu Casa voice-datasets) | yes | US male |
| en_US-kathleen-medium | Piper | MIT | CC0 (OHF/Nabu Casa) | yes | US female |
| en_US-sam-medium | Piper | MIT | Apache-2.0 (creator-released set) | yes | US |
| en_GB-cori-medium/high | Piper | MIT | CC BY 4.0 (NVIDIA Hi-Fi TTS; LibriVox-sourced) | yes, with attribution | GB female |
| en_US-libritts_r-medium | Piper | MIT | CC BY 4.0 (LibriTTS-R, OpenSLR 141) | yes, with attribution (904 speakers; fix one speaker id) | US multi |
| en_US-libritts-high | Piper | MIT | CC BY 4.0 (LibriTTS, OpenSLR 60) | yes, with attribution (multi-speaker) | US multi |
| en_GB-vctk-medium | Piper | MIT | CC BY 4.0 (VCTK) | yes, with attribution (109 speakers) | GB multi |
| en_GB-jenny_dioco-medium | Piper | MIT | custom permissive (commercial OK; attribution for voice interfaces, not for distributed clips) | yes, attribution welcomed | Irish female |
| Kokoro (any voice) | Kokoro | Apache-2.0 | stated permissive/non-copyrighted + credited CC BY (Koniwa, SIWIS); per-voice provenance unpublished | yes, minor residual (state sources) | US/GB male+female |
| en_GB-northern_english_male | Piper | MIT | CC BY-SA 4.0 (OpenSLR 83) | no (share-alike; rendered clips' status unclear, flag before use) | GB northern male |
| en_GB-southern_english_female | Piper | MIT | CC BY-SA 4.0 (OpenSLR 83) | no (share-alike, as above) | GB southern female |
| en_US-lessac-* | Piper | MIT | Blizzard 2013 research licence (Voice Factory/Lessac: research-only, non-transferable, no commercial TTS products) | no | US female |
| en_US-ryan-* | Piper | MIT | CC BY-NC-SA 4.0 (RyanSpeech) | no | US male |
| en_US-hfc_male/female | Piper | MIT | CC BY-NC-SA 4.0 (NICT Hi-Fi Captain) | no | US m/f |
| en_GB-semaine | Piper | MIT | CC BY-NC-SA 4.0 (DFKI SEMAIN) | no | GB multi |
| en_GB-alan (apope) | Piper | MIT | All Rights Reserved (MycroftAI apope set) | no | GB male |
| en_US-arctic | Piper | MIT | mixed (7 CMU speakers free for any use; 11 more with no licence statement) | unclear | US multi |
| en_US-amy/danny | Piper | MIT | ambiguous (mimic3-voices repo; danny finetuned from NC Ryan) | unclear | US |

Single-speaker voices are preferred: one complete voice, no mixing. The
multi-speaker rows (libritts, vctk, arctic) ship only with one fixed speaker
id; arctic additionally mixes unlicensed speakers in training.

## Rendering

Demo set (`demo.txt`, 26 clips) at length scale 0.85 (0.8/0.9 differ by ~8% in
duration; 1.0 reads slow for pace notes). Per-voice folder plus one
concatenated demo with 0.3 s gaps; a `-radio` band-pass variant
(highpass 300 Hz, lowpass 3.4 kHz, light compression) of the recommended
voice for comparison. Full-vocabulary render: measured 2m17s wall (~30 CPU-min;
onnxruntime threads freely) per voice for all 712 clips (~10 min audio,
35 MB WAV+OGG).
