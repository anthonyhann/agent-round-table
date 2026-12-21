//! 单点品牌与协议常量。

pub const BRAND_NAME: &str = "Round Table";
pub const BRAND_ZH: &str = "圆桌派";
pub const BRAND_TAGLINE: &str = "圆桌之上，统筹全局——会自我进化的个人 AI 团队工作台";
pub const BRAND_SHORT: &str = "圆桌派";
pub const CLI_NAME: &str = "agent-round-table";
pub const APP_ID: &str = "agent-round-table";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const DATA_DIR_NAME: &str = ".agent-round-table";
pub const DEFAULT_PROXY_PORT: u16 = 8780;
pub const DEFAULT_DIRECT_PORT: u16 = 8779;

pub const CHIEF_SESSION_TITLE: &str = "🧭 圆桌派";
pub const CHIEF_WORKSPACE_NAME: &str = "圆桌派主控区";

pub const CSRF_HEADER: &str = "x-agent-round-table-csrf";
pub const CSRF_COOKIE: &str = "agent_round_table_csrf";
pub const SESSION_COOKIE: &str = "agent_round_table_session";
pub const BRIDGE_HEADER: &str = "x-agent-round-table-bridge";
pub const CALLER_TOKEN_HEADER: &str = "x-agent-round-table-caller-token";
pub const SESSION_ENV_VAR: &str = "AGENT_ROUND_TABLE_SESSION";
pub const BRIDGE_TOKEN_ENV_VAR: &str = "AGENT_ROUND_TABLE_BRIDGE_TOKEN";

pub fn public_brand() -> serde_json::Value {
    serde_json::json!({
        "name": BRAND_NAME,
        "zh": BRAND_ZH,
        "short": BRAND_SHORT,
        "tagline": BRAND_TAGLINE,
        "cli": CLI_NAME,
        "app_id": APP_ID,
        "version": VERSION,
        "chief_title": CHIEF_SESSION_TITLE,
    })
}
