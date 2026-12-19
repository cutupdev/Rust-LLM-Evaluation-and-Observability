use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::Serialize;

use crate::PersistenceError;

#[derive(Clone)]
pub struct RedisStore {
    manager: ConnectionManager,
}

pub async fn connect_redis(redis_url: &str) -> Result<RedisStore, PersistenceError> {
    let client = redis::Client::open(redis_url)?;
    let manager = ConnectionManager::new(client).await?;
    Ok(RedisStore { manager })
}

pub async fn ping_redis(store: &RedisStore) -> Result<(), PersistenceError> {
    let mut conn = store.manager.clone();
    let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
    if pong.to_uppercase() == "PONG" {
        Ok(())
    } else {
        Err(PersistenceError::Other(
            "unexpected redis ping response".into(),
        ))
    }
}

impl RedisStore {
    pub fn manager(&self) -> ConnectionManager {
        self.manager.clone()
    }

    pub async fn incr_rate_limit(
        &self,
        key: &str,
        window_secs: u64,
    ) -> Result<u32, PersistenceError> {
        let mut conn = self.manager.clone();
        let count: u32 = conn.incr(key, 1).await?;
        if count == 1 {
            let _: () = conn.expire(key, window_secs as i64).await?;
        }
        Ok(count)
    }

    pub async fn cache_set_json<T: Serialize>(
        &self,
        key: &str,
        value: &T,
        ttl_secs: u64,
    ) -> Result<(), PersistenceError> {
        let mut conn = self.manager.clone();
        let payload =
            serde_json::to_string(value).map_err(|err| PersistenceError::Other(err.to_string()))?;
        let _: () = conn.set_ex(key, payload, ttl_secs).await?;
        Ok(())
    }

    pub async fn ensure_group(&self, stream: &str, group: &str) -> Result<(), PersistenceError> {
        let mut conn = self.manager.clone();
        let result: Result<(), redis::RedisError> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(stream)
            .arg(group)
            .arg("0")
            .arg("MKSTREAM")
            .query_async(&mut conn)
            .await;
        match result {
            Ok(()) => Ok(()),
            Err(err) if err.to_string().contains("BUSYGROUP") => Ok(()),
            Err(err) => Err(err.into()),
        }
    }

    pub async fn xadd_job(
        &self,
        stream: &str,
        job_id: &str,
        kind: &str,
    ) -> Result<(), PersistenceError> {
        let mut conn = self.manager.clone();
        let _: String = redis::cmd("XADD")
            .arg(stream)
            .arg("*")
            .arg("job_id")
            .arg(job_id)
            .arg("kind")
            .arg(kind)
            .query_async(&mut conn)
            .await?;
        Ok(())
    }

    pub async fn xread_group(
        &self,
        stream: &str,
        group: &str,
        consumer: &str,
        count: usize,
        block_ms: usize,
    ) -> Result<Vec<(String, String, String)>, PersistenceError> {
        let mut conn = self.manager.clone();
        let reply: redis::Value = redis::cmd("XREADGROUP")
            .arg("GROUP")
            .arg(group)
            .arg(consumer)
            .arg("COUNT")
            .arg(count)
            .arg("BLOCK")
            .arg(block_ms)
            .arg("STREAMS")
            .arg(stream)
            .arg(">")
            .query_async(&mut conn)
            .await?;
        Ok(parse_stream_reply(reply))
    }

    pub async fn xack(&self, stream: &str, group: &str, id: &str) -> Result<(), PersistenceError> {
        let mut conn = self.manager.clone();
        let _: i32 = redis::cmd("XACK")
            .arg(stream)
            .arg(group)
            .arg(id)
            .query_async(&mut conn)
            .await?;
        Ok(())
    }

    pub async fn heartbeat(&self, worker_id: &str, ttl_secs: u64) -> Result<(), PersistenceError> {
        let mut conn = self.manager.clone();
        let _: () = conn
            .set_ex(format!("worker:heartbeat:{worker_id}"), "1", ttl_secs)
            .await?;
        Ok(())
    }

    pub async fn stream_len(&self, stream: &str) -> Result<u64, PersistenceError> {
        let mut conn = self.manager.clone();
        let len: u64 = redis::cmd("XLEN")
            .arg(stream)
            .query_async(&mut conn)
            .await?;
        Ok(len)
    }
}

fn parse_stream_reply(reply: redis::Value) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let redis::Value::Array(streams) = reply else {
        return out;
    };
    for stream in streams {
        let redis::Value::Array(parts) = stream else {
            continue;
        };
        if parts.len() < 2 {
            continue;
        }
        let redis::Value::Array(entries) = &parts[1] else {
            continue;
        };
        for entry in entries {
            let redis::Value::Array(fields) = entry else {
                continue;
            };
            if fields.len() < 2 {
                continue;
            }
            let id = value_to_string(&fields[0]);
            let redis::Value::Array(map) = &fields[1] else {
                continue;
            };
            let mut job_id = String::new();
            let mut kind = String::new();
            let mut iter = map.iter();
            while let (Some(k), Some(v)) = (iter.next(), iter.next()) {
                match value_to_string(k).as_str() {
                    "job_id" => job_id = value_to_string(v),
                    "kind" => kind = value_to_string(v),
                    _ => {}
                }
            }
            out.push((id, job_id, kind));
        }
    }
    out
}

fn value_to_string(value: &redis::Value) -> String {
    match value {
        redis::Value::BulkString(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        redis::Value::SimpleString(text) => text.clone(),
        redis::Value::Int(n) => n.to_string(),
        _ => String::new(),
    }
}
