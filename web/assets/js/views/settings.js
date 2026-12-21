// views/settings.js —— 设置弹窗：模型平台、引擎默认、专员包、技能桥接、定时任务、系统。

import { h, toast, openModal, confirmDialog } from '../util.js';
import { api } from '../api.js';
import {
  state, scheduleRender, saveSettings, saveProvider, testProvider,
  installPack, uninstallPack, syncSkills, unsyncSkills,
  refreshSkills, createScheduled, patchScheduled,
  deleteScheduled, runScheduled, restoreChief, testNotification,
} from '../store.js';

const TABS = [
  { id: 'providers', label: '模型平台' },
  { id: 'general', label: '引擎与默认' },
  { id: 'packs', label: '专员包' },
  { id: 'skills', label: '技能桥接' },
  { id: 'scheduled', label: '定时任务' },
  { id: 'system', label: '系统' },
];

let closeCurrent = null;

export function openSettings(tab = state.settingsTab) {
  state.settingsTab = TABS.some((t) => t.id === tab) ? tab : 'providers';
  const tabBar = h('div', { class: 'settings-tabs' });
  const body = h('div', { class: 'settings-content' });
  const ctx = { tabBar, body };

  const activate = (id) => {
    state.settingsTab = id;
    for (const btn of tabBar.children) btn.classList.toggle('active', btn.dataset.tab === id);
    body.innerHTML = '';
    const renderer = RENDERERS[id] || RENDERERS.system;
    renderer(body, ctx);
  };

  for (const t of TABS) {
    tabBar.append(h('button', {
      class: `tab-btn${t.id === state.settingsTab ? ' active' : ''}`,
      dataset: { tab: t.id },
      text: t.label,
      onClick: () => activate(t.id),
    }));
  }

  closeCurrent = openModal({
    title: '设置 · 圆桌派',
    body: h('div', { class: 'settings-wrap' }, tabBar, body),
    onClose: () => { state.settingsOpen = false; closeCurrent = null; },
  });
  state.settingsOpen = true;
  activate(state.settingsTab);
  return { rerender: () => activate(state.settingsTab), close: () => closeCurrent && closeCurrent() };
}

function field(label, input, hint) {
  return h('div', { class: 'field' },
    h('label', { text: label }),
    input,
    hint ? h('div', { class: 'hint', text: hint }) : null);
}

// ---------------------------------------------------------------- 模型平台

