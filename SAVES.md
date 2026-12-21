# Morrowind saves (`.ess`)

`esp::save::SaveFile` reads a Morrowind save. A save has the same record and subrecord
framing as a plugin (tag, size, two header words, body), with a `TES3` record first; its other
record types are not `TES3Object` variants, so it is not a `Plugin`. Every record the reader
does not model is kept as a `RawRecord` and written back byte for byte, so a whole save loads
and `to_bytes()` returns the file. A modeled record whose bytes do not come back out of its
model exactly is kept raw too (the reader checks each one).

All facts here are format facts, written in our own words. Sources: UESP's
"Morrowind Mod:File Format" notes (`[ESS]` tags; the page could not be fetched while writing
this, so the coordinator's description was used), Dave Humphrey's `mw_esm.txt` (read), the
Enchanted Editor template `ESTemplate.ini` in Wrye Mash's repository (read for tags, sizes and
layouts only), and Morrowind.exe in Ghidra (the player record's writer, `FUN_00566770`).
No OpenMW or MWSE code was read or used.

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
`day`; none of them has been checked against a real save here. The days passed are also in the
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
record layout of `PNAM` beyond the flag word is not confirmed against a real save.

## Globals, journal, quests, kills, cells

| Record | Read as | Source |
|---|---|---|
| `GLOB` | the plugin's `GlobalVariable` (`NAME`, `FNAM`, `FLTV`) | both documents; same layout as a plugin |
| `JOUR` | exactly one `NAME`: the whole journal text (HTML) | Humphrey, template |
| `QUES` | a `NAME` (quest id) then one `DATA` (an info id) per entry | template; Humphrey ("possibly") |
| `KLST` | `KNAM` (creature or NPC id) + `CNAM` (4 bytes: count) pairs; other subrecords before the first pair or after the last are kept as they are (the template lists an `INTV` for the kill list) | both |
| `CELL` | the cell's `NAME`/`DATA`/... preamble, then references: an optional `NAM0`, `MVRF` and destination, a `FRMR`, and the subrecords after it | template (cell and `REFR` lists), plugin layout |

A record in any other shape stays raw; none of `JOUR`, `QUES`, `KLST` has been checked against a real
save (there was none), so the check that a modeled record writes back to the same bytes is what
protects a wrong guess. A save-only subrecord inside a reference (`ACDT`, `ACSC`, `ACSL`, `CHRD`,
`CSTN`, `CSHN`, `FGTN`, `ANIS`, `WNAM`, `XHLT`, `XIDX`, ...) is kept as bytes; so is the `MVRF`
destination (the template lists `MPCD`/`MPNT` map-note subrecords of `CELL` as well). The reference
methods read `NAME` (base id), `DATA` (position and rotation), `XSCL`, `DELE`, and the `FRMR`
packing (index in the low 24 bits, master in the high 8; same as a plugin).

## Not modeled

`NPCC`, `CREC`, `CNTC` (changed actors, creatures, containers), `FMAP` (the map), `SPLM`, `STLN`,
`PROJ`, `GAME`, `SCPT` (script locals), `SLCS`/`SLCD`, `LEVC`/`LEVI` changes, the custom records a
save carries (spells, enchantments, alchemy, with their numeric ids), and everything else: kept
as bytes. The player's `PNAM` beyond the flag word, `SNAM`, `KNAM` and the other `PCDT`
subrecords are bytes too.

## Test data

No Morrowind `.ess` was on the device (the Morrowind folder was not mounted; the saves folder
holds OpenMW `.omwsave` files). `libs/esp/tests/save.rs` uses synthetic bytes, and a test gated
by `TES3_ESS_SAMPLE=path` runs on a real save when one is available. tes3cmd-rs's
`tests/data/all_records.ess` is a synthetic file (one of every record type) and loads and
round-trips.
