# The co-driver's text to speech

`build_pack.py` renders `calls.tsv` (every call id the Pacenote plugin's English styles define, with its phrase) in Kokoro's
bm_daniel voice into the built-in pack, `crates/rbr-sound/sounds/codriver/`. Its docstring has the setup, the steps and the
options.

The rest renders another voice, to listen to or to choose from. Nothing it makes goes in git.

- `vocabulary.tsv`: a clip a row: stable `key`, the `phrase` to speak, `category`, the Pacenote call `ids` that use the clip
  (`R<n>` is a range of n metres), `uses` (how often the word comes up), `sources`.
- `demo.txt`: some 25 calls for an audition, in speaking order.
- `render.py`: renders rows of the vocabulary with an offline Piper voice into the Pacenote pack layout
  (`<out>/<voice>/<key>.wav`, OGG with `--ogg`). A length scale of 0.85 suits pace notes; 1.0 reads slow.

## The vocabulary (712 clips)

Ranked by `uses`: the MyPacenotes census over 1038 note files (197849 notes) for the note ids, plus the same census's counts of
modifier flags (source `flag`). `uses` 0 with source `copilot` is in RBR CoPilot's vocabulary but not among the counted ids;
`range` is the range set, never counted; `pack` is needed by the format and in neither source.

The phrases follow RBR CoPilot's MIT English (`HighPriest/RBR_copilot_base`, `src/Translation.csv`, the vocabulary only), but:

- corner grades and distances are words (`One Left`, `Thirty`), which a speech engine reads right;
- `Dons cut late` is `Don't cut late`;
- `Onto Gravel`, `Onto Tarmac` and `Onto Snow` are added, as the format has ids for them (540, 541, 545);
- `Bumps` carries the bump ids (19, 300, 2237, 2092), as a co-driver says it.

## Voices (licence table)

The speech engine is a development tool and never ships: `rhasspy/piper` is MIT, the `OHF-Voice/piper1-gpl` fork GPL-3. The voices
are `rhasspy/piper-voices`'; each was checked against its model card and its dataset's licence. "Ship" is whether rendered clips may
be redistributed in an MIT or Apache project.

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
