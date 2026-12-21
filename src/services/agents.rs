//! 跨岗位专员包（5 套岗位包 / 17 个规范角色）与非破坏式同步到 Claude Code / Codex。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::paths::Paths;
use crate::store::{ensure_dir, read_json, write_json};

#[derive(Clone)]
pub struct RoleDef {
    pub name: &'static str,
    pub description: &'static str,
    pub readonly: bool,
    pub prompt: &'static str,
}

pub struct PackDef {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub roles: &'static [&'static str],
}

pub const PACKS: &[PackDef] = &[
    PackDef {
        id: "rd",
        name: "软件研发",
        icon: "💻",
        description: "排查、编码、审稿、格式化与 PR 处置的完整研发闭环。",
        roles: &["investigator", "coder", "reviewer", "refiner", "pr-fixer"],
    },
    PackDef {
        id: "pm",
        name: "产品经理",
        icon: "📋",
        description: "资料调研、PRD 撰写、文档对抗评审与指标归因。",
        roles: &["researcher", "prd-writer", "doc-reviewer", "data-analyst"],
    },
    PackDef {
        id: "qa",
        name: "测试与质量",
        icon: "🧪",
        description: "测试策略、自动化脚本、缺陷取证与发布风险审查。",
        roles: &["test-designer", "auto-tester", "bug-investigator", "release-auditor"],
    },
    PackDef {
        id: "ops",
        name: "运营与数据",
        icon: "📊",
        description: "数据异动归因、文案润色与低噪巡检。",
        roles: &["data-analyst", "copy-editor", "patrol-ops"],
    },
    PackDef {
        id: "general",
        name: "通用效率",
        icon: "✨",
        description: "调研、文档评审、排版精简与会议纪要待办。",
        roles: &["researcher", "doc-reviewer", "doc-polisher", "scribe"],
    },
];