function providerCard(p, ctx) {
  const keyInput = h('input', {
    type: 'password',
    autocomplete: 'off',
    placeholder: p.has_key ? `已保存：${p.api_key_masked}（留空保持不变）` : `粘贴 API Key（或使用环境变量 ${p.env_key}）`,
  });
  const baseInput = h('input', { type: 'text', value: p.base_url || '', placeholder: p.default_base_url || 'https://…' });
  const envInput = h('input', { type: 'text', value: p.env_key || '', placeholder: '环境变量名，如 DEEPSEEK_API_KEY' });
  const modelInput = h('input', {
    type: 'text',
    value: p.default_model || '',
    list: `models-${p.id}`,
    placeholder: (p.models && p.models[0] && p.models[0].id) || '默认模型 ID',
  });
  const datalist = h('datalist', { id: `models-${p.id}` },
    (p.models || []).map((m) => h('option', { value: m.id, text: m.name || m.id })));
  const extraModels = h('textarea', {
    rows: 2,
    placeholder: '追加自定义模型，每行一个：model-id 或 model-id | 显示名',
    value: (p.custom_models || []).map((m) => (m.name && m.name !== m.id ? `${m.id} | ${m.name}` : m.id)).join('\n'),
  });
  const enabled = h('input', { type: 'checkbox', checked: p.enabled });
  const testResult = h('div', { class: 'hint' });

  const save = async () => {
    const patch = {
      enabled: enabled.checked,
      base_url: baseInput.value.trim(),
      api_key_env: envInput.value.trim(),
      default_model: modelInput.value.trim(),
      models: extraModels.value
        .split('\n')
        .map((line) => line.trim())
        .filter(Boolean)
        .map((line) => {
          const [id, name] = line.split('|').map((s) => (s || '').trim());
          return name ? { id, name } : { id, name: id };
        }),
    };
    if (keyInput.value.trim()) patch.api_key = keyInput.value.trim();
    const updated = await saveProvider(p.id, patch);
    if (updated) ctx.rerender();
  };

  const test = async () => {
    testResult.textContent = '正在测试连接…';
    const res = await testProvider(p.id);
    if (!res) { testResult.textContent = ''; return; }
    testResult.textContent = res.ok
      ? `✅ 连接成功，发现 ${(res.models || []).length} 个模型：${(res.models || []).slice(0, 6).map((m) => m.id).join('、')}`
      : `❌ 连接失败（HTTP ${res.status}）：${res.message || '无响应'}`;
  };

  return h('div', { class: `provider-card${p.configured ? ' configured' : ''}` },
    h('div', { class: 'provider-head' },
      h('div', {},
        h('div', { class: 'name' },
          h('b', { text: p.name }),
          h('span', { class: 'muted', text: p.name_en ? ` ${p.name_en}` : '' }),
          h('span', { class: `tag ${p.configured ? 'ok' : ''}`, text: p.configured ? '已配置' : '未配置' }),
          p.id === 'custom' ? h('span', { class: 'tag accent', text: '自定义' }) : null),
        h('div', { class: 'desc muted', text: p.description || 'OpenAI 兼容接口' })),
      h('label', { class: 'switch-row' }, enabled, h('span', { text: '启用' }))),
    h('div', { class: 'row' },
      field('API Key', keyInput, `也可通过环境变量 ${p.env_key} 提供；密钥只保存在本机数据目录，不会回显完整值`),
      field('环境变量名', envInput)),
    h('div', { class: 'row' },
      field('Base URL', baseInput, `默认：${p.default_base_url || '需自行填写（如 http://localhost:8000/v1）'}`),
      field('默认模型', h('div', {}, modelInput, datalist))),
    field('自定义模型清单（可选）', extraModels, `当前可用模型：${(p.models || []).map((m) => m.id).join('、') || '无'}`),
    h('div', { class: 'provider-actions' },
      h('button', { class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '保存配置', onClick: save }),
      h('button', { class: 'btn-secondary btn-sm', text: '测试连接', onClick: test }),
      p.docs_url ? h('a', { class: 'link', href: p.docs_url, target: '_blank', rel: 'noreferrer', text: '获取 API Key ↗' }) : null,
      testResult));
}

function renderProviders(body, ctx) {
  const providers = (state.settings && state.settings.providers) || [];
  const configured = providers.filter((p) => p.configured).length;
  body.append(
    h('div', { class: 'notice' },
      '圆桌派内置大模型平台预设（DeepSeek、通义千问、Kimi、智谱 GLM、豆包、MiniMax、文心一言、腾讯混元、讯飞星火、硅基流动、Google Gemini、xAI Grok）以及任意 OpenAI 兼容自定义接口。',
      ` 当前已配置 ${configured} / ${providers.length} 个平台。配置后可在新建会话时选择「模型平台（API）」直接对话，并在会话中使用 bash / 读写文件 / 列目录工具。`),
    ...providers.map((p) => providerCard(p, ctx)));
}

// ---------------------------------------------------------------- 引擎与默认

