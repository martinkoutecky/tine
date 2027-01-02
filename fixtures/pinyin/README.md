# Chinese names found by Pinyin

Spec chapter 07 ("Chinese page names and aliases can also be found by Pinyin or its initials").

| File | What it shows |
|---|---|
| `names.json` | What was typed, the names there are, and those found by their sound: `place`, the piece of the name that was meant, and `from`, the byte where it begins. A name not under `found` isn't found by sound; it may still be found directly. |
| `crates/facts/src/pinyin.txt` | The table for the program, not an example: a syllable, a blank, all signs that can be read so. 414 syllables without tones, 21,195 signs, 68,551 bytes (about 42 KB in a packed installer). |
| `make-readings.py` | Makes `readings.txt` from `Unihan.zip` of the Unicode consortium: `python3 make-readings.py Unihan.zip > ../../crates/facts/src/pinyin.txt`. |
| `crates/facts/src/pinyin-LICENSE.txt` | The licence of that data (Unicode License V3): free to use, change and sell, as long as this notice goes with it. |

The table was made from Unicode 18.0.0 (31 July 2026), fields `kMandarin`, `kHanyuPinlu`, `kTGHZ2013`, `kXHC1983`: the usual reading and those of the two common dictionaries, for signs of the basic block and of the official list of 8,105. Left out: readings that are no syllable one types (`m`, `n`, `hm`, `hng`, `r`, `tunwa`). Added: 〇 `ling`.
The cases come from a slow model of the rules in `subagent-tasks/37-neon-pinyin.md`, read through by hand.
