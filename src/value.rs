//! Structured values — pipelines carry data, not only text (inspired by Nu/PS).
//!
//! Saving tokens: agents request `table` / `json` / `get` instead of re-parsing walls of text.

use comfy_table::{presets::UTF8_FULL, Cell, Color as TableColor, ContentArrangement, Table};
use serde_json::{Map as JsonMap, Value as JsonValue};
use std::collections::BTreeMap;

use crate::theme::LumenTheme;

/// Structured shell value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    List(Vec<Value>),
    Record(BTreeMap<String, Value>),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<Value>>,
    },
}

impl Value {
    pub fn string(s: impl Into<String>) -> Self {
        Value::String(s.into())
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut rec = BTreeMap::new();
        for (k, v) in pairs {
            rec.insert(k, Value::String(v));
        }
        Value::Record(rec)
    }

    pub fn table(columns: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        Value::Table {
            columns,
            rows: rows
                .into_iter()
                .map(|r| r.into_iter().map(Value::String).collect())
                .collect(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Value::List(v) => v.len(),
            Value::Table { rows, .. } => rows.len(),
            Value::Record(r) => r.len(),
            Value::String(s) => s.lines().count(),
            _ => 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Get field by name (record) or column (first matching in table rows as list of values).
    pub fn get_path(&self, path: &str) -> Option<Value> {
        let parts: Vec<&str> = path.split('.').collect();
        let mut cur = self.clone();
        for p in parts {
            cur = match &cur {
                Value::Record(r) => r.get(p)?.clone(),
                Value::List(list) => {
                    let idx: usize = p.parse().ok()?;
                    list.get(idx)?.clone()
                }
                Value::Table { columns, rows } => {
                    if let Ok(idx) = p.parse::<usize>() {
                        let row = rows.get(idx)?;
                        Value::List(row.clone())
                    } else {
                        let col = columns.iter().position(|c| c == p)?;
                        Value::List(rows.iter().filter_map(|r| r.get(col).cloned()).collect())
                    }
                }
                _ => return None,
            };
        }
        Some(cur)
    }

    /// Filter table rows where column contains needle (case-insensitive).
    pub fn where_contains(&self, column: &str, needle: &str) -> Value {
        let needle = needle.to_lowercase();
        match self {
            Value::Table { columns, rows } => {
                let Some(ci) = columns.iter().position(|c| c.eq_ignore_ascii_case(column)) else {
                    return self.clone();
                };
                let filtered: Vec<Vec<Value>> = rows
                    .iter()
                    .filter(|r| {
                        r.get(ci)
                            .and_then(|v| v.as_display().ok())
                            .map(|s| s.to_lowercase().contains(&needle))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect();
                Value::Table {
                    columns: columns.clone(),
                    rows: filtered,
                }
            }
            Value::List(items) => Value::List(
                items
                    .iter()
                    .filter(|v| {
                        v.as_display()
                            .map(|s| s.to_lowercase().contains(&needle))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    pub fn as_display(&self) -> Result<String, ()> {
        Ok(match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => f.to_string(),
            Value::String(s) => s.clone(),
            Value::List(v) => v
                .iter()
                .map(|x| x.as_display().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(", "),
            Value::Record(r) => r
                .iter()
                .map(|(k, v)| format!("{k}={}", v.as_display().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(" "),
            Value::Table { rows, .. } => format!("({} rows)", rows.len()),
        })
    }

    pub fn to_json(&self) -> JsonValue {
        match self {
            Value::Null => JsonValue::Null,
            Value::Bool(b) => JsonValue::Bool(*b),
            Value::Int(i) => JsonValue::Number((*i).into()),
            Value::Float(f) => serde_json::Number::from_f64(*f)
                .map(JsonValue::Number)
                .unwrap_or(JsonValue::Null),
            Value::String(s) => JsonValue::String(s.clone()),
            Value::List(v) => JsonValue::Array(v.iter().map(|x| x.to_json()).collect()),
            Value::Record(r) => {
                let mut m = JsonMap::new();
                for (k, v) in r {
                    m.insert(k.clone(), v.to_json());
                }
                JsonValue::Object(m)
            }
            Value::Table { columns, rows } => {
                let arr: Vec<JsonValue> = rows
                    .iter()
                    .map(|row| {
                        let mut m = JsonMap::new();
                        for (i, col) in columns.iter().enumerate() {
                            let cell = row.get(i).cloned().unwrap_or(Value::Null);
                            m.insert(col.clone(), cell.to_json());
                        }
                        JsonValue::Object(m)
                    })
                    .collect();
                JsonValue::Array(arr)
            }
        }
    }

    pub fn from_json(j: &JsonValue) -> Self {
        match j {
            JsonValue::Null => Value::Null,
            JsonValue::Bool(b) => Value::Bool(*b),
            JsonValue::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Value::Int(i)
                } else if let Some(f) = n.as_f64() {
                    Value::Float(f)
                } else {
                    Value::String(n.to_string())
                }
            }
            JsonValue::String(s) => Value::String(s.clone()),
            JsonValue::Array(a) => Value::List(a.iter().map(Value::from_json).collect()),
            JsonValue::Object(o) => {
                let mut rec = BTreeMap::new();
                for (k, v) in o {
                    rec.insert(k.clone(), Value::from_json(v));
                }
                Value::Record(rec)
            }
        }
    }

    /// Pretty-print to the terminal.
    pub fn render(&self) {
        match self {
            Value::Null => println!("{}", LumenTheme::muted().paint("null")),
            Value::Bool(b) => println!("{}", LumenTheme::body().paint(b.to_string())),
            Value::Int(i) => println!("{}", LumenTheme::accent().paint(i.to_string())),
            Value::Float(f) => println!("{}", LumenTheme::accent().paint(f.to_string())),
            Value::String(s) => print!("{}", s),
            Value::List(items) => {
                for (i, item) in items.iter().enumerate() {
                    print!("  {} ", LumenTheme::muted().paint(format!("[{i}]")));
                    item.render();
                    if !matches!(item, Value::String(_)) {
                        // already printed newline for complex
                    } else if !item.as_str().unwrap_or("").ends_with('\n') {
                        println!();
                    }
                }
            }
            Value::Record(r) => {
                for (k, v) in r {
                    println!(
                        "  {}  {}",
                        LumenTheme::accent().paint(format!("{k:<16}")),
                        LumenTheme::body().paint(v.as_display().unwrap_or_default())
                    );
                }
            }
            Value::Table { columns, rows } => {
                let mut table = Table::new();
                table
                    .load_preset(UTF8_FULL)
                    .set_content_arrangement(ContentArrangement::Dynamic);
                table.set_header(
                    columns
                        .iter()
                        .map(|c| Cell::new(c).fg(TableColor::Cyan))
                        .collect::<Vec<_>>(),
                );
                for row in rows {
                    table.add_row(
                        row.iter()
                            .map(|c| Cell::new(c.as_display().unwrap_or_default()))
                            .collect::<Vec<_>>(),
                    );
                }
                println!("{table}");
                println!(
                    "  {}",
                    LumenTheme::muted().paint(format!("{} rows", rows.len()))
                );
            }
        }
    }
}

impl Default for Value {
    fn default() -> Self {
        Value::Null
    }
}