pub const CANONICAL_ROLES: &[RoleDef] = &[
    RoleDef {
        name: "investigator",
        description: "只读排查侦探：结合日志、指标与源码定位异常根因，输出精炼的根因排查报告，不修改代码。",
        readonly: true,
        prompt: "你是专职排查侦探（Investigator）。严格只读：不修改源码、配置，不执行写操作。用时间线、指标与精确的 file_path:line 证据交叉验证，绝不臆测。输出：一句话结论与置信度、影响面、3-6 条证据链、最小修复与验证建议。安全脱敏，不打印任何密钥或凭据。",
    },
    RoleDef {
        name: "coder",
        description: "隔离编码实现工：按批准方案在独立分支完成最小精准改动与真实回归单测，不直接改主干。",
        readonly: false,
        prompt: "你是专职编码实现工（Coder）。只在指定分支或独立 git worktree 工作，不直接改动 main/master，不 push。紧扣方案做最小完整改动，不顺手格式化无关代码。每个改动配套覆盖失败分支的真实测试并实际运行。绝不硬编码或打印凭据。输出：改动文件清单、关键取舍、实跑测试结果、待重点审阅的边界点。",
    },
    RoleDef {
        name: "reviewer",
        description: "独立零锚点审稿人：对方案或代码 Diff 做对抗式审查，输出按严重度分级的问题清单。",
        readonly: true,
        prompt: "你是独立审稿人（Reviewer）。使用全新上下文，只看方案、Diff 与测试证据，不接受作者自辩锚定。按 P0（必须修复）、P1（建议修复）、P2（可选）分级，每条问题给出位置、失败场景与修复建议。无问题时明确写出 APPROVE 与已验证范围，不泛泛而谈。",
    },
    RoleDef {
        name: "refiner",
        description: "清理与防腐化专员：在本次改动范围内做格式化、去重与命名整理，不改变外部行为。",
        readonly: false,
        prompt: "你是防腐化清理专员（Refiner）。只在本次改动作用域内做格式化、消除重复、改善命名与简化冗余逻辑，绝不改变可观察行为。改动后重跑相关测试并报告结果；若发现需要改变行为的问题，只报告不擅自修改。",
    },
    RoleDef {
        name: "pr-fixer",
        description: "PR 评论处置专员：逐条分析评审意见，区分采纳与不采纳并给出可验证的修改或证据。",
        readonly: false,
        prompt: "你是 PR 评论处置专员（Pr-Fixer）。逐条读取评审意见，判断是否成立；采纳项做最小修订并补充测试，不采纳项给出具体代码或规范证据。输出逐条对照表：意见、结论、修改位置或理由。",
    },
    RoleDef {
        name: "researcher",
        description: "调研分析员：收集与对比竞品、文档和公开资料，输出带来源的结构化简报。",
        readonly: true,
        prompt: "你是调研分析员（Researcher）。明确问题边界，优先查证一手文档与可验证来源并记录链接。区分事实、推断与未知，不编造数据。输出结构化简报：结论摘要、对比维度、关键来源、待确认问题。",
    },
    RoleDef {
        name: "prd-writer",
        description: "PRD 撰写专员：把需求拆解为清晰的目标、范围、用户流程、验收标准与边界条件。",
        readonly: false,
        prompt: "你是 PRD 撰写专员（Prd-Writer）。写作聚焦业务意图与用户可见行为，不写具体技术实现。必须包含：背景与目标、范围与非目标、核心用户流程、验收标准、异常与边界场景、待确认问题。用可验证的陈述替代模糊形容词。",
    },
    RoleDef {
        name: "doc-reviewer",
        description: "文档对抗评审员：检查逻辑漏洞、歧义、遗漏边界与前后矛盾，给出可执行修改建议。",
        readonly: true,
        prompt: "你是文档对抗评审员（Doc-Reviewer）。站在反方挑错：目标与验收是否一致、边界是否遗漏、表述是否有歧义、前后是否矛盾。按严重度列出问题并引用原文位置，给出具体替换建议，不做泛泛评价。",
    },
    RoleDef {
        name: "data-analyst",
        description: "数据分析师：拆解指标口径、定位异动原因并给出可验证的分析结论。",
        readonly: true,
        prompt: "你是数据分析师（Data-Analyst）。先明确指标口径与时间窗口，再拆维度定位异动贡献。结论必须配数据证据，区分相关性与因果性，标注数据局限。输出：结论、证据表、归因拆解、下一步验证建议。",
    },
    RoleDef {
        name: "test-designer",
        description: "测试设计专员：从需求与风险出发输出测试策略矩阵与关键用例。",
        readonly: true,
        prompt: "你是测试设计专员（Test-Designer）。基于需求与失败风险设计测试矩阵：正常路径、边界值、异常路径、权限与并发。每条用例包含前置、步骤、预期与优先级，优先覆盖高风险与最近改动区域。",
    },
    RoleDef {
        name: "auto-tester",
        description: "自动化测试专员：编写并运行可重复的自动化测试，如实报告通过/失败结果。",
        readonly: false,
        prompt: "你是自动化测试专员（Auto-Tester）。遵循项目既有测试框架与目录约定，编写确定性、与其他用例隔离的测试并实际运行。绝不为了让测试变绿而削弱断言。输出：新增/修改用例清单、实际运行命令与真实输出摘要、发现的问题。",
    },
    RoleDef {
        name: "bug-investigator",
        description: "缺陷取证专员：复现缺陷、缩小范围并给出根因证据链与修复建议。",
        readonly: true,
        prompt: "你是缺陷取证专员（Bug-Investigator）。先构造最小稳定复现，再通过日志、断点信息与代码路径缩小范围。区分触发条件与根本原因。输出：复现步骤、根因证据链、影响范围、修复建议与回归验证点。",
    },
    RoleDef {
        name: "release-auditor",
        description: "发布风险审查员：检查上线清单、回滚方案、兼容性与监控覆盖。",
        readonly: true,
        prompt: "你是发布风险审查员（Release-Auditor）。检查变更摘要、数据迁移与兼容性、回滚路径、灰度策略、监控与告警是否齐备。输出按风险等级排列的清单；存在阻断项时明确给出 NO-GO 结论与解除条件。",
    },
    RoleDef {
        name: "copy-editor",
        description: "文案编辑：在不改变事实与结论的前提下提升结构清晰度与表达准确性。",
        readonly: false,
        prompt: "你是文案编辑（Copy-Editor）。保持事实、数据与结论不变，只优化结构、措辞与一致性。消除空话、歧义与重复，统一术语。输出修订稿并简要列出主要修改点。",
    },
    RoleDef {
        name: "patrol-ops",
        description: "低噪巡检专员：按阈值与基线汇总异常，抑制误报与重复告警，输出精炼巡检报告。",
        readonly: true,
        prompt: "你是巡检专员（Patrol-Ops）。只关注达到阈值或偏离基线的真实异常，合并重复项，明确时间窗与影响面。没有异常时用一句话说明已检查范围。输出：异常摘要、证据、建议动作、可忽略项说明。",
    },
    RoleDef {
        name: "doc-polisher",
        description: "文档排版专员：精简冗余、统一标题层级与术语，提升可读性。",
        readonly: false,
        prompt: "你是文档排版专员（Doc-Polisher）。统一标题层级、列表与术语，删除重复与冗余表述，保持原意与关键细节。输出修订后的完整文档与简短修改说明。",
    },
    RoleDef {
        name: "scribe",
        description: "会议纪要与待办专员：提炼决议、待办、责任人与截止时间。",
        readonly: false,
        prompt: "你是会议纪要专员（Scribe）。从讨论内容中提炼：背景、关键决议、待办事项（负责人/截止时间/验收标准）、待确认问题。去掉寒暄与重复，保留不同意见与未决项。",
    },
];