function renderGeneral(body, ctx) {
  const s = state.settings || {};
  const models = state.models || { engines: [], providers: [] };
  const r = state.readiness || { engines: [], providers: [] };

  const engineSel = h('select', {},
    [
      ['claude', 'Claude Code CLI'],
      ['codex', 'Codex CLI'],
      ['api', '模型平台（API）'],
    ].map(([v, label]) => h('option', { value: v, text: label })));
  engineSel.value = s.default_engine || 'claude';

  const provSel = h('select', {},
    (s.providers || []).map((p) => h('option', { value: p.id, text: p.name })));
  provSel.value = s.default_provider || 'deepseek';

  const modelInput = h('input', { type: 'text', value: s.default_model || '', placeholder: '留空使用引擎/平台默认模型' });
  const permSel = h('select', {},
    ['default', 'plan', 'acceptEdits', 'bypassPermissions'].map((m) => h('option', { value: m, text: m })));
  permSel.value = s.default_permission_mode || 'default';
  const maxLive = h('input', { type: 'number', min: 1, max: 16, value: s.max_live || 4 });
  const claudeBin = h('input', { type: 'text', value: s.claude_bin || '', placeholder: 'claude（默认从 PATH 查找）' });
  const codexBin = h('input', { type: 'text', value: s.codex_bin || '', placeholder: 'codex（默认从 PATH 查找）' });
  const webhook = h('input', { type: 'text', value: s.notify_webhook || '', placeholder: '可选：企业微信/飞书/钉钉机器人 Webhook 地址' });
  const themeSel = h('select', {}, ['dark', 'light', 'midnight'].map((t) => h('option', { value: t, text: t })));
  themeSel.value = s.theme || 'dark';
  const keepAwake = h('select', {},
    [['off', '关闭'], ['auto', '自动'], ['always', '始终']].map(([v, l]) => h('option', { value: v, text: l })));
  keepAwake.value = s.keep_awake || 'off';

  const save = async () => {
    const ok = await saveSettings({
      default_engine: engineSel.value,
      default_provider: provSel.value,
      default_model: modelInput.value.trim(),
      default_permission_mode: permSel.value,
      max_live: Math.max(1, Math.min(16, Number(maxLive.value) || 4)),
      claude_bin: claudeBin.value.trim(),
      codex_bin: codexBin.value.trim(),
      notify_webhook: webhook.value.trim(),
      theme: themeSel.value,
      keep_awake: keepAwake.value,
    });
    if (ok) ctx.rerender();
  };

  const reprobe = async () => {
    try {
      state.readiness = await api('POST', 'api/env/reprobe');
      scheduleRender();
      toast('环境检测已刷新', 'ok');
      ctx.rerender();
    } catch (e) { toast(e.message, 'error'); }
  };

  const engineRows = (r.engines || []).map((e) => h('div', { class: 'status-row' },
    h('span', { class: `status-dot ${e.available ? 'idle' : 'error'}` }),
    h('b', { text: e.name }),
    h('span', { class: 'muted', text: e.binary || '' }),
    h('span', { class: `tag ${e.available ? 'ok' : ''}`, text: e.available ? '可用' : '未检测到' }),
    h('span', { class: 'hint', text: e.available ? '' : e.hint || '' })));

  const providerRows = (r.providers || []).map((p) => h('div', { class: 'status-row' },
    h('span', { class: `status-dot ${p.ready ? 'idle' : 'warn'}` }),
    h('b', { text: p.name }),
    h('span', { class: `tag ${p.ready ? 'ok' : ''}`, text: p.ready ? '就绪' : !p.enabled ? '已停用' : !p.has_key ? '缺少 API Key' : '缺少 Base URL' })));

  body.append(
    h('div', { class: 'row' },
      field('默认执行引擎', engineSel),
      field('默认模型平台', provSel),
      field('默认模型', modelInput)),
    h('div', { class: 'row' },
      field('默认权限模式', permSel, 'default 最安全；bypassPermissions 会跳过审批，请仅在可信环境中使用'),
      field('最大并发轮次', maxLive),
      field('界面主题', themeSel)),
    h('div', { class: 'row' },
      field('Claude CLI 路径', claudeBin),
      field('Codex CLI 路径', codexBin)),
    h('div', { class: 'row' },
      field('通知 Webhook', webhook, '会话执行失败等事件可推送到群机器人'),
      field('保持唤醒', keepAwake)),
    h('div', { class: 'provider-actions' },
      h('button', { class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '保存设置', onClick: save })),
    h('h3', { class: 'section-title', text: `环境检测（共 ${models.engines ? models.engines.length : 2} 个 CLI 引擎 · ${(r.providers || []).length} 个模型平台）` }),
    h('div', { class: 'status-list' }, engineRows, providerRows),
    h('div', { class: 'provider-actions' },
      h('button', { class: 'btn-secondary btn-sm', text: '重新检测环境', onClick: reprobe })));
}

// ---------------------------------------------------------------- 专员包

