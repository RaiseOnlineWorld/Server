//! Recovery of rows from cached SQLite b-tree pages (synthetic page-cache slots).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::*;
use ro_ramtables::build::BuildSpec;
use ro_ramtables::minidump::Minidump;
use ro_ramtables::pages::recover;
use ro_ramtables::schema::Schema;

const PAGE: usize = 1024;
const SLOT_HEADER: u64 = 1232;
const PGNO_OFFSET: u64 = 56;

enum V {
    Null,
    I(i64),
    F(f64),
    T(&'static str),
}

fn varint(mut v: u64) -> Vec<u8> {
    let mut out = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        out.push(0x80 | (v & 0x7F) as u8);
        v >>= 7;
    }
    out.reverse();
    out
}

fn record(vals: &[V]) -> Vec<u8> {
    let mut types = Vec::new();
    let mut body = Vec::new();
    for v in vals {
        match v {
            V::Null => types.push(0),
            V::I(i) => {
                types.push(6);
                body.extend_from_slice(&i.to_be_bytes());
            }
            V::F(f) => {
                types.push(7);
                body.extend_from_slice(&f.to_be_bytes());
            }
            V::T(s) => {
                types.push(13 + 2 * s.len() as u64);
                body.extend_from_slice(s.as_bytes());
            }
        }
    }
    let mut header: Vec<u8> = types.iter().flat_map(|t| varint(*t)).collect();
    let mut out = varint(header.len() as u64 + 1);
    out.append(&mut header);
    out.extend(body);
    out
}

fn leaf(rows: &[(u64, Vec<V>)]) -> Vec<u8> {
    let mut page = vec![0u8; PAGE];
    page[0] = 13;
    page[3..5].copy_from_slice(&(rows.len() as u16).to_be_bytes());
    let mut end = PAGE;
    for (i, (rowid, vals)) in rows.iter().enumerate() {
        let rec = record(vals);
        let mut cell = varint(rec.len() as u64);
        cell.extend(varint(*rowid));
        cell.extend(rec);
        end -= cell.len();
        page[end..end + cell.len()].copy_from_slice(&cell);
        page[8 + 2 * i..10 + 2 * i].copy_from_slice(&(end as u16).to_be_bytes());
    }
    page[5..7].copy_from_slice(&(end as u16).to_be_bytes());
    page
}

/// A page-cache slot: the page, then the page header whose first words point back at the slot.
fn slot(m: &mut Mem, page: &[u8], pgno: u32) {
    let s = m.alloc(SLOT_HEADER + 64);
    m.put(s, page);
    let h = s + SLOT_HEADER;
    m.put_u64(h, s);
    m.put_u64(h + 8, s + PAGE as u64);
    m.put_u32(h + PGNO_OFFSET, pgno);
}

fn spec() -> BuildSpec {
    BuildSpec::parse(&format!(
        "{}\n[pages]\npage_size = 1024\nslot_header = {SLOT_HEADER}\npgno_offset = {PGNO_OFFSET}\n",
        build_header()
    ))
    .unwrap()
}

