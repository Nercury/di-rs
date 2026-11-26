//! Probe: release 0.2 of the shared `db` crate, API-compatible with `Pool::open`. A feature
//! built against it has a different `db::Pool` type than a feature built against 0.1.

#[derive(Clone, Debug)]
pub struct Pool {
    url: String,
}

impl Pool {
    pub fn open(url: &str) -> Pool {
        Pool {
            url: url.to_owned(),
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }
}