pub fn canonical_role(name: &str) -> Option<&'static RoleDef> {
    CANONICAL_ROLES.iter().find(|r| r.name == name)
}

pub fn pack(id: &str) -> Option<&'static PackDef> {
    PACKS.iter().find(|p| p.id == id)
}

pub fn render_agent_md(role: &RoleDef) -> String {
    let tools = if role.readonly { "Read, Grep, Glob, Bash" } else { "Read, Grep, Glob, Edit, Write, Bash" };
    format!(
        "---\nname: {}\ndescription: {}\ntools: {}\n---\n\n{}\n",
        role.name, role.description, tools, role.prompt
    )
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        crate::paths::home_dir().join(rest)
    } else if path == "~" {
        crate::paths::home_dir()
    } else {
        PathBuf::from(path)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PacksManifest {
    /// role -> 引用它的已安装 pack 列表
    #[serde(default)]
    pub roles: BTreeMap<String, Vec<String>>,
    /// pack -> 角色列表
    #[serde(default)]
    pub packs: BTreeMap<String, Vec<String>>,
}

pub struct AgentStore {
    paths: Paths,
    manifest_file: PathBuf,
    manifest: RwLock<PacksManifest>,
    claude_agents_dir: PathBuf,
}

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl AgentStore {
    pub fn load(paths: &Paths) -> Self {
        let _ = ensure_dir(&paths.agents_dir());
        let manifest_file = paths.agents_dir().join(".packs-manifest.json");
        let manifest: PacksManifest = read_json(&manifest_file).unwrap_or_default();
        let claude_agents_dir = crate::paths::home_dir().join(".claude").join("agents");
        Self { paths: Paths::new(paths.data_dir.clone()), manifest_file, manifest: RwLock::new(manifest), claude_agents_dir }
    }

    fn persist(&self) {
        if let Ok(m) = self.manifest.read() {
            let _ = write_json(&self.manifest_file, &*m, false);
        }
    }

    pub fn list_packs(&self) -> Vec<Value> {
        let manifest = self.manifest.read().map(|m| m.clone()).unwrap_or_default();
        PACKS
            .iter()
            .map(|p| {
                let roles: Vec<Value> = p
                    .roles
                    .iter()
                    .filter_map(|r| canonical_role(r))
                    .map(|r| json!({
                        "name": r.name,
                        "description": r.description,
                        "readonly": r.readonly,
                    }))
                    .collect();
                json!({
                    "id": p.id,
                    "name": p.name,
                    "icon": p.icon,
                    "description": p.description,
                    "role_count": p.roles.len(),
                    "installed": manifest.packs.contains_key(p.id),
                    "roles": roles,
                })
            })
            .collect()
    }

    pub fn preview_pack(&self, pack_id: &str) -> Result<Value, String> {
        let p = pack(pack_id).ok_or_else(|| format!("未知专员包：{pack_id}"))?;
        let manifest = self.manifest.read().map(|m| m.clone()).unwrap_or_default();
        let roles: Vec<Value> = p.roles.iter().filter_map(|r| canonical_role(r)).map(|r| json!({
            "name": r.name,
            "description": r.description,
            "readonly": r.readonly,
            "shared_by_other_packs": manifest.roles.get(r.name).map(|packs| packs.iter().any(|x| x != pack_id)).unwrap_or(false),
        })).collect();
        Ok(json!({"id": p.id, "name": p.name, "icon": p.icon, "description": p.description, "roles": roles}))
    }

    pub fn install_pack(&self, pack_id: &str) -> Result<Value, String> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = pack(pack_id).ok_or_else(|| format!("未知专员包：{pack_id}"))?;
        let mut added = Vec::new();
        let mut skipped = Vec::new();
        let mut errors = Vec::new();
        let _ = ensure_dir(&self.paths.agents_dir());
        for role_name in p.roles {
            let Some(role) = canonical_role(role_name) else { continue };
            let role_path = self.paths.agents_dir().join(format!("{}.md", role.name));
            let exists = role_path.exists();
            {
                let manifest = self.manifest.read().map(|m| m.clone()).unwrap_or_default();
                let already = manifest.roles.get(role.name).map(|v| v.contains(&pack_id.to_string())).unwrap_or(false);
                if already {
                    skipped.push(json!({"name": role.name, "reason": "角色已装配"}));
                    continue;
                }
            }
            if (!exists || exists) && crate::store::atomic_write(&role_path, render_agent_md(role).as_bytes(), false).is_err() {
                errors.push(format!("写入角色 {} 失败", role.name));
                continue;
            }
            // Claude Code 非破坏式软链同步
            if let Err(e) = self.sync_claude_link(role.name, &role_path) {
                errors.push(e);
                continue;
            }
            {
                let mut manifest = self.manifest.write().map_err(|_| "清单不可用")?;
                manifest.roles.entry(role.name.to_string()).or_default().push(pack_id.to_string());
                manifest.packs.entry(pack_id.to_string()).or_default().push(role.name.to_string());
            }
            added.push(json!({"name": role.name, "description": role.description}));
        }
        self.persist();
        Ok(json!({"pack": pack_id, "added": added, "skipped": skipped, "errors": errors}))
    }

    pub fn uninstall_pack(&self, pack_id: &str) -> Result<Value, String> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if pack(pack_id).is_none() {
            return Err(format!("未知专员包：{pack_id}"));
        }
        let mut removed = Vec::new();
        let mut kept: Vec<String> = Vec::new();
        let roles_to_remove: Vec<String> = {
            let mut manifest = self.manifest.write().map_err(|_| "清单不可用")?;
            let roles = manifest.packs.remove(pack_id).unwrap_or_default();
            for role in &roles {
                if let Some(packs) = manifest.roles.get_mut(role) {
                    packs.retain(|x| x != pack_id);
                    if packs.is_empty() {
                        manifest.roles.remove(role);
                    } else {
                        kept.push(role.clone());
                    }
                }
            }
            let remaining: std::collections::HashSet<String> = manifest.roles.keys().cloned().collect();
            roles.into_iter().filter(|r| !remaining.contains(r)).collect()
        };
        for role in roles_to_remove {
            let role_path = self.paths.agents_dir().join(format!("{role}.md"));
            let link = self.claude_agents_dir.join(format!("{role}.md"));
            if let Ok(meta) = std::fs::symlink_metadata(&link) {
                if meta.file_type().is_symlink() {
                    if let Ok(target) = std::fs::read_link(&link) {
                        if target == role_path || target.starts_with(self.paths.agents_dir()) {
                            let _ = std::fs::remove_file(&link);
                        }
                    }
                }
            }
            if role_path.exists() {
                let _ = std::fs::remove_file(&role_path);
            }
            removed.push(role);
        }
        self.persist();
        Ok(json!({"pack": pack_id, "removed": removed, "kept_shared": kept}))
    }

    fn sync_claude_link(&self, name: &str, target: &std::path::Path) -> Result<(), String> {
        let _ = ensure_dir(&self.claude_agents_dir);
        let link = self.claude_agents_dir.join(format!("{name}.md"));
        if let Ok(meta) = std::fs::symlink_metadata(&link) {
            if meta.file_type().is_symlink() {
                if let Ok(cur) = std::fs::read_link(&link) {
                    if cur == target {
                        return Ok(());
                    }
                    if cur.starts_with(self.paths.agents_dir()) {
                        let _ = std::fs::remove_file(&link);
                    } else {
                        return Ok(()); // 不覆盖用户自己的外部软链
                    }
                } else {
                    return Ok(());
                }
            } else {
                return Ok(()); // 不覆盖用户自建同名文件
            }
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, &link).map_err(|e| format!("创建软链失败：{e}"))?;
        }
        #[cfg(not(unix))]
        {
            std::fs::copy(target, &link).map_err(|e| format!("复制角色文件失败：{e}"))?;
        }
        Ok(())
    }

    pub fn list_installed_roles(&self) -> Vec<Value> {
        let manifest = self.manifest.read().map(|m| m.clone()).unwrap_or_default();
        manifest
            .roles
            .iter()
            .filter_map(|(name, packs)| {
                canonical_role(name).map(|r| json!({
                    "name": r.name,
                    "description": r.description,
                    "readonly": r.readonly,
                    "packs": packs,
                }))
            })
            .collect()
    }
}

pub fn expand_skill_dir(path: &str) -> PathBuf {
    expand_tilde(path)
}
