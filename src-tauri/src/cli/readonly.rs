use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

use crate::backup::{PRICES_NAME, SNAPSHOT_NAME};
use crate::domain::{Filter, PriceTable};
use crate::litellm;
use crate::store::{self, ConnectionSource};

use super::Env;

pub(crate) fn prices(env: &Env) -> PriceTable {
    let prices_path = env.app_data.join(PRICES_NAME);
    let snapshot_path = env.app_data.join(SNAPSHOT_NAME);
    litellm::merge(
        &crate::load_prices(&prices_path),
        &litellm::load_snapshot(&snapshot_path).0,
    )
}

pub(crate) fn filter_from(from: Option<&str>, to: Option<&str>) -> Filter {
    Filter {
        from: from.map(str::to_string),
        to: to.map(str::to_string),
        ..Filter::default()
    }
}

pub(crate) fn with_readonly<T>(
    env: &Env,
    empty: impl FnOnce() -> T,
    body: impl FnOnce(&Connection) -> Result<T, String>,
) -> Result<T, String> {
    if !env.db.exists() {
        return Ok(empty());
    }
    let conn = store::open_readonly(&env.db.to_string_lossy())?;
    body(&conn)
}

pub(crate) struct ReadOnlyConnections {
    conn: Mutex<Connection>,
}

impl ReadOnlyConnections {
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let conn = store::open_readonly(&path.to_string_lossy())?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }
}

impl ConnectionSource for ReadOnlyConnections {
    fn read(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn.lock().map_err(|_| "只读连接已损坏".to_string())
    }

    fn write(&self) -> Result<MutexGuard<'_, Connection>, String> {
        Err("只读命令不打开写连接".to_string())
    }
}
