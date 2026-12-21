# Morrowind saves (`.ess`)

`esp::save::SaveFile` reads a Morrowind save. A save has the same record and subrecord
framing as a plugin (tag, size, two header words, body), with a `TES3` record first; its other
record types are not `TES3Object` variants, so it is not a `Plugin`. Every record the reader
does not model is kept as a `RawRecord` and written back byte for byte, so a whole save loads
and `to_bytes()` returns the file. A modeled record whose bytes do not come back out of its
model exactly is kept raw too (the reader checks each one).

All facts here are format facts, written in our own words. Sources: UESP's
"Morrowind Mod:File Format" notes, Dave Humphrey's `mw_esm.txt`, the Enchanted Editor template
`ESTemplate.ini` in Wrye Mash's repository (read for tags, sizes and layouts only), Morrowind.exe
in Ghidra (the player record's writer, `FUN_00566770`), and three saves from the game (9978, 892
and 4877 records; not in the repository). No OpenMW or MWSE code was read or used.

## Header (`TES3`)

After `HEDR` (file type 32 for a save) and the `MAST`/`DATA` pairs, a save has:

| Subrecord | Size | Read as | Source |
|---|---|---|---|
| `GMDT` | 124 | six floats, 64-byte cell name, a float, 32-byte player name | template, Humphrey |
| `SCRD` | 20 in the game's saves | raw bytes | both; meaning unknown |
| `SCRS` | 65,536 | raw bytes (the screenshot) | Humphrey ("possibly the screenshot"), template |

Disagreement: the template names the first three floats current health, maximum health and
the hour, and the last float the day; Humphrey lists the six leading floats and the last one as
unknown. `SaveGameData` uses the template's names for the first three (`current_health`,
`maximum_health`, `game_hour`), keeps the next three as `unknown_floats`, and calls the last
`day`. The health values match the player's `ACDT` in the three saves; the hour and day have not been checked. The days passed are also in the
`DaysPassed` global.

## Player (`PCDT`)

`PlayerData` keeps the subrecords in order as bytes and reads the known ones. The writer
(Ghidra, `FUN_00566770`, 0x566770) writes, in this order: `DNAM` per topic heard (string), `MNAM`,
`PNAM` (212 bytes), `SNAM` (360), `NAM9` (4), `RNAM` (16, only when some flag bits are set), `CNAM`
(4, the value of the player's "bounty" property, left out when 0), `BNAM` (birthsign id), `NAM0` to
`NAM3` (apparatus ids), `ENAM` and `LNAM` (8 bytes, two ints), `FNAM` (44 per faction), `AADT` (44),
`KNAM` (400, ten quick-key slots), `ANIS` (16), `WERE` (152).

`PNAM`, 212 bytes: bytes 0..4 are the player's flag word (known, certain); the rest is not
modeled. Seen in the writer: a byte at +4, 27 floats at +8, eight bytes at +116, a run of dwords
from +124 to +171, a 36-byte block at +172 copied from the player's actor, three bytes at +208.

Flag word bits the writer sets (from player fields): 0x1, 0x4, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200,
**0x400** (the "bounty suspended" byte, +0x668 of the player: certain, see
`viewer-shell/cs-ghidra/r48_crimes.md` 8.3), 0x800 (+0x669, not read), 0x1000, 0x2000, 0x4000,
0x8000, 0x10000, 0x20000, 0x40000, 0x80000, 0x100000. Only 0x400 has a name here.

`CNAM` as the bounty is read as the writer shows it (an int from the "bounty" property); the
layout of `PNAM` beyond the flag word is not decoded.

## Globals, journal, quests, kills, cells

| Record | Read as | Source |
|---|---|---|
| `GLOB` | `SaveGlobal`: `NAME`, `FNAM` (`s`, `l`, `f`), `FLTV`. The value is stored as a float for all three types, and many `short` globals hold bits that are no whole number (text left in memory), so the four bytes are kept | saves |
| `JOUR` | one `NAME`: the journal (HTML) in a buffer, text, NUL, zeros. The bytes after the text are kept | saves |
| `QUES` | a `NAME` (quest id) then one `DATA` (an info id) per entry | template, saves |
| `KLST` | `KNAM` (id) + `CNAM` (count) pairs; other subrecords before or after them are kept (the saves end it with a 4-byte `INTV` or `VTNI`) | template, saves |
| `CELL` | the cell's preamble, then references: an optional `NAM0`, `MVRF` and destination, a `FRMR`, and the subrecords after it | template, saves |

A `FRMR` is four bytes as in a plugin (index in the low 24 bits, master in the high 8) or, for a
master index past 255, eight: the master index, then the reference's index (saves: a load order
of 531 masters; the eight-byte ones have masters 257 to 526). Subrecords of a reference other than
`NAME`, `DATA`, `XSCL`, `DELE` are kept as bytes.

