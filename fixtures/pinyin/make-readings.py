"""python3 make-readings.py Unihan.zip > readings.txt: the readings of Chinese signs, by syllable, without tones."""
import collections
import sys
import unicodedata
import zipfile

NO_SYLLABLE = {"tunwa", "hm", "hng", "m", "n", "r"}


def plain(reading):
    """Without the tone; the dots of ü are no tone."""
    parts = unicodedata.normalize("NFD", reading)
    return unicodedata.normalize("NFC", "".join(c for c in parts if c == "\u0308" or not unicodedata.combining(c)))


fields = collections.defaultdict(dict)
for line in zipfile.ZipFile(sys.argv[1]).read("Unihan_Readings.txt").decode().splitlines():
    if line.startswith("U+"):
        code, field, value = line.split("\t")
        fields[chr(int(code[2:], 16))][field] = value

signs = collections.defaultdict(set)
for sign, of in fields.items():
    if not ("\u4e00" <= sign <= "\u9fff" or "kTGHZ2013" in of):
        continue
    found = of.get("kMandarin", "").split() + [r.split("(")[0] for r in of.get("kHanyuPinlu", "").split()]
    for field in ("kTGHZ2013", "kXHC1983"):
        found += [r for entry in of.get(field, "").split() for r in entry.split(":")[1].split(",")]
    for syllable in set(map(plain, found)) - NO_SYLLABLE:
        signs[syllable].add(sign)
signs["ling"].add("〇")
sys.stdout.reconfigure(encoding="utf-8", newline="\n")
for syllable in sorted(signs):
    print(syllable, "".join(sorted(signs[syllable])))