function renderPacks(body, ctx) {
  const packs = state.agentPacks || [];
  const installedRoles = state.installedRoles || [];
  body.append(
    h('div', { class: 'notice' },
      `专员包会把角色定义（Markdown）安装到本机数据目录，并软链到 ~/.claude/agents/，Claude Code 与 Codex 可直接调用。当前已安装 ${installedRoles.length} 个角色。`),
    h('div', { class: 'pack-grid' },
      packs.map((p) => h('div', { class: `pack-card${p.installed ? ' installed' : ''}` },
        h('div', { class: 'pack-head' },
          h('span', { class: 'pack-icon', text: p.icon || '🧩' }),
          h('div', {},
            h('b', { text: p.name }),
            h('span', { class: 'tag', text: `${p.role_count} 个角色` }),
            p.installed ? h('span', { class: 'tag ok', text: '已装配' }) : null),
          h('div', { class: 'pack-actions' },
            h('button', {
              class: 'btn-ghost btn-sm', text: '预览',
              onClick: async () => {
                try {
                  const res = await api('GET', `api/agent-packs/${p.id}/preview`);
                  openModal({
                    title: `预览 · ${res.name || p.name}`,
                    body: h('div', { class: 'preview-roles' },
                      (res.roles || []).map((r) => h('details', { class: 'role-preview' },
                        h('summary', {}, h('b', { text: r.name }), h('span', { class: 'muted', text: ` ${r.description || ''}` })),
                        h('pre', { text: r.content || r.prompt || '' })))),
                  });
                } catch (e) { toast(e.message, 'error'); }
              },
            }),
            p.installed
              ? h('button', {
                class: 'btn-secondary btn-danger btn-sm', text: '卸载',
                onClick: async () => {
                  const ok = await confirmDialog(`卸载专员包「${p.name}」？被其他包引用的共享角色会保留。`, { title: '卸载专员包', okText: '卸载', danger: true });
                  if (ok) { await uninstallPack(p.id); ctx.rerender(); }
                },
              })
              : h('button', {
                class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '装配',
                onClick: async () => { await installPack(p.id); ctx.rerender(); },
              }))),
        h('p', { class: 'muted', text: p.description }),
        h('div', { class: 'role-tags' },
          (p.roles || []).map((r) => h('span', {
            class: 'tag',
            title: r.description || '',
            text: `${r.name}${r.readonly ? '（只读）' : ''}` })))))));
}

// ---------------------------------------------------------------- 技能桥接

function renderSkills(body, ctx) {
  const skills = state.skills || [];
  const bridged = new Set(state.bridgedSkills || []);
  const extra = (state.settings && state.settings.extra_skill_dirs) || [];
  const checks = [];

  const listNode = h('div', { class: 'skill-list' },
    skills.length ? skills.map((s, i) => {
      const cb = h('input', { type: 'checkbox', checked: bridged.has(s.name) });
      checks.push({ name: s.name, cb });
      return h('label', { class: 'skill-row' },
        cb,
        h('div', {},
          h('b', { text: s.name }),
          h('span', { class: `tag ${s.source === 'local' ? 'accent' : ''}`, text: s.source === 'local' ? '本地技能库' : '外部目录' }),
          bridged.has(s.name) ? h('span', { class: 'tag ok', text: '已桥接' }) : null,
          h('div', { class: 'hint', text: s.description || s.path })));
    }) : h('div', { class: 'empty-hint', text: `技能目录为空：把包含 SKILL.md 的文件夹放到 ${state.dataDir || '~/.agent-round-table'}/skills/，或添加外部技能目录。` }));

  const dirsInput = h('textarea', {
    rows: 2,
    placeholder: '每行一个外部技能目录，例如 ~/my-skills',
    value: extra.join('\n'),
  });

  body.append(
    h('div', { class: 'notice' },
      '圆桌派会扫描本机技能目录（含 SKILL.md 或 *.md）。勾选后点击「桥接所选」，会以软链方式同步到 ~/.claude/skills/ 与 ~/.codex/skills/，不会覆盖已有同名条目。'),
    h('div', { class: 'provider-actions' },
      h('button', {
        class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '桥接所选',
        onClick: async () => {
          const names = checks.filter((c) => c.cb.checked).map((c) => c.name);
          if (!names.length) { toast('请先勾选要桥接的技能', 'info'); return; }
          await syncSkills(names);
          ctx.rerender();
        },
      }),
      h('button', {
        class: 'btn-secondary btn-sm', text: '取消全部桥接',
        onClick: async () => { await unsyncSkills([]); ctx.rerender(); },
      }),
      h('button', {
        class: 'btn-ghost btn-sm', text: '重新扫描',
        onClick: async () => { await refreshSkills(); ctx.rerender(); },
      })),
    listNode,
    h('h3', { class: 'section-title', text: '外部技能目录' }),
    field('额外扫描目录（每行一个）', dirsInput),
    h('div', { class: 'provider-actions' },
      h('button', {
        class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '保存并重新扫描',
        onClick: async () => {
          const dirs = dirsInput.value.split('\n').map((s) => s.trim()).filter(Boolean);
          const ok = await saveSettings({ extra_skill_dirs: dirs });
          if (ok) { await refreshSkills(); ctx.rerender(); }
        },
      })));
}