#[test]
fn rows_of_cached_pages_are_assigned_by_root_page_and_by_shape_and_compared_with_ram() {
    let mut m = Mem::new();
    // Root page 2 of T_ITEM (a single-leaf table): rowid 10 is also in RAM, rowid 40 is not.
    let p2 = leaf(&[
        (
            10,
            vec![
                V::Null,
                V::T("Alpha"),
                V::I(1),
                V::F(5736.96826171875),
                V::I(7),
            ],
        ),
        (
            40,
            vec![V::Null, V::T("Hidden"), V::I(2), V::F(0.5), V::I(0)],
        ),
    ]);
    slot(&mut m, &p2, 2);
    // An orphan leaf whose records only fit T_ARR (two integers).
    slot(
        &mut m,
        &leaf(&[(1, vec![V::I(1), V::I(9)]), (2, vec![V::I(2), V::I(7)])]),
        77,
    );
    // A slot whose page is not a b-tree page.
    slot(&mut m, &vec![0xEEu8; PAGE], 78);
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("p.dmp");
    m.write(&p);
    let ram = dir.path().join("ram");
    std::fs::create_dir(&ram).unwrap();
    std::fs::write(
        ram.join("T_ITEM.jsonl"),
        "{\"Num\":10,\"Name\":\"Alpha\",\"Kind\":1,\"Rate\":5736.9683}\n",
    )
    .unwrap();
    std::fs::write(
        ram.join("T_ARR.jsonl"),
        "{\"Id\":1,\"Code\":9}\n{\"Id\":2,\"Code\":7}\n",
    )
    .unwrap();
    let dump = Minidump::open(&p).unwrap();
    let r = recover(&dump, &spec(), &Schema::parse(SCHEMA).unwrap(), Some(&ram)).unwrap();

    let item = r.tables.iter().find(|t| t.entry.name == "T_ITEM").unwrap();
    let rows: Vec<String> = item.rows.iter().map(|v| v.to_json()).collect();
    assert_eq!(
        rows,
        [
            r#"{"_rowid":10,"Num":10,"Name":"Alpha","Kind":1,"Rate":5736.96826171875,"Extra":7,"_matches_ram":true}"#
        ]
    );
    let unmatched: Vec<String> = item.unmatched.iter().map(|v| v.to_json()).collect();
    assert_eq!(
        unmatched,
        [
            r#"{"_rowid":40,"Num":40,"Name":"Hidden","Kind":2,"Rate":0.5,"Extra":0,"_matches_ram":false}"#
        ],
        "rows without an equal RAM row are kept apart"
    );
    assert_eq!(item.entry.assigned_by, ["root_page"]);
    assert_eq!(item.entry.rows_equal_to_ram, 1);
    assert_eq!(item.entry.rows_not_in_ram, 1);
    assert_eq!(item.entry.columns_not_in_ram, ["Extra"]);
    assert!(item.entry.complete, "root page 2 is a cached leaf");

    let arr = r.tables.iter().find(|t| t.entry.name == "T_ARR").unwrap();
    assert_eq!(arr.entry.assigned_by, ["shape"]);
    assert_eq!(arr.entry.rows_equal_to_ram, 2);
    assert!(!arr.entry.complete, "T_ARR has no root page in the schema");
    assert_eq!(r.slots, 3);
    assert_eq!(r.unparsed_pages, 1);
}

#[test]
fn a_record_with_huge_serial_types_is_an_error_not_a_panic() {
    // One cell: payload 20, rowid 1, record header with two serial types of about 2^63 bytes each.
    let mut page = vec![0u8; PAGE];
    page[0] = 13;
    page[3..5].copy_from_slice(&1u16.to_be_bytes());
    let huge = [0xFFu8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F];
    let mut rec = vec![19u8];
    rec.extend_from_slice(&huge);
    rec.extend_from_slice(&huge);
    let mut cell = vec![rec.len() as u8, 1];
    cell.extend(rec);
    let at = PAGE - cell.len();
    page[at..].copy_from_slice(&cell);
    page[8..10].copy_from_slice(&(at as u16).to_be_bytes());
    page[5..7].copy_from_slice(&(at as u16).to_be_bytes());
    assert!(ro_ramtables::sqlite_page::parse(&page, 0).is_err());
}

// --- the client's own schema (sqlite_master) ---------------------------------------------------------

/// Bytes of a payload that stay on a 1024-byte leaf page when it is too long for it (SQLite's rule).
fn local_length(payload: usize) -> usize {
    let (most, least) = (PAGE - 35, (PAGE - 12) * 32 / 255 - 23);
    if payload <= most {
        return payload;
    }
    let k = least + (payload - least) % (PAGE - 4);
    if k <= most { k } else { least }
}

/// A leaf page of `sqlite_master`, whose header starts at `at`; a long record continues at the overflow
/// page given with it. Returns the page and what belongs on the overflow pages.
fn schema_leaf(at: usize, rows: &[(Vec<V>, u32)]) -> (Vec<u8>, Vec<(u32, Vec<u8>)>) {
    let mut page = vec![0u8; PAGE];
    let mut spilled = Vec::new();
    page[at] = 13;
    page[at + 3..at + 5].copy_from_slice(&(rows.len() as u16).to_be_bytes());
    let mut end = PAGE;
    for (i, (values, overflow)) in rows.iter().enumerate() {
        let rec = record(values);
        let local = local_length(rec.len());
        let mut cell = varint(rec.len() as u64);
        cell.extend(varint(i as u64 + 1));
        cell.extend_from_slice(&rec[..local]);
        if local < rec.len() {
            cell.extend_from_slice(&overflow.to_be_bytes());
            let mut next = vec![0u8; PAGE];
            next[4..4 + rec.len() - local].copy_from_slice(&rec[local..]);
            spilled.push((*overflow, next));
        }
        end -= cell.len();
        page[end..end + cell.len()].copy_from_slice(&cell);
        let pointer = at + 8 + 2 * i;
        page[pointer..pointer + 2].copy_from_slice(&(end as u16).to_be_bytes());
    }
    (page, spilled)
}

