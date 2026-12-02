use std::time::Instant;

use log::debug;
use sqlx::{postgres::PgRow, query, Error, PgPool, Row};

use crate::config::Config;

const VIDEO_READY_STATUS: &str = "ACTIVE";

pub trait DatabaseModel<T> {
    async fn from_db(uuid: &str, db_pool: &PgPool, config: &Config) -> Result<T, Error>;
}

#[derive(Clone)]
pub struct User {
    pub liked_videos: Vec<String>,
    pub following: Vec<String>,
    pub last_hashtags: Vec<String>,
    pub last_viewed: Vec<String>,
}

async fn fetch_last_viewed_videos(
    uuid: &str,
    db_pool: &PgPool,
    amount: u32,
) -> Result<Vec<String>, Error> {
    let rows = query(
        "SELECT v.uuid::text AS video_uuid
         FROM video_schema.viewed_videos vv
         JOIN video_schema.videos v ON v.uuid = vv.video_uuid
         WHERE vv.user_uuid = $1::uuid
         ORDER BY v.created_at DESC NULLS LAST
         LIMIT $2",
    )
    .bind(uuid)
    .bind(amount as i64)
    .fetch_all(db_pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>("video_uuid").ok())
        .collect())
}

async fn fetch_liked_videos(uuid: &str, db_pool: &PgPool) -> Result<Vec<String>, Error> {
    let rows = query(
        "SELECT video_uuid::text AS video_uuid
         FROM video_schema.video_ratings
         WHERE user_uuid = $1::uuid AND is_upvote = TRUE",
    )
    .bind(uuid)
    .fetch_all(db_pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>("video_uuid").ok())
        .collect())
}

async fn fetch_following(uuid: &str, db_pool: &PgPool) -> Result<Vec<String>, Error> {
    let rows = query(
        "SELECT followed_id::text AS followed_id
         FROM user_schema.follow
         WHERE user_id = $1::uuid",
    )
    .bind(uuid)
    .fetch_all(db_pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>("followed_id").ok())
        .collect())
}

async fn fetch_hashtags(
    uuid: &str,
    db_pool: &PgPool,
    amount: u32,
) -> Result<Vec<String>, Error> {
    debug!("{uuid}");
    let rows = query(
        "SELECT vh.hashtag
         FROM video_schema.video_hashtags vh
         JOIN video_schema.video_ratings vr ON vr.video_uuid = vh.video_uuid
         WHERE vr.user_uuid = $1::uuid AND vr.is_upvote = TRUE
         LIMIT $2",
    )
    .bind(uuid)
    .bind(amount as i64)
    .fetch_all(db_pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>("hashtag").ok())
        .collect())
}

impl DatabaseModel<User> for User {
    async fn from_db(uuid: &str, db_pool: &PgPool, config: &Config) -> Result<Self, Error> {
        let start_time = Instant::now();

        let (liked_videos, following, last_hashtags, last_viewed) = tokio::try_join!(
            fetch_liked_videos(uuid, db_pool),
            fetch_following(uuid, db_pool),
            fetch_hashtags(uuid, db_pool, config.selecting.user_hashtag_fetch_amount),
            fetch_last_viewed_videos(
                uuid,
                db_pool,
                config.selecting.already_viewed_videos_fetch_amount
            )
        )?;

        debug!(
            "Fetching user took: {} ms",
            start_time.elapsed().as_millis()
        );

        Ok(Self {
            last_viewed,
            liked_videos,
            following,
            last_hashtags,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Video {
    pub uuid: String,
    pub user_id: String,
    pub upvotes: i32,
    pub downvotes: i32,
    pub views: i32,
    pub comments: i32,
    pub viewtime_seconds: i64,

    pub score: f64,
}

impl DatabaseModel<Video> for Video {
    async fn from_db(uuid: &str, db_pool: &PgPool, _config: &Config) -> Result<Video, Error> {
        let row = query(
            "SELECT uuid::text AS uuid,
                    user_uuid::text AS user_uuid,
                    comments,
                    up_votes,
                    down_votes,
                    views
             FROM video_schema.videos
             WHERE uuid = $1::uuid AND status = $2 AND deleted = FALSE AND group_uuid IS NULL",
        )
        .bind(uuid)
        .bind(VIDEO_READY_STATUS)
        .fetch_one(db_pool)
        .await?;

        process_video_row(row)
    }
}

async fn fetch_random_videos(config: &Config, db_pool: &PgPool) -> Result<Vec<Video>, Error> {
    let rows = query(
        "SELECT uuid::text AS uuid,
                user_uuid::text AS user_uuid,
                comments,
                up_votes,
                down_votes,
                views
         FROM video_schema.videos
         WHERE status = $1 AND deleted = FALSE AND group_uuid IS NULL
         ORDER BY random()
         LIMIT $2",
    )
    .bind(VIDEO_READY_STATUS)
    .bind(config.selecting.next_videos_fetch_amount_random as i64)
    .fetch_all(db_pool)
    .await?;

    process_video_rows(rows)
}

async fn fetch_hashtag_videos(
    config: &Config,
    hashtag: &str,
    db_pool: &PgPool,
) -> Result<Vec<Video>, Error> {
    let rows = query(
        "SELECT v.uuid::text AS uuid,
                v.user_uuid::text AS user_uuid,
                v.comments,
                v.up_votes,
                v.down_votes,
                v.views
         FROM video_schema.videos v
         JOIN video_schema.video_hashtags vh ON vh.video_uuid = v.uuid
         WHERE v.status = $1 AND v.deleted = FALSE AND v.group_uuid IS NULL AND vh.hashtag = $2
         ORDER BY random()
         LIMIT $3",
    )
    .bind(VIDEO_READY_STATUS)
    .bind(hashtag)
    .bind(config.selecting.next_videos_fetch_amount_matching_hashtag as i64)
    .fetch_all(db_pool)
    .await?;

    process_video_rows(rows)
}

fn process_video_row(row: PgRow) -> Result<Video, Error> {
    Ok(Video {
        uuid: row.try_get("uuid")?,
        user_id: row.try_get("user_uuid")?,
        upvotes: row.try_get("up_votes")?,
        downvotes: row.try_get("down_votes")?,
        views: row.try_get("views")?,
        comments: row.try_get("comments")?,
        // The current video-service schema does not persist view time.
        viewtime_seconds: 0,
        score: 0.,
    })
}

fn process_video_rows(rows: Vec<PgRow>) -> Result<Vec<Video>, Error> {
    rows.into_iter().map(process_video_row).collect()
}

pub async fn fetch_next_videos(
    config: &Config,
    hashtag: String,
    db_pool: &PgPool,
) -> Result<(Vec<Video>, Vec<Video>), Error> {
    let start_time = Instant::now();

    let (random_videos, hashtag_videos) = tokio::try_join!(
        fetch_random_videos(config, db_pool),
        fetch_hashtag_videos(config, &hashtag, db_pool)
    )?;

    debug!(
        "Fetching videos took: {} ms",
        Instant::elapsed(&start_time).as_millis()
    );

    Ok((random_videos, hashtag_videos))
}
