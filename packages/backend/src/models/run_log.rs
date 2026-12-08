use macworp_core::{entities::LogStream, responses::RunLogChunk};
use sea_orm::{ConnectionTrait, QueryOrder, QuerySelect, Set, entity::prelude::*};

impl Model {
    /// Converts to the API representation
    pub fn into_response(self) -> RunLogChunk {
        RunLogChunk {
            seq: self.seq,
            stream: self.stream,
            created_at: self.created_at,
            content: self.content,
            line_count: self.line_count,
        }
    }
}

/// A persisted chunk of consecutive log lines of one stream, deleted together with its run.
///
/// Lines are stored in batches (the worker flushes by time or size) instead of one row per line,
/// since a run can produce thousands of lines.
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "run_logs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Run this line belongs to
    pub run_id: i64,
    /// Position of the chunk within the run, unique per run and increasing; used as resume cursor for streaming (`seq > last_seen`)
    pub seq: i64,
    /// Where the lines came from
    pub stream: LogStream,
    /// When the chunk was recorded
    pub created_at: DateTimeUtc,
    /// The lines joined by `\n`, without trailing newline
    pub content: String,
    /// Number of lines in `content`
    pub line_count: i32,

    #[sea_orm(belongs_to, from = "run_id", to = "id")]
    pub run: HasOne<super::run::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}

/// Content of the single chunk written when a run exceeds its log limit
pub const TRUNCATION_MARKER: &str = "[log truncated: size limit reached, further output dropped]";

impl Entity {
    /// Appends one chunk of `lines` to the logs of a run as the next `seq`.
    ///
    /// `max_bytes` limits the stored log per run (0 = unlimited). The chunk that crosses the limit
    /// is still stored; after that one [`TRUNCATION_MARKER`] chunk is written and everything further is dropped.
    pub async fn append<C: ConnectionTrait>(
        db: &C,
        run_id: i64,
        stream: LogStream,
        lines: &[String],
        max_bytes: u64,
    ) -> Result<(), DbErr> {
        if lines.is_empty() {
            return Ok(());
        }
        let (next_seq, total_bytes) = Self::position(db, run_id).await?;
        let (stream, content, line_count) = if max_bytes != 0 && total_bytes >= max_bytes {
            let marked = Entity::find()
                .filter(Column::RunId.eq(run_id))
                .filter(Column::Content.eq(TRUNCATION_MARKER))
                .count(db)
                .await?
                > 0;
            if marked {
                return Ok(());
            }
            (LogStream::Engine, TRUNCATION_MARKER.to_string(), 1)
        } else {
            (stream, lines.join("\n"), lines.len() as i32)
        };
        let mut seq = next_seq;
        let mut attempts = 0;
        loop {
            let result = ActiveModel {
                run_id: Set(run_id),
                seq: Set(seq),
                stream: Set(stream),
                created_at: Set(chrono::Utc::now()),
                content: Set(content.clone()),
                line_count: Set(line_count),
                ..Default::default()
            }
            .insert(db)
            .await;
            match result {
                Ok(_) => return Ok(()),
                // another writer took this seq (unique index on run_id, seq)
                Err(_) if attempts < 3 => {
                    attempts += 1;
                    seq = Self::position(db, run_id).await?.0;
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Up to `limit` chunks of a run with `seq > after`, oldest first. Pass `None` for the first call
    /// and the last returned `seq` afterwards.
    pub async fn list_after<C: ConnectionTrait>(
        db: &C,
        run_id: i64,
        after: Option<i64>,
        limit: u64,
    ) -> Result<Vec<Model>, DbErr> {
        Entity::find()
            .filter(Column::RunId.eq(run_id))
            .filter(Column::Seq.gt(after.unwrap_or(-1)))
            .order_by_asc(Column::Seq)
            .limit(limit)
            .all(db)
            .await
    }

    /// The end of the log of a run: the newest chunks holding at least `min_bytes` of content (or
    /// all of them if the log is shorter), oldest first, and whether older chunks exist.
    ///
    /// # Arguments
    /// * `db` - database connection
    /// * `run_id` - the run
    /// * `min_bytes` - how much content to collect at least
    pub async fn tail<C: ConnectionTrait>(
        db: &C,
        run_id: i64,
        min_bytes: usize,
    ) -> Result<(Vec<Model>, bool), DbErr> {
        const PAGE: u64 = 50;
        let mut chunks: Vec<Model> = Vec::new();
        let mut bytes = 0;
        let mut before = i64::MAX;
        loop {
            let page = Entity::find()
                .filter(Column::RunId.eq(run_id))
                .filter(Column::Seq.lt(before))
                .order_by_desc(Column::Seq)
                .limit(PAGE)
                .all(db)
                .await?;
            let last_page = (page.len() as u64) < PAGE;
            for chunk in page {
                before = chunk.seq;
                bytes += chunk.content.len();
                chunks.push(chunk);
                if bytes >= min_bytes {
                    // Older chunks exist unless this was the first one
                    let older = Entity::find()
                        .filter(Column::RunId.eq(run_id))
                        .filter(Column::Seq.lt(before))
                        .count(db)
                        .await?
                        > 0;
                    chunks.reverse();
                    return Ok((chunks, older));
                }
            }
            if last_page {
                chunks.reverse();
                return Ok((chunks, false));
            }
        }
    }

    /// Next free `seq` and stored content size in bytes of a run
    async fn position<C: ConnectionTrait>(db: &C, run_id: i64) -> Result<(i64, u64), DbErr> {
        let row: Option<(i64, i64)> = Entity::find()
            .filter(Column::RunId.eq(run_id))
            .select_only()
            .column_as(
                Expr::cust("CAST(COALESCE(MAX(seq) + 1, 0) AS BIGINT)"),
                "next_seq",
            )
            .column_as(
                Expr::cust("CAST(COALESCE(SUM(LENGTH(content)), 0) AS BIGINT)"),
                "total",
            )
            .into_tuple()
            .one(db)
            .await?;
        let (next_seq, total) = row.unwrap_or((0, 0));
        Ok((next_seq, total.max(0) as u64))
    }
}
