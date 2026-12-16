//! 码表远程服务（ADR 0026）。一个部署对应一个团队。
//!
//! 含远程账号、登录与鉴权、推送接收，团队价目与统一费用重算，以及管理网页用的聚合接口与静态文件托管。

pub mod account_lifecycle;
mod account_routes;
pub mod accounts;
pub mod analytics;
pub mod api;
pub mod api_detail;
pub mod audit;
pub mod auth;
pub mod behavior;
pub mod coverage;
pub mod database_url;
pub mod db;
pub mod devices;
pub mod error;
pub mod health;
mod login;
pub use login::TrustedLoginProxy;
pub mod alerts;
pub mod noise;
pub mod password;
pub mod price_snapshot;
pub mod project_admin;
pub mod projects;
pub mod push;
pub mod routes;
pub mod scope;
mod service_keys;
pub mod session_http;
pub mod session_index;
pub mod sessions;
pub mod summary;
pub mod team_pricing;
pub mod tokens;
pub mod usage;
pub mod usage_query;
pub mod work_timeline;

use std::sync::Arc;

use sqlx::PgPool;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub(crate) login_gate: Arc<login::LoginGate>,
    pub(crate) pricing_cache: Arc<team_pricing::PricingCache>,
}

impl AppState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            login_gate: Arc::new(login::LoginGate::new()),
            pricing_cache: Arc::new(team_pricing::PricingCache::new()),
        }
    }
}

pub use routes::{router, router_with_web};
