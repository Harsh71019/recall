//! Builds small `.apkg` packages in Anki's legacy (schema 11) and current
//! (schema 18, zstd) layouts and checks what Recall reads from them.

use std::io::Write;

use recall_import::{Kind, read_apkg};
use rusqlite::{Connection, params};

const DAY: i64 = 86_400_000;
const T0: i64 = 1_790_000_000_000;
const BASIC: i64 = 1001;
const CLOZE: i64 = 1002;
const DECK: i64 = 77;

const CORE_TABLES: &str = "
CREATE TABLE notes (id integer primary key, guid text not null, mid integer not null, mod integer not null,
  usn integer not null, tags text not null, flds text not null, sfld integer not null, csum integer not null,
  flags integer not null, data text not null);
CREATE TABLE cards (id integer primary key, nid integer not null, did integer not null, ord integer not null,
  mod integer not null, usn integer not null, type integer not null, queue integer not null, due integer not null,
  ivl integer not null, factor integer not null, reps integer not null, lapses integer not null, left integer not null,
  odue integer not null, odid integer not null, flags integer not null, data text not null);
CREATE TABLE revlog (id integer primary key, cid integer not null, usn integer not null, ease integer not null,
  ivl integer not null, lastIvl integer not null, factor integer not null, time integer not null, type integer not null);";

fn content(connection: &Connection) {
    let note = |id: i64, guid: &str, model: i64, fields: &[&str]| {
        connection
            .execute(
                "INSERT INTO notes VALUES (?1,?2,?3,0,0,'',?4,'',0,0,'')",
                params![id, guid, model, fields.join("\x1f")],
            )
            .unwrap();
    };
    let card = |id: i64, note: i64, ord: i64, queue: i64| {
        connection
            .execute(
                "INSERT INTO cards VALUES (?1,?2,?3,?4,0,0,0,?5,0,0,0,0,0,0,0,0,0,'')",
                params![id, note, DECK, ord, queue],
            )
            .unwrap();
    };
    note(
        1,
        "g-basic",
        BASIC,
        &[
            "Window <b>shrinks</b> when?",
            "When the invariant breaks&nbsp;<br>(duplicate seen)",
        ],
    );
    card(11, 1, 0, 2);
    card(12, 1, 1, -1); // reversed card, suspended
    note(
        2,
        "g-cloze",
        CLOZE,
        &["{{c1::Raft}} elects a {{c2::leader::role}}", "Ongaro 2014"],
    );
    card(21, 2, 0, 2);
    card(22, 2, 1, 0);
    note(3, "g-empty", BASIC, &["Only a front", ""]);
    card(31, 3, 0, 0);
    let review = |at: i64, card: i64, ease: i64, interval: i64, kind: i64| {
        connection
            .execute(
                "INSERT INTO revlog VALUES (?1,?2,0,?3,?4,0,2500,5000,?5)",
                params![at, card, ease, interval, kind],
            )
            .unwrap();
    };
    review(T0, 11, 3, -600, 0);
    review(T0 + DAY, 11, 3, 3, 1);
    review(T0 + 4 * DAY, 11, 1, -600, 1);
    review(T0 + 5 * DAY, 11, 0, 7, 4); // manual reschedule: not a recall event
}

fn legacy_collection(path: &std::path::Path) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(CORE_TABLES).unwrap();
    connection.execute_batch(
        "CREATE TABLE col (id integer primary key, crt integer not null, mod integer not null, scm integer not null,
           ver integer not null, dty integer not null, usn integer not null, ls integer not null, conf text not null,
           models text not null, decks text not null, dconf text not null, tags text not null);",
    ).unwrap();
    let models = serde_json::json!({
        BASIC.to_string(): { "type": 0, "flds": [{"name": "Back", "ord": 1}, {"name": "Front", "ord": 0}],
          "tmpls": [{"ord": 0, "qfmt": "{{Front}}", "afmt": "{{FrontSide}}<hr id=answer>{{Back}}"},
                    {"ord": 1, "qfmt": "{{Back}}", "afmt": "{{FrontSide}}<hr id=answer>{{Front}}"}] },
        CLOZE.to_string(): { "type": 1, "flds": [{"name": "Text", "ord": 0}, {"name": "Back Extra", "ord": 1}],
          "tmpls": [{"ord": 0, "qfmt": "{{cloze:Text}}", "afmt": "{{cloze:Text}}<br>{{Back Extra}}"}] },
    });
    let decks = serde_json::json!({ DECK.to_string(): { "name": "DSA::Sliding windows" } });
    connection
        .execute(
            "INSERT INTO col VALUES (1,0,0,0,11,0,0,0,'{}',?1,?2,'{}','{}')",
            params![models.to_string(), decks.to_string()],
        )
        .unwrap();
    content(&connection);
}

