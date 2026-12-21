//! Morrowind saves (`.ess`): the header's save fields, the player record, and records the
//! reader does not model, which come back byte for byte. The real-file test runs on a save
//! named by `TES3_ESS_SAMPLE` (never committed) and passes without one.

use esp::GlobalValue;
use esp::TES3Object;
use esp::save::{PLAYER_FLAG_BOUNTY_SUSPENDED, SaveFile, SaveRecord};

fn sub(tag: [u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

fn record(tag: [u8; 4], body: &[u8]) -> Vec<u8> {
    [&tag[..], &u32::try_from(body.len()).unwrap().to_le_bytes(), &[0; 8], body].concat()
}

fn fixed(text: &str, n: usize) -> Vec<u8> {
    let mut v = text.as_bytes().to_vec();
    v.resize(n, 0);
    v
}

fn header_record() -> Vec<u8> {
    let mut hedr = Vec::new();
    hedr.extend_from_slice(&1.3f32.to_le_bytes());
    hedr.extend_from_slice(&32u32.to_le_bytes()); // a save's file type
    hedr.extend_from_slice(&fixed("Player", 32));
    hedr.extend_from_slice(&fixed("", 256));
    hedr.extend_from_slice(&7u32.to_le_bytes());
    let mut gmdt = Vec::new();
    for f in [40.0f32, 50.0, 13.5, 1.0, 2.0, 3.0] {
        gmdt.extend_from_slice(&f.to_le_bytes());
    }
    gmdt.extend_from_slice(&fixed("Balmora, Guild of Mages", 64));
    gmdt.extend_from_slice(&12.0f32.to_le_bytes());
    gmdt.extend_from_slice(&fixed("Oden Ilyas", 32));
    assert_eq!(gmdt.len(), 124);
    let body = [
        sub(*b"HEDR", &hedr),
        sub(*b"MAST", b"Morrowind.esm\0"),
        sub(*b"DATA", &79_837_557u64.to_le_bytes()),
        sub(*b"GMDT", &gmdt),
        sub(*b"SCRD", &[9; 20]),
        sub(*b"SCRS", &[1; 64]),
    ]
    .concat();
    record(*b"TES3", &body)
}

fn pnam(flags: u32) -> Vec<u8> {
    let mut v = vec![0u8; 212];
    v[..4].copy_from_slice(&flags.to_le_bytes());
    v[8] = 0x77;
    v
}

fn player_record(flags: u32, bounty: Option<i32>) -> Vec<u8> {
    let mut body = vec![sub(*b"DNAM", b"background greeting\0"), sub(*b"PNAM", &pnam(flags))];
    if let Some(b) = bounty {
        body.push(sub(*b"CNAM", &b.to_le_bytes()));
    }
    body.push(sub(*b"BNAM", b"wizard\0"));
    body.push(sub(*b"DNAM", b"latest rumors\0"));
    record(*b"PCDT", &body.concat())
}

fn sample() -> Vec<u8> {
    [
        header_record(),
        record(*b"ZZZZ", &sub(*b"NAME", b"a record type nobody models\0")),
        player_record(0x400 | 0x4, Some(250)),
        record(*b"QQQQ", &[1, 2, 3]), // not even subrecords
    ]
    .concat()
}

fn more_records() -> Vec<u8> {
    let global = record(
        *b"GLOB",
        &[
            sub(*b"NAME", b"DaysPassed\0"),
            sub(*b"FNAM", b"s"),
            sub(*b"FLTV", &12.0f32.to_le_bytes()),
        ]
        .concat(),
    );
    let journal = record(*b"JOUR", &sub(*b"NAME", b"<FONT>Day 12: I arrived.<BR>\r\n\0"));
    let quest = record(
        *b"QUES",
        &[
            sub(*b"NAME", b"A1_1_FindSpymaster\0"),
            sub(*b"DATA", b"1234567\0"),
            sub(*b"DATA", b"7654321\0"),
        ]
        .concat(),
    );
    let kills = record(
        *b"KLST",
        &[
            sub(*b"KNAM", b"rat\0"),
            sub(*b"CNAM", &3u32.to_le_bytes()),
            sub(*b"KNAM", b"cliff racer\0"),
            sub(*b"CNAM", &11u32.to_le_bytes()),
            sub(*b"INTV", &14u32.to_le_bytes()),
        ]
        .concat(),
    );
    let mut ref_data = Vec::new();
    for f in [100.0f32, 200.0, 300.0, 0.0, 0.0, 1.5] {
        ref_data.extend_from_slice(&f.to_le_bytes());
    }
    let cell = record(
        *b"CELL",
        &[
            sub(*b"NAME", b"\0"),
            sub(*b"DATA", &[0u8, 0, 0, 0, 255, 255, 255, 255, 7, 0, 0, 0]),
            sub(*b"FRMR", &0x0100_0005u32.to_le_bytes()),
            sub(*b"NAME", b"barrel_01\0"),
            sub(*b"DATA", &ref_data),
            sub(*b"XSCL", &1.25f32.to_le_bytes()),
            sub(*b"ACDT", &[7; 20]), // a save-only subrecord: kept as bytes
            sub(*b"NAM0", &1u32.to_le_bytes()),
            sub(*b"MVRF", &0x0200_0009u32.to_le_bytes()),
            sub(*b"CNDT", &[1, 0, 0, 0, 2, 0, 0, 0]),
            sub(*b"FRMR", &0x0200_0009u32.to_le_bytes()),
            sub(*b"NAME", b"rat\0"),
            sub(*b"DELE", &[0; 4]),
        ]
        .concat(),
    );
    [global, journal, quest, kills, cell].concat()
}

#[test]
fn globals_journal_quests_kills_and_cell_changes_are_read() {
    let bytes = [sample(), more_records()].concat();
    let save = SaveFile::from_bytes(&bytes).unwrap();
    assert_eq!(save.raw_records().count(), 2, "only the two unmodeled ones are raw");
    assert_eq!(save.to_bytes().unwrap(), bytes);

    let days = save.global("dayspassed").expect("GLOB");
    assert_eq!(days.value, GlobalValue::Short(12));

    assert!(save.journal().unwrap().text.starts_with("<FONT>Day 12"));

    let quest = save.quests().next().unwrap();
    assert_eq!(quest.name, "A1_1_FindSpymaster");
    assert_eq!(quest.entries, ["1234567", "7654321"]);

    let kills = save.kill_list().unwrap();
    assert_eq!(kills.kills, [("rat".to_string(), 3), ("cliff racer".to_string(), 11)]);
    assert_eq!(kills.after.len(), 1);

    let cell = save.cells().next().unwrap();
    assert_eq!(cell.name().as_deref(), Some(""));
    assert_eq!(cell.is_interior(), Some(false));
    assert_eq!(cell.grid(), Some((-1, 7)));
    assert_eq!(cell.references.len(), 2);
    let barrel = &cell.references[0];
    assert_eq!((barrel.master_index(), barrel.index()), (1, 5));
    assert_eq!(barrel.base_id().as_deref(), Some("barrel_01"));
    assert_eq!(barrel.position_rotation(), Some([100.0, 200.0, 300.0, 0.0, 0.0, 1.5]));
    assert_eq!(barrel.scale(), Some(1.25));
    assert!(barrel.find(b"ACDT").is_some() && !barrel.is_moved());
    let rat = &cell.references[1];
    assert!(rat.is_moved() && rat.is_deleted());
    assert_eq!(rat.prefix.len(), 3, "NAM0, MVRF and its destination come before the FRMR");
}

#[test]
fn shapes_the_models_do_not_cover_stay_raw() {
    let odd = [
        record(*b"JOUR", &[sub(*b"NAME", b"a\0"), sub(*b"NAME", b"b\0")].concat()),
        record(*b"QUES", &sub(*b"DATA", b"x\0")),
        record(
            *b"KLST",
            &[
                sub(*b"KNAM", b"a\0"),
                sub(*b"CNAM", &1u32.to_le_bytes()),
                sub(*b"XXXX", b""),
                sub(*b"KNAM", b"b\0"),
                sub(*b"CNAM", &2u32.to_le_bytes()),
            ]
            .concat(),
        ),
        record(*b"GLOB", &sub(*b"NAME", b"no value\0")),
    ]
    .concat();
    let save = SaveFile::from_bytes(&odd).unwrap();
    assert_eq!(save.raw_records().count(), 4);
    assert_eq!(save.to_bytes().unwrap(), odd);
}

#[test]
fn the_header_save_fields_are_read() {
    let save = SaveFile::from_bytes(&sample()).unwrap();
    let header = save.header().expect("TES3");
    assert_eq!(header.masters, [("Morrowind.esm".to_string(), 79_837_557)]);
    let game = save.game_data().expect("GMDT");
    assert_eq!(game.player_name.as_str(), "Oden Ilyas");
    assert_eq!(game.cell.as_str(), "Balmora, Guild of Mages");
    assert!((game.current_health - 40.0).abs() < f32::EPSILON);
    assert!((game.maximum_health - 50.0).abs() < f32::EPSILON);
    assert!((game.game_hour - 13.5).abs() < f32::EPSILON);
    let save_fields = header.save.as_ref().unwrap();
    assert_eq!(save_fields.screenshot_data.as_deref(), Some(&[9u8; 20][..]));
    assert_eq!(save_fields.screenshot.as_deref(), Some(&[1u8; 64][..]));
}

#[test]
fn the_player_record_is_read() {
    let save = SaveFile::from_bytes(&sample()).unwrap();
    let player = save.player().expect("PCDT");
    assert_eq!(player.player_flags(), Some(0x404));
    assert_eq!(player.bounty_suspended(), Some(true));
    assert_eq!(player.bounty(), 250);
    assert_eq!(player.birthsign().as_deref(), Some("wizard"));
    assert_eq!(player.topics(), ["background greeting", "latest rumors"]);

    let quiet = SaveFile::from_bytes(&player_record(0x4, None)).unwrap();
    let quiet = quiet.player().unwrap();
    assert_eq!(quiet.bounty_suspended(), Some(false));
    assert_eq!(quiet.bounty(), 0);
}

#[test]
fn a_whole_save_comes_back_byte_for_byte_with_unmodeled_records_kept() {
    let bytes = sample();
    let save = SaveFile::from_bytes(&bytes).unwrap();
    let tags: Vec<_> = save.records.iter().map(SaveRecord::tag).collect();
    assert_eq!(tags, [*b"TES3", *b"ZZZZ", *b"PCDT", *b"QQQQ"]);
    assert_eq!(save.raw_records().count(), 2);
    assert_eq!(save.to_bytes().unwrap(), bytes);
}

#[test]
fn a_changed_flag_word_is_written() {
    let mut save = SaveFile::from_bytes(&sample()).unwrap();
    for record in &mut save.records {
        if let SaveRecord::Player(p) = record {
            let flags = p.player_flags().unwrap() & !PLAYER_FLAG_BOUNTY_SUSPENDED;
            assert!(p.set_player_flags(flags));
        }
    }
    let again = SaveFile::from_bytes(&save.to_bytes().unwrap()).unwrap();
    assert_eq!(again.player().unwrap().bounty_suspended(), Some(false));
    assert_eq!(again.player().unwrap().player_flags(), Some(0x4));
}

#[test]
fn a_header_with_an_unexpected_gmdt_size_stays_raw() {
    let body = [sub(*b"HEDR", &[0; 300]), sub(*b"GMDT", &[0; 10])].concat();
    let bytes = record(*b"TES3", &body);
    let save = SaveFile::from_bytes(&bytes).unwrap();
    assert!(save.header().is_none());
    assert_eq!(save.to_bytes().unwrap(), bytes);
}

#[test]
fn a_record_past_the_end_of_the_file_is_an_error() {
    let mut bytes = sample();
    bytes.truncate(bytes.len() - 2);
    assert!(SaveFile::from_bytes(&bytes).is_err());
}

#[test]
fn a_plugin_header_has_no_save_fields() {
    let bytes = record(*b"TES3", &sub(*b"HEDR", &[0; 300]));
    let object: TES3Object = bytes_io::Reader::new(&bytes).load().unwrap();
    let TES3Object::Header(header) = object else { panic!() };
    assert!(header.save.is_none());
}

/// A real save, when `TES3_ESS_SAMPLE` names one.
#[test]
fn a_real_save_loads_and_round_trips() {
    let Some(path) = std::env::var_os("TES3_ESS_SAMPLE") else {
        return;
    };
    let bytes = std::fs::read(&path).unwrap();
    let save = SaveFile::from_bytes(&bytes).unwrap();
    assert_eq!(save.to_bytes().unwrap(), bytes, "round trip of {path:?}");
    let mut counts = std::collections::BTreeMap::<String, (usize, usize)>::new();
    for r in &save.records {
        let e = counts.entry(String::from_utf8_lossy(&r.tag()).into_owned()).or_default();
        e.0 += 1;
        e.1 += usize::from(matches!(r, SaveRecord::Raw(_)));
    }
    eprintln!(
        "{path:?}: {} records; tag -> (count, kept raw): {counts:?}",
        save.records.len()
    );
    if let Some(game) = save.game_data() {
        eprintln!("player {:?} in {:?}", game.player_name.as_str(), game.cell.as_str());
    }
    if let Some(player) = save.player() {
        eprintln!("flags {:?} bounty {}", player.player_flags(), player.bounty());
    }
}