## The player's reference (`REFR`)

One record: `FRMR`, `NAME` (`PlayerSaveGame`), `STPR`, `ACDT`, `ACSC`, `ACSL`, `CHRD`, `ND3D`,
`DATA` and a few others. `PlayerReference` reads:

| From | Read as |
|---|---|
| `DATA` | position and rotation (the same position is at `SNAM` +12) |
| `ACDT` +40, +48, +56 | health, magicka, fatigue: current then maximum, floats (health matches the header) |
| `ACDT` +72 | carried weight and capacity (capacity is five times strength) |
| `ACDT` +80 | the eight attributes, current then base floats |
| `CHRD` | 27 skills, current then base ints, block first |

There is no cell here: the cell's name is in the header's `GMDT` and in `GAME`.

## Actors and containers (`NPCC`, `CREC`, `CNTC`)

`ActorChanges`: `NAME` (base id; `PlayerSaveGame` for the player), then `NPDT` (8 bytes, not
decoded) or `INDX` (instance number), then `XSCL` and AI packages, then the inventory: an `NPCO`
(count, 32-byte id) per stack, each followed by the data of particular items (`XIDX`, `SCRI`,
`SLCS`, `SLSD`, `SLFD`, `XCHG` charge, `XHLT` health, `XSOL` soul). Negative counts are a
merchant's restocking stock. After the items, `WIDX` (item index, data group or -1) lists what is
equipped; this reading comes from the saves (every index is in range and names wearable items).

## Spells, stolen items, game, map

| Record | Read as | Source |
|---|---|---|
| `SPLM` | per spell: `NAME` (number), `SPDT` (160: id at +4, caster at +52, source item at +84), then `NPDT` (56: who at +0, magnitude at +40) and `NAM0` per effect, `XNAM` | template, saves |
| `STLN` | `NAME` (item), then `ONAM` (owner) or `FNAM` (faction) | template, saves |
| `GAME` | one `GMDT` (96): the cell name in the first 64 bytes, the rest not decoded | template, saves |
| `FMAP` | `MAPH` (512, 9) and `MAPD` (786,432 bytes of pixels, kept as bytes) | Humphrey, saves |

A record in a shape other than these stays raw, and a modeled record that would not write back to
the same bytes is kept raw.

## Not modeled

`PROJ`, `SCPT` (script locals), `LEVC`/`LEVI` changes, changed base records (`NPC_`, `CREA`,
`DIAL`, `INFO`, `REGN`, ...), the custom records a save carries (spells, enchantments, alchemy),
and everything else: kept as bytes. The player's `PNAM` beyond the flag word, `SNAM`, `KNAM` and
the other `PCDT` subrecords are bytes too.

## Test data

`libs/esp/tests/save.rs` uses synthetic bytes. A test gated by `TES3_ESS_SAMPLE=path` runs on a
real save and prints, per record tag, how many there are and how many stayed raw.