fn field(number: u8, text: &str) -> Vec<u8> {
    let mut bytes = vec![(number << 3) | 2, text.len() as u8];
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

fn current_collection(path: &std::path::Path) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(CORE_TABLES).unwrap();
    connection.execute_batch(
        "CREATE TABLE notetypes (id integer primary key, name text not null, mtime_secs integer not null, usn integer not null, config blob not null);
         CREATE TABLE fields (ntid integer not null, ord integer not null, name text not null, config blob not null, primary key (ntid, ord));
         CREATE TABLE templates (ntid integer not null, ord integer not null, name text not null, mtime_secs integer not null, usn integer not null, config blob not null, primary key (ntid, ord));
         CREATE TABLE decks (id integer primary key not null, name text not null, mtime_secs integer not null, usn integer not null, common blob not null, kind blob not null);",
    ).unwrap();
    // Notetype.Config: kind as field 1 (omitted when 0, as protobuf does), css as field 3.
    let mut cloze_config = vec![0x08, 0x01];
    cloze_config.extend(field(3, ".card {}"));
    for (id, config) in [(BASIC, field(3, ".card {}")), (CLOZE, cloze_config)] {
        connection
            .execute(
                "INSERT INTO notetypes VALUES (?1,'n',0,0,?2)",
                params![id, config],
            )
            .unwrap();
    }
    for (id, ord, name) in [
        (BASIC, 0, "Front"),
        (BASIC, 1, "Back"),
        (CLOZE, 0, "Text"),
        (CLOZE, 1, "Back Extra"),
    ] {
        connection
            .execute(
                "INSERT INTO fields VALUES (?1,?2,?3,x'')",
                params![id, ord, name],
            )
            .unwrap();
    }
    for (id, ord, question, answer) in [
        (BASIC, 0, "{{Front}}", "{{FrontSide}}<hr id=answer>{{Back}}"),
        (BASIC, 1, "{{Back}}", "{{FrontSide}}<hr id=answer>{{Front}}"),
        (
            CLOZE,
            0,
            "{{cloze:Text}}",
            "{{cloze:Text}}<br>{{Back Extra}}",
        ),
    ] {
        let mut config = field(1, question);
        config.extend(field(2, answer));
        connection
            .execute(
                "INSERT INTO templates VALUES (?1,?2,'t',0,0,?3)",
                params![id, ord, config],
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO decks VALUES (?1,?2,0,0,x'',x'')",
            params![DECK, "DSA\x1fSliding windows"],
        )
        .unwrap();
    content(&connection);
}

fn package(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn temp(name: &str) -> std::path::PathBuf {
    let path =
        std::env::temp_dir().join(format!("recall-import-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn check(bytes: &[u8]) {
    let package = read_apkg(bytes).unwrap();
    assert_eq!(package.empty, 1, "the note with an empty back is skipped");
    assert_eq!(package.cards.len(), 4);
    let card = |key: &str| package.cards.iter().find(|card| card.key == key).unwrap();

    let forward = card("anki:g-basic:0");
    assert_eq!(forward.deck, "DSA::Sliding windows");
    assert_eq!(forward.kind, Kind::Basic);
    assert_eq!(forward.front, "Window shrinks when?");
    assert_eq!(forward.back, "When the invariant breaks\n(duplicate seen)");
    assert!(!forward.suspended);
    let grades: Vec<u8> = forward.reviews.iter().map(|review| review.grade).collect();
    assert_eq!(grades, [3, 3, 1], "manual reschedules are excluded");
    assert_eq!(forward.reviews[1].anki_due_at, T0 + DAY + 3 * DAY);
    assert_eq!(forward.reviews[0].anki_due_at, T0 + 600_000);

    let reversed = card("anki:g-basic:1");
    assert_eq!(
        (reversed.front.as_str(), reversed.back.as_str()),
        (
            "When the invariant breaks\n(duplicate seen)",
            "Window shrinks when?"
        )
    );
    assert!(reversed.suspended);

    let first = card("anki:g-cloze:0");
    assert_eq!(first.kind, Kind::Cloze);
    assert_eq!(first.front, "[…] elects a leader");
    assert_eq!(first.back, "Raft elects a leader\nOngaro 2014");
    assert_eq!(card("anki:g-cloze:1").front, "Raft elects a [role]");
}

#[test]
fn reads_legacy_collection() {
    let path = temp("legacy.anki2");
    legacy_collection(&path);
    let bytes = std::fs::read(&path).unwrap();
    check(&package(&[
        ("collection.anki2", bytes.clone()),
        ("media", b"{}".to_vec()),
    ]));
    check(&package(&[("collection.anki21", bytes)]));
    let _ = std::fs::remove_file(path);
}

#[test]
fn prefers_current_zstd_collection_over_placeholder() {
    let path = temp("current.anki21b");
    current_collection(&path);
    let compressed = zstd::encode_all(std::fs::read(&path).unwrap().as_slice(), 3).unwrap();
    // Newer exports also carry a legacy file that only says to upgrade Anki.
    let placeholder = temp("placeholder.anki2");
    Connection::open(&placeholder)
        .unwrap()
        .execute_batch("CREATE TABLE col (id integer);")
        .unwrap();
    check(&package(&[
        ("collection.anki2", std::fs::read(&placeholder).unwrap()),
        ("collection.anki21b", compressed),
    ]));
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(placeholder);
}

#[test]
fn rejects_files_that_are_not_packages() {
    assert!(read_apkg(b"not a zip").is_err());
    assert!(read_apkg(&package(&[("readme.txt", b"hi".to_vec())])).is_err());
}

/// Writes the fixtures to `$RECALL_APKG_OUT` for end-to-end checks:
/// `RECALL_APKG_OUT=/tmp/x cargo test -p recall-import -- --ignored write_fixtures`
#[test]
#[ignore]
fn write_fixtures() {
    let Ok(out) = std::env::var("RECALL_APKG_OUT") else {
        return;
    };
    let out = std::path::Path::new(&out);
    let legacy = temp("fixture-legacy.anki2");
    legacy_collection(&legacy);
    std::fs::write(
        out.join("legacy.apkg"),
        package(&[("collection.anki2", std::fs::read(&legacy).unwrap())]),
    )
    .unwrap();
    let current = temp("fixture-current.anki21b");
    current_collection(&current);
    let compressed = zstd::encode_all(std::fs::read(&current).unwrap().as_slice(), 3).unwrap();
    std::fs::write(
        out.join("current.apkg"),
        package(&[("collection.anki21b", compressed)]),
    )
    .unwrap();
}
