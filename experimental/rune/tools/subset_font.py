"""Regenerate the fallback for fixed UI labels with fonttools and Noto Sans CJK."""
from pathlib import Path
import sys
from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
font = TTFont(sys.argv[1], fontNumber=2, recalcTimestamp=False)
assert font["name"].getDebugName(1) == "Noto Sans CJK SC"

# Include the static labels, punctuation and keyboard hints only. Dynamic
# window titles outside this subset still use Rune's system font fallback.
labels = "".join(path.read_text(encoding="utf-8") for path in (ROOT / "src").rglob("*.rs"))
options = subset.Options()
options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
subsetter = subset.Subsetter(options=options)
subsetter.populate(unicodes={ord(ch) for ch in labels if ord(ch) > 127})
subsetter.subset(font)
for name in font["name"].names:
    if name.nameID in (1, 3, 4, 6):
        value = "AltPaneUI-Regular" if name.nameID == 6 else "AltPane UI"
        name.string = value.encode(name.getEncoding())
cff = font["CFF "].cff
cff.fontNames[0] = "AltPaneUI-Regular"
cff.topDictIndex[0].FullName = "AltPane UI Regular"
cff.topDictIndex[0].FamilyName = "AltPane UI"
font.save(ROOT / "assets" / "AltPaneUI.otf")
