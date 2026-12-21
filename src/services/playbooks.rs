//! 内置架构蓝图（Playbooks）—— 编译期嵌入，保证安装后离线可用。

use serde_json::{json, Value};

pub struct Playbook {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub content: &'static str,
}

pub const PLAYBOOKS: &[Playbook] = &[
    Playbook {
        id: "rd",
        title: "研发黄金架构",
        description: "每个核心仓库配「[主R] + [巡检]」双常驻会话 + 五个专职角色。",
        content: include_str!("../../docs/playbooks/rd.md"),
    },
    Playbook {
        id: "pm",
        title: "产品经理工作流",
        description: "需求调研 → PRD 撰写 → 对抗评审 → 指标复盘闭环。",
        content: include_str!("../../docs/playbooks/pm.md"),
    },
    Playbook {
        id: "qa",
        title: "测试与质量门禁",
        description: "测试策略矩阵 + 自动化回归 + 发布风险审查。",
        content: include_str!("../../docs/playbooks/qa.md"),
    },
    Playbook {
        id: "ops",
        title: "运营与数据巡检",
        description: "指标口径统一 + 低噪巡检 + 周报自动化。",
        content: include_str!("../../docs/playbooks/ops.md"),
    },
    Playbook {
        id: "general",
        title: "通用个人效率",
        description: "多任务总控 + 会议纪要追踪 + 个人知识沉淀。",
        content: include_str!("../../docs/playbooks/general.md"),
    },
    Playbook {
        id: "teaching",
        title: "怎样写一份好的教学帖",
        description: "五要素模板与常见反模式，让圆桌派主控真正懂你的工作方式。",
        content: include_str!("../../docs/playbooks/teaching.md"),
    },
];

pub fn list() -> Vec<Value> {
    PLAYBOOKS
        .iter()
        .map(|p| json!({"id": p.id, "title": p.title, "description": p.description}))
        .collect()
}

pub fn get(id: &str) -> Option<Value> {
    PLAYBOOKS
        .iter()
        .find(|p| p.id == id)
        .map(|p| json!({"id": p.id, "title": p.title, "description": p.description, "content": p.content}))
}
