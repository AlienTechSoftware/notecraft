//! A command's registry entry and its output as JSON.
//!
//! The control channel and the MCP server both answer in JSON, and they must answer the same
//! way, so the shapes live here rather than in either of them.

use crate::commands::{Output, Params, registry};
use notecraft_store::tree::display_path;
use serde_json::{Value, json};

/// Every command: `id`, `label`, `params`, `changesTree`.
pub fn commands_json() -> Value {
    Value::Array(registry().iter().map(|c| json!({"id": c.id, "label": c.label, "params": c.params, "changesTree": c.changes_tree})).collect())
}

/// A command's result as JSON.
pub fn output_json(o: &Output) -> Value {
    match o {
        Output::Voice(effect) => match effect {
            crate::VoiceEffect::Status { session, state, revision } => {
                json!({"kind": "status", "session": session, "state": state.name(), "revision": revision})
            }
            _ => json!({"kind": effect.kind(), "session": effect.session()}),
        },
        Output::None => Value::Null,
        Output::Path(p) => json!(display_path(p)),
        Output::Text(t) => json!(t),
        Output::Count(n) => json!(n),
        Output::Page(p) => json!({"format": p.format.id(), "title": p.title, "body": p.body}),
        Output::Versions(versions) => Value::Array(versions.iter().map(|v| json!({"id": v.id, "created": v.created, "bytes": v.bytes, "files": v.files})).collect()),
        Output::Recycled(items) => {
            Value::Array(items.iter().map(|x| json!({"id": x.id, "title": x.title, "deleted": x.deleted, "count": x.count, "kind": x.kind.id(), "original": x.original})).collect())
        }
        Output::Backups(list) => Value::Array(
            list.iter()
                .map(|b| {
                    json!({"path": display_path(&b.path), "notebook": display_path(&b.notebook), "title": b.title, "notebookId": b.notebook_id, "source": b.source, "created": b.created, "pages": b.pages, "bytes": b.bytes})
                })
                .collect(),
        ),
        Output::Hits(h) => Value::Array(
            h.iter()
                .map(|x| {
                    let source = match x.source {
                        notecraft_store::search::Source::Page => "page",
                        notecraft_store::search::Source::Alt => "alt",
                        notecraft_store::search::Source::Picture => "picture",
                        notecraft_store::search::Source::Handwriting => "handwriting",
                    };
                    json!({
                        "path": display_path(&x.path),
                        "title": x.title,
                        "snippet": x.snippet,
                        "source": source,
                        "score": x.score,
                        "picture": x.picture.as_ref().map(|p| display_path(p)),
                        "boxes": x.boxes,
                    })
                })
                .collect(),
        ),
        Output::Tagged(found) => Value::Array(
            found
                .iter()
                .map(|x| {
                    json!({"path": display_path(&x.path), "page": x.page, "section": x.section, "tag": x.tag.id(), "label": x.tag.label(), "text": x.text, "done": x.done, "block": x.block})
                })
                .collect(),
        ),
        Output::Spoken(found) => json!({
            "clips": found.clips.iter().map(|c| json!({
                "path": display_path(&c.page),
                "title": c.title,
                "recording": c.recording,
                "start": notecraft_store::spoken::clock(c.start_ms),
                "startMs": c.start_ms,
                "endMs": c.end_ms,
                "text": c.text,
                "block": c.block,
            })).collect::<Vec<_>>(),
            "unindexed": found.unindexed.iter().map(|u| json!({"path": display_path(&u.page), "title": u.title, "recording": u.recording})).collect::<Vec<_>>(),
        }),
        Output::Report(r) => {
            json!({"nodes": r.nodes, "problems": r.problems.iter().map(|p| json!({"path": display_path(&p.path), "message": p.message})).collect::<Vec<_>>()})
        }
    }
}

/// A JSON object of parameters as the string map every command takes. A value that is not a
/// string keeps its JSON text, so `{"limit": 5}` and `{"limit": "5"}` mean the same thing.
pub fn params_from_json(v: Option<&Value>) -> Params {
    let mut params = Params::new();
    if let Some(obj) = v.and_then(Value::as_object) {
        for (k, v) in obj {
            params.insert(k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
        }
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_is_listed_with_its_parameters() {
        let v = commands_json();
        let list = v.as_array().map(Vec::as_slice).unwrap_or_default();
        assert_eq!(list.len(), registry().len());
        let first = list.first().and_then(|c| c.get("id")).and_then(Value::as_str);
        assert_eq!(first, Some("notebook.create"));
        assert!(list.iter().all(|c| c.get("params").is_some() && c.get("changesTree").is_some()));
    }

    #[test]
    fn outputs_turn_into_their_own_shapes() {
        assert_eq!(output_json(&Output::None), Value::Null);
        assert_eq!(output_json(&Output::Count(3)), json!(3));
        assert_eq!(output_json(&Output::Text("hi".into())), json!("hi"));
    }

    #[test]
    fn parameters_come_from_strings_or_numbers() {
        let p = params_from_json(Some(&json!({"q": "notes", "limit": 5})));
        assert_eq!(p.get("q").map(String::as_str), Some("notes"));
        assert_eq!(p.get("limit").map(String::as_str), Some("5"));
        assert!(params_from_json(None).is_empty());
        assert!(params_from_json(Some(&json!("not an object"))).is_empty());
    }
}