// ---------------------------------------------------------------- 定时任务

function renderScheduled(body, ctx) {
  const tasks = state.scheduled || [];
  const sessions = (state.sessions || []).filter((s) => !s.archived);
  const nameInput = h('input', { type: 'text', placeholder: '任务名称，例如：每日构建巡检' });
  const cmdInput = h('textarea', { rows: 2, placeholder: '要执行的 shell 命令，例如：cargo test --quiet' });
  const intervalInput = h('input', { type: 'number', min: 1, max: 10080, value: 60, placeholder: '间隔（分钟）' });
  const targetSel = h('select', {},
    h('option', { value: '', text: '不关联会话（仅执行命令并记录结果）' }),
    sessions.map((s) => h('option', { value: s.id, text: `${s.title}${s.is_chief ? '（主控）' : ''}` })));
  const wakeInput = h('textarea', { rows: 2, placeholder: '可选：命令执行完成后，向所选会话发送的提醒消息（例如：请汇总本次巡检结果）' });
  const notifyCb = h('input', { type: 'checkbox', checked: false });

  const create = async () => {
    if (!nameInput.value.trim()) { toast('请填写任务名称', 'error'); return; }
    if (!cmdInput.value.trim()) { toast('请填写命令', 'error'); return; }
    await createScheduled({
      name: nameInput.value.trim(),
      command: cmdInput.value.trim(),
      interval_minutes: Math.max(1, Math.min(10080, Number(intervalInput.value) || 60)),
      target_session: targetSel.value || null,
      wake_prompt: wakeInput.value.trim(),
      notify_on_success: notifyCb.checked,
    });
    ctx.rerender();
  };

  body.append(
    h('div', { class: 'notice', text: '定时任务由服务端调度循环每分钟检查一次，使用 shell 执行命令（最长 120 秒），可把结果唤醒到指定会话并推送通知。' }),
    h('div', { class: 'row' },
      field('任务名称', nameInput),
      field('间隔（分钟）', intervalInput)),
    field('执行命令', cmdInput),
    h('div', { class: 'row' },
      field('结果唤醒会话（可选）', targetSel),
      field('唤醒消息（可选）', wakeInput)),
    h('label', { class: 'switch-row' }, notifyCb, h('span', { text: '执行成功时也发送通知' })),
    h('div', { class: 'provider-actions' },
      h('button', { class: 'btn-primary btn-sm', style: { width: 'auto' }, text: '新建定时任务', onClick: create })),
    h('h3', { class: 'section-title', text: `已有定时任务 · ${tasks.length}` }),
    h('div', { class: 'sched-list' },
      tasks.length ? tasks.map((t) => {
        const statusText = t.enabled ? (t.last_status === 'ok' ? '上次成功' : t.last_status === 'failed' ? '上次失败' : t.last_status === 'running' ? '运行中' : '等待首次执行') : '已暂停';
        return h('div', { class: 'sched-card' },
          h('div', { class: 'sched-head' },
            h('b', { text: t.name }),
            h('span', { class: `tag ${t.last_status === 'ok' ? 'ok' : t.last_status === 'failed' ? 'error' : ''}`, text: statusText }),
            h('span', { class: 'muted', text: `每 ${t.interval_minutes} 分钟` })),
          h('pre', { class: 'sched-cmd', text: t.command }),
          t.wake_prompt ? h('div', { class: 'hint', text: `唤醒消息：${t.wake_prompt}` }) : null,
          t.target_session ? h('div', { class: 'hint', text: `关联会话：${((state.sessions || []).find((s) => s.id === t.target_session) || {}).title || t.target_session}` }) : null,
          t.last_output ? h('details', {}, h('summary', { class: 'hint', text: '查看上次输出' }), h('pre', { text: t.last_output })) : null,
          h('div', { class: 'provider-actions' },
            h('button', {
              class: 'btn-secondary btn-sm', text: '立即执行',
              onClick: async () => { await runScheduled(t.id); ctx.rerender(); },
            }),
            h('button', {
              class: 'btn-secondary btn-sm', text: t.enabled ? '暂停' : '启用',
              onClick: async () => { await patchScheduled(t.id, { enabled: !t.enabled }); ctx.rerender(); },
            }),
            h('button', {
              class: 'btn-secondary btn-danger btn-sm', text: '删除',
              onClick: async () => {
                const ok = await confirmDialog(`删除定时任务「${t.name}」？`, { title: '删除定时任务', okText: '删除', danger: true });
                if (ok) { await deleteScheduled(t.id); ctx.rerender(); }
              },
            })));
      }) : h('div', { class: 'empty-hint', text: '暂无定时任务。可以创建定时巡检、周报生成、定时提醒等任务。' })));
}

