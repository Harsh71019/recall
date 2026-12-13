//! Reads Anki `.apkg` packages into plain cards with their review history.
//!
//! Supports the legacy collection (`collection.anki2` / `collection.anki21`, note types
//! as JSON in `col.models`) and the current one (`collection.anki21b`, zstd-compressed,
//! note types and templates in tables with protobuf configs). Media is not imported:
//! images become `[image]` and sounds are dropped.

mod html;
mod template;

use std::collections::HashMap;
use std::io::{Cursor, Read};

use rusqlite::{Connection, OpenFlags};

pub use html::to_text;

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Basic,
    Cloze,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub reviewed_at: i64,
    pub grade: u8,
    /// When Anki had scheduled the next review after this one, in epoch ms.
    pub anki_due_at: i64,
}

#[derive(Debug, Clone)]
pub struct Card {
    /// Stable across re-exports of the same collection: note GUID and card ordinal.
    pub key: String,
    pub deck: String,
    pub kind: Kind,
    pub front: String,
    pub back: String,
    pub suspended: bool,
    pub reviews: Vec<Review>,
}

#[derive(Debug, Default)]
pub struct Package {
    pub cards: Vec<Card>,
    /// Cards that rendered to an empty side and were left out.
    pub empty: usize,
}

#[derive(Debug)]
pub enum Error {
    NotAnkiPackage,
    UnsupportedCollection(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAnkiPackage => {
                formatter.write_str("This file is not an Anki package (.apkg).")
            }
            Self::UnsupportedCollection(detail) => {
                write!(formatter, "The Anki collection could not be read: {detail}")
            }
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::UnsupportedCollection(error.to_string())
    }
}

struct NoteType {
    cloze: bool,
    fields: Vec<String>,
    /// (question, answer) templates by ordinal.
    templates: Vec<(String, String)>,
}

/// Parses an `.apkg` file held in memory.
pub fn read_apkg(bytes: &[u8]) -> Result<Package, Error> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::NotAnkiPackage)?;
    let mut collection = None;
    for (name, compressed) in [
        ("collection.anki21b", true),
        ("collection.anki21", false),
        ("collection.anki2", false),
    ] {
        if let Ok(mut file) = archive.by_name(name) {
            let mut data = Vec::new();
            file.read_to_end(&mut data)
                .map_err(|_| Error::NotAnkiPackage)?;
            if compressed {
                data = zstd::decode_all(data.as_slice())
                    .map_err(|error| Error::UnsupportedCollection(error.to_string()))?;
            }
            collection = Some(data);
            break;
        }
    }
    let data = collection.ok_or(Error::NotAnkiPackage)?;
    let path = std::env::temp_dir().join(format!(
        "recall-anki-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos())
    ));
    std::fs::write(&path, &data)
        .map_err(|error| Error::UnsupportedCollection(error.to_string()))?;
    let result = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(Error::from)
        .and_then(|connection| read_collection(&connection));
    let _ = std::fs::remove_file(&path);
    result
}

fn has_table(connection: &Connection, name: &str) -> Result<bool, Error> {
    Ok(connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |row| row.get::<_, i64>(0),
    )? > 0)
}

