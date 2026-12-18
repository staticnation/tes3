//! A reference the Construction Set marks "initially disabled" carries a one-byte `ZNAM`
//! (value 0) after its `TNAM` and before its `DATA` or `DELE`. Without it, the reader
//! refused the whole cell (`Unexpected Tag: REFR::ZNAM`).

use bytes_io::{Reader, Writer};
use esp::{Cell, TES3Object};

fn sub(tag: [u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

fn reference(index: u32, id: &str, disabled: bool, deleted: bool) -> Vec<u8> {
    let mut out = sub(*b"FRMR", &index.to_le_bytes());
    out.extend(sub(*b"NAME", format!("{id}\0").as_bytes()));
    out.extend(sub(*b"TNAM", b"trap_fire00\0"));
    if disabled {
        out.extend(sub(*b"ZNAM", &[0]));
    }
    if deleted {
        out.extend(sub(*b"DELE", &[0; 4]));
    } else {
        out.extend(sub(*b"DATA", &[0; 24]));
    }
    out
}

fn cell(refs: &[Vec<u8>]) -> Vec<u8> {
    let mut body = sub(*b"NAME", b"Hall\0");
    body.extend(sub(*b"DATA", &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    for r in refs {
        body.extend_from_slice(r);
    }
    [
        &b"CELL"[..],
        &u32::try_from(body.len()).unwrap().to_le_bytes(),
        &[0; 8],
        &body,
    ]
    .concat()
}

fn read(bytes: &[u8]) -> Cell {
    match Reader::new(bytes).load::<TES3Object>().unwrap() {
        TES3Object::Cell(cell) => cell,
        _ => panic!("not a cell"),
    }
}

fn write(cell: Cell) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer.save(&TES3Object::Cell(cell)).unwrap();
    writer.cursor.into_inner()
}

#[test]
fn an_initially_disabled_reference_reads_and_writes_back() {
    let bytes = cell(&[
        reference(1, "chair", false, false),
        reference(2, "ghost", true, false),
        reference(3, "gone", true, true),
    ]);
    let read_back = read(&bytes);
    let disabled = |i: u32| read_back.references[&(0, i)].disabled();
    assert!(!disabled(1) && disabled(2) && disabled(3));
    assert!(read_back.references[&(0, 3)].deleted());

    // Written back, byte for byte: ZNAM after TNAM, before DATA or DELE.
    assert_eq!(write(read_back.clone()), bytes);

    // Cleared, the ZNAM goes.
    let mut cleared = read_back;
    cleared.references.get_mut(&(0, 2)).unwrap().disabled = None;
    let ghost = cleared.references[&(0, 2)].clone();
    assert!(!read(&write(cleared)).references[&(0, 2)].disabled());
    assert!(!ghost.disabled());
}