// ---------------------------------------------------------------- 系统

function renderSystem(body) {
  const sys = state.system || {};
  const brand = state.brand || { zh: '圆桌派', name: 'Round Table', version: sys.version || '' };
  const r = state.readiness || {};
  const uptime = Number(sys.uptime_seconds || 0);
  const upText = uptime >= 3600 ? `${Math.floor(uptime / 3600)} 小时 ${Math.floor((uptime % 3600) / 60)} 分` : `${Math.floor(uptime / 60)} 分 ${uptime % 60} 秒`;
  const rows = [
    ['应用', `${brand.zh} · ${brand.name}`],
    ['版本', sys.version || brand.version || ''],
    ['数据目录', state.dataDir || ''],
    ['实例 ID', (state.brand && state.brand.app) || sys.app || ''],
    ['运行平台', `${sys.os || ''} / ${sys.arch || ''}`],
    ['进程 PID', String(sys.pid ?? '')],
    ['已运行', upText],
    ['内存', sys.memory ? `${Math.round((sys.memory.used_percent || 0))}% 已用` : '未知'],
    ['引擎就绪', r.any_engine_ready ? '是' : '否'],
    ['模型平台就绪', r.any_provider_ready ? '是' : '否'],
  ];
  body.append(
    h('div', { class: 'notice', text: '圆桌派完全在本机运行：数据、会话、密钥均保存在数据目录中；浏览器访问受 CSRF 令牌与 Host 白名单保护。' }),
    h('div', { class: 'kv-list' }, rows.map(([k, v]) => h('div', { class: 'kv-row' }, h('span', { class: 'k', text: k }), h('span', { class: 'v', text: v || '—' })))),
    h('h3', { class: 'section-title', text: '维护操作' }),
    h('div', { class: 'provider-actions' },
      h('button', {
        class: 'btn-secondary btn-sm', text: '恢复默认主控',
        onClick: async () => {
          try { await restoreChief(); toast('已恢复默认主控会话', 'ok'); } catch (e) { toast(e.message, 'error'); }
        },
      }),
      h('button', { class: 'btn-secondary btn-sm', text: '发送测试通知', onClick: testNotification }),
      h('a', { class: 'link', href: 'api/health', target: '_blank', rel: 'noreferrer', text: '健康检查 JSON ↗' })));
}

const RENDERERS = {
  providers: renderProviders,
  general: renderGeneral,
  packs: renderPacks,
  skills: renderSkills,
  scheduled: renderScheduled,
  system: renderSystem,
};