fn read_collection(connection: &Connection) -> Result<Package, Error> {
    let (types, decks) = if has_table(connection, "notetypes")? {
        (current_note_types(connection)?, current_decks(connection)?)
    } else {
        legacy_types_and_decks(connection)?
    };
    let mut history: HashMap<i64, Vec<Review>> = HashMap::new();
    {
        // Learning, review, relearning and filtered-deck reviews with a real answer.
        // Manual reschedules (type 4+) and ease 0 are not recall events.
        let mut statement = connection.prepare(
            "SELECT cid, id, ease, ivl FROM revlog WHERE ease BETWEEN 1 AND 4 AND type BETWEEN 0 AND 3 ORDER BY cid, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        for row in rows {
            let (card, at, ease, interval) = row?;
            // Positive intervals are days; negative ones are seconds (learning steps).
            let delay = if interval >= 0 {
                interval * DAY_MS
            } else {
                -interval * 1000
            };
            history.entry(card).or_default().push(Review {
                reviewed_at: at,
                grade: ease as u8,
                anki_due_at: at.saturating_add(delay),
            });
        }
    }

    let mut statement = connection.prepare(
        "SELECT c.id, c.ord, c.queue, CASE WHEN c.odid <> 0 THEN c.odid ELSE c.did END, n.mid, n.flds, n.guid
         FROM cards c JOIN notes n ON n.id = c.nid ORDER BY c.id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    let mut package = Package::default();
    for row in rows {
        let (id, ord, queue, deck, model, fields, guid) = row?;
        let Some(note_type) = types.get(&model) else {
            continue;
        };
        let values: HashMap<&str, &str> = note_type
            .fields
            .iter()
            .map(String::as_str)
            .zip(fields.split('\x1f'))
            .collect();
        let template = if note_type.cloze {
            note_type.templates.first()
        } else {
            note_type.templates.get(ord as usize)
        };
        let Some((question, answer)) = template else {
            continue;
        };
        let cloze = note_type.cloze.then_some(ord as usize + 1);
        let front = to_text(&template::render(question, &values, cloze, false));
        let back = to_text(&template::render(answer, &values, cloze, true));
        if front.is_empty() || back.is_empty() || (cloze.is_some() && !front.contains('[')) {
            package.empty += 1;
            continue;
        }
        package.cards.push(Card {
            key: format!("anki:{guid}:{ord}"),
            deck: decks
                .get(&deck)
                .cloned()
                .unwrap_or_else(|| "Anki".to_owned()),
            kind: if note_type.cloze {
                Kind::Cloze
            } else {
                Kind::Basic
            },
            front,
            back,
            suspended: queue == -1,
            reviews: history.remove(&id).unwrap_or_default(),
        });
    }
    Ok(package)
}

fn legacy_types_and_decks(
    connection: &Connection,
) -> Result<(HashMap<i64, NoteType>, HashMap<i64, String>), Error> {
    let (models, decks): (String, String) =
        connection.query_row("SELECT models, decks FROM col", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    let invalid = |error: serde_json::Error| Error::UnsupportedCollection(error.to_string());
    let models: HashMap<String, serde_json::Value> =
        serde_json::from_str(&models).map_err(invalid)?;
    let decks: HashMap<String, serde_json::Value> =
        serde_json::from_str(&decks).map_err(invalid)?;
    let mut types = HashMap::new();
    for (id, model) in models {
        let Ok(id) = id.parse::<i64>() else { continue };
        let ordered = |key: &str| -> Vec<&serde_json::Value> {
            let mut items: Vec<_> = model[key]
                .as_array()
                .map(|items| items.iter().collect())
                .unwrap_or_default();
            items.sort_by_key(|item| item["ord"].as_i64().unwrap_or(0));
            items
        };
        types.insert(
            id,
            NoteType {
                cloze: model["type"].as_i64() == Some(1),
                fields: ordered("flds")
                    .iter()
                    .map(|field| field["name"].as_str().unwrap_or("").to_owned())
                    .collect(),
                templates: ordered("tmpls")
                    .iter()
                    .map(|template| {
                        (
                            template["qfmt"].as_str().unwrap_or("").to_owned(),
                            template["afmt"].as_str().unwrap_or("").to_owned(),
                        )
                    })
                    .collect(),
            },
        );
    }
    let decks = decks
        .into_iter()
        .filter_map(|(id, deck)| Some((id.parse().ok()?, deck["name"].as_str()?.to_owned())))
        .collect();
    Ok((types, decks))
}

fn current_note_types(connection: &Connection) -> Result<HashMap<i64, NoteType>, Error> {
    let mut types = HashMap::new();
    let mut statement = connection.prepare("SELECT id, config FROM notetypes")?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    })? {
        let (id, config) = row?;
        // Notetype.Config: field 1 is the kind (0 normal, 1 cloze).
        let cloze = protobuf_varint(&config, 1) == Some(1);
        types.insert(
            id,
            NoteType {
                cloze,
                fields: Vec::new(),
                templates: Vec::new(),
            },
        );
    }
    let mut statement = connection.prepare("SELECT ntid, name FROM fields ORDER BY ntid, ord")?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })? {
        let (id, name) = row?;
        if let Some(note_type) = types.get_mut(&id) {
            note_type.fields.push(name);
        }
    }
    let mut statement =
        connection.prepare("SELECT ntid, config FROM templates ORDER BY ntid, ord")?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    })? {
        let (id, config) = row?;
        // Template.Config: field 1 is the question format, field 2 the answer format.
        if let Some(note_type) = types.get_mut(&id) {
            note_type.templates.push((
                protobuf_string(&config, 1).unwrap_or_default(),
                protobuf_string(&config, 2).unwrap_or_default(),
            ));
        }
    }
    Ok(types)
}

fn current_decks(connection: &Connection) -> Result<HashMap<i64, String>, Error> {
    let mut statement = connection.prepare("SELECT id, name FROM decks")?;
    let decks = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?.replace('\x1f', "::"),
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(decks)
}

/// Walks top-level protobuf fields, calling `visit` with (field number, wire type, value bytes or varint).
fn protobuf_fields(mut bytes: &[u8], mut visit: impl FnMut(u64, Result<u64, &[u8]>)) {
    fn varint(bytes: &mut &[u8]) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = bytes.split_first()?;
            *bytes = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
    while let Some(key) = varint(&mut bytes) {
        let (field, wire) = (key >> 3, key & 7);
        match wire {
            0 => match varint(&mut bytes) {
                Some(value) => visit(field, Ok(value)),
                None => return,
            },
            1 | 5 => {
                let width = if wire == 1 { 8 } else { 4 };
                if bytes.len() < width {
                    return;
                }
                bytes = &bytes[width..];
            }
            2 => {
                let Some(length) =
                    varint(&mut bytes).and_then(|length| usize::try_from(length).ok())
                else {
                    return;
                };
                if bytes.len() < length {
                    return;
                }
                visit(field, Err(&bytes[..length]));
                bytes = &bytes[length..];
            }
            _ => return,
        }
    }
}

fn protobuf_varint(bytes: &[u8], wanted: u64) -> Option<u64> {
    let mut found = None;
    protobuf_fields(bytes, |field, value| {
        if field == wanted {
            found = value.ok().or(found)
        }
    });
    found
}

fn protobuf_string(bytes: &[u8], wanted: u64) -> Option<String> {
    let mut found = None;
    protobuf_fields(bytes, |field, value| {
        if field == wanted
            && let Err(data) = value
        {
            found = String::from_utf8(data.to_vec()).ok();
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protobuf_reader_finds_kind_and_formats() {
        // kind = 1 (varint), then an unrelated string field 3.
        let notetype = [0x08, 0x01, 0x1a, 0x02, b'h', b'i'];
        assert_eq!(protobuf_varint(&notetype, 1), Some(1));
        let mut template = vec![0x0a, 5];
        template.extend_from_slice(b"{{Q}}");
        template.extend_from_slice(&[0x12, 5]);
        template.extend_from_slice(b"{{A}}");
        assert_eq!(protobuf_string(&template, 1).as_deref(), Some("{{Q}}"));
        assert_eq!(protobuf_string(&template, 2).as_deref(), Some("{{A}}"));
        assert_eq!(protobuf_varint(&[0x08], 1), None);
    }
}
