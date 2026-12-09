//! Durable bounded event reads shared by replay and the publisher.
use crate::{
    opaque::Opaque,
    read_events::{self, EventRow},
    state::AppState,
};
use serde_json::{Value, json};

pub async fn boundary(state: AppState) -> Result<(i64, Option<i64>), ()> {
    tokio::task::spawn_blocking(move || {
        let conn = state.db.conn().map_err(|_| ())?;
        conn.raw()
            .query_row("SELECT COALESCE(max(id),0) FROM events", [], |row| {
                row.get(0)
            })
            .and_then(|latest| {
                // Two queries: both aggregates in one scan the whole index.
                let oldest = conn
                    .raw()
                    .query_row("SELECT min(id) FROM events", [], |row| row.get(0))?;
                Ok((latest, oldest))
            })
            .map_err(|_| ())
    })
    .await
    .map_err(|_| ())?
}

pub async fn page(state: AppState, after: i64, through: i64) -> Result<Vec<EventRow>, ()> {
    tokio::task::spawn_blocking(move || {
        let conn=state.db.conn().map_err(|_|())?;
        let mut statement=conn.raw().prepare("SELECT id,job_id,item_id,topic,entity_type,entity_id,CASE WHEN length(CAST(payload_json AS BLOB))<=16384 THEN payload_json ELSE '{\"truncated\":true}' END,created_at FROM events WHERE id>?1 AND id<=?2 ORDER BY id LIMIT 100").map_err(|_|())?;
        let mut rows=statement.query_map(rusqlite::params![after,through],read_events::row).map_err(|_|())?.collect::<Result<Vec<_>,_>>().map_err(|_|())?;
        fill_log_tails(conn.raw(),&mut rows);
        Ok(rows)
    }).await.map_err(|_|())?
}

/// A `job.log` event is only a hint (ADR 0011): its text is the current log tail of the item,
/// read once per item and page. A row without a readable tail keeps its payload.
fn fill_log_tails(conn: &rusqlite::Connection, rows: &mut [EventRow]) {
    let mut tails: std::collections::HashMap<i64, Option<String>> =
        std::collections::HashMap::new();
    for row in rows.iter_mut().filter(|row| row.topic == "job.log") {
        let Some(item) = row.item else { continue };
        let tail = tails.entry(item).or_insert_with(|| {
            conn.query_row(
                "SELECT log_tail FROM job_items WHERE id=?1",
                [item],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
            .map(|text| crate::redact::redact_log_tail(&text, LOG_FRAME_BYTES))
        });
        if let Some(text) = tail {
            row.set_payload(&json!({"text":text,"offset":0}));
        }
    }
}

/// The most text one `log_tail` frame carries.
const LOG_FRAME_BYTES: usize = 8192;

pub fn frame(row: &EventRow, opaque: &Opaque) -> Value {
    let event = read_events::view(row, opaque);
    let id = opaque.encode("cursor:events", row.id);
    if row.topic == "job.log" {
        let payload = &event["payload"];
        let text = payload
            .get("text")
            .or_else(|| payload.get("log_tail"))
            .and_then(Value::as_str)
            .unwrap_or("");
        json!({"type":"log_tail","id":id,"sequence":row.id,"item_id":event["item_id"],"offset":payload.get("offset").and_then(Value::as_u64).unwrap_or(0).min((1_u64<<53)-1),"text":text})
    } else {
        json!({"type":"event","id":id,"sequence":row.id,"topic":crate::read_jobs::safe_head(&row.topic,256),"payload":event["payload"],"entity_type":event["entity_type"],"entity_id":event["entity_id"]})
    }
}
