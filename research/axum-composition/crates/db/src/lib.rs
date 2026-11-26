//! Stand-in for infrastructure that several features share (a database pool).
//!
//! `Pool::connect` is async and fallible like `sqlx::PgPool::connect`, so state that depends on
//! it has to be built before the axum `Router` exists (check 5). A process-wide counter of
//! created pools lets check 3 show whether two features ended up sharing one pool or each
//! opened its own.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static POOLS_CREATED: AtomicUsize = AtomicUsize::new(0);

/// Simulated connection latency, used by check 5 to compare sequential and concurrent startup.
pub const CONNECT_DELAY: Duration = Duration::from_millis(40);

/// Cheap to clone: clones share one underlying pool, as with real connection pools.
#[derive(Clone, Debug)]
pub struct Pool {
    inner: Arc<PoolInner>,
}

#[derive(Debug)]
struct PoolInner {
    id: usize,
    url: String,
}

#[derive(Debug)]
pub struct ConnectError {
    pub url: String,
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot connect to {}", self.url)
    }
}

impl std::error::Error for ConnectError {}

impl Pool {
    /// Fails for urls starting with `bad:` so callers can exercise startup failures.
    pub async fn connect(url: &str) -> Result<Pool, ConnectError> {
        tokio::time::sleep(CONNECT_DELAY).await;
        if url.starts_with("bad:") {
            return Err(ConnectError {
                url: url.to_owned(),
            });
        }
        Ok(Pool::open(url))
    }

    /// Synchronous constructor for code paths that do not exercise async startup.
    pub fn open(url: &str) -> Pool {
        let id = POOLS_CREATED.fetch_add(1, Ordering::SeqCst) + 1;
        Pool {
            inner: Arc::new(PoolInner {
                id,
                url: url.to_owned(),
            }),
        }
    }

    /// Distinguishes pool instances: equal ids mean the same underlying pool.
    pub fn id(&self) -> usize {
        self.inner.id
    }

    pub fn url(&self) -> &str {
        &self.inner.url
    }

    /// Number of pools created in this process so far.
    pub fn created_count() -> usize {
        POOLS_CREATED.load(Ordering::SeqCst)
    }
}