fn master(kind: &'static str, name: &'static str, root: i64, sql: V) -> Vec<V> {
    vec![V::T(kind), V::T(name), V::T(name), V::I(root), sql]
}

const SHORT_SQL: &str = "CREATE TABLE A (Id INTEGER,\r\n Name TEXT)";

/// A text of 1300 bytes: with the other columns more than one page holds.
fn long_sql() -> &'static str {
    let columns: Vec<String> = (0..80).map(|n| format!("Column{n:02} INTEGER")).collect();
    let mut sql = format!("CREATE TABLE LONG ({})", columns.join(","));
    assert!(sql.len() > 1024 && sql.len() < 1500, "{}", sql.len());
    sql.push_str(&" ".repeat(1500 - sql.len()));
    sql.leak()
}

/// The schema a dump gives whose page 1 holds an index without text, a short and a long table; with or
/// without the overflow page of the long one.
fn schema_of(with_overflow: bool, known: &str) -> ro_ramtables::schema_pages::ClientSchema {
    let (page, spilled) = schema_leaf(
        100,
        &[
            (master("table", "A", 5, V::T(SHORT_SQL)), 0),
            (master("index", "sqlite_autoindex_A_1", 6, V::Null), 0),
            (master("table", "LONG", 7, V::T(long_sql())), 9),
        ],
    );
    let mut m = Mem::new();
    slot(&mut m, &page, 1);
    if with_overflow {
        assert_eq!(spilled.len(), 1, "vacuum guard: the long text does not fit");
        slot(&mut m, &spilled[0].1, spilled[0].0);
    }
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    ro_ramtables::schema_pages::read_schema(&dump, &spec(), known).unwrap()
}

#[test]
fn a_schema_whose_overflow_pages_are_cached_is_read_whole() {
    use ro_ramtables::schema_pages::Origin;
    let schema = schema_of(true, "");
    assert!(schema.is_complete(), "{schema:?}");
    let found: Vec<_> = schema
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.root_page, e.sql.as_str(), e.origin))
        .collect();
    assert_eq!(
        found,
        [
            ("A", 5, SHORT_SQL, Origin::Read),
            ("LONG", 7, long_sql(), Origin::Read)
        ]
    );
    let text = schema.text();
    assert!(text.starts_with(&format!("-- table A rootpage=5\n{SHORT_SQL};\n\n")));
    let parsed = Schema::parse(&text).unwrap();
    assert_eq!(parsed.table("LONG").unwrap().root_page, Some(7));
    assert_eq!(parsed.table("LONG").unwrap().columns.len(), 80);
}

#[test]
fn a_text_cut_off_by_a_missing_page_is_the_known_one_only_when_nothing_differs() {
    use ro_ramtables::schema_pages::Origin;
    let known = schema_of(true, "").text();
    let schema = schema_of(false, &known);
    assert!(schema.is_complete(), "{schema:?}");
    assert_eq!(schema.entries[1].origin, Origin::Known);
    assert_eq!(
        schema.text(),
        known,
        "the next patch starts from the same text"
    );

    // The prototype's file: every line feed has a carriage return more.
    let text_mode = known.replace('\n', "\r\n");
    let schema = schema_of(false, &text_mode);
    assert_eq!(schema.text(), known);

    // A new column makes the text longer, another beginning or root page is another table.
    for (from, to, why) in [
        ("Column79 INTEGER", "Column79 INTEGER, New INT", "bytes"),
        (
            "TABLE LONG (Column00",
            "TABLE LONG (Column99",
            "differently",
        ),
        (
            "LONG rootpage=7",
            "LONG rootpage=8",
            "root page was 8 and is 7",
        ),
        ("-- table LONG", "-- table OTHER", "not in the known schema"),
    ] {
        let changed = known.replace(from, to);
        assert_ne!(changed, known, "the edit changed nothing");
        let schema = schema_of(false, &changed);
        assert!(!schema.is_complete());
        let [unread] = &schema.unread[..] else {
            panic!("{schema:?}")
        };
        assert_eq!((unread.name.as_str(), unread.length), ("LONG", 1500));
        assert!(unread.why.contains(why), "{}", unread.why);
        assert!(unread.beginning.starts_with("CREATE TABLE LONG (Column00"));
    }
}

#[test]
fn a_dump_without_the_schema_pages_is_not_complete() {
    let mut m = Mem::new();
    slot(&mut m, &leaf(&[(1, vec![V::I(1)])]), 77);
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    let schema = ro_ramtables::schema_pages::read_schema(&dump, &spec(), "").unwrap();
    assert!(!schema.is_complete());
    assert_eq!(schema.missing_pages, [1]);
}
