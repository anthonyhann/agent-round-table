// views/sidebar.js —— 侧栏：主控入口、项目列表、会话列表、新建会话/添加项目弹窗。

import { h, icon, toast, openModal, confirmDialog } from '../util.js';
import {
  state, scheduleRender, loadSession, createSession,
  deleteSession, patchSession, addProject, deleteProject,
} from '../store.js';

export function renderSidebar() {
  const root = document.getElementById('sidebar');
  root.innerHTML = '';
  const scroll = h('div', { class: 'side-scroll' });

  scroll.append(h('button', {
    class: 'btn-primary',
    onClick: openNewSessionModal,
  }, h('span', { html: icon('plus', 16) }), '新建会话'));

  // ---- 项目
  const projects = state.projects || [];
  const projectSection = h('div', { class: 'side-section' },
    h('div', { class: 'side-title' },
      h('span', { text: `项目 · ${projects.length}` }),
      h('button', { title: '添加项目目录', text: '＋ 添加', onClick: openAddProjectModal })),
    h('div', { class: 'project-list' },
      projects.map((p) => {
        const active = state.projectFilter === p.id;
        return h('div', {
          class: `project-item${active ? ' active' : ''}`,
          title: p.path,
          onClick: () => {
            state.projectFilter = state.projectFilter === p.id ? null : p.id;
            scheduleRender();
          },
        },
        h('span', { html: icon('folder', 14) }),
        h('div', { style: { minWidth: 0, flex: 1 } },
          h('div', { class: 'name', text: p.is_default ? `${p.name}（默认）` : p.name }),
          h('div', { class: 'path', text: p.path })),
        p.is_default ? null : h('button', {
          class: 'x', title: '移除项目', text: '×',
          onClick: async (e) => {
            e.stopPropagation();
            const ok = await confirmDialog(`从工作台移除项目「${p.name}」？不会删除磁盘上的文件。`, { okText: '移除', danger: true });
            if (ok) await deleteProject(p.id);
          },
        }));
      })));

  // ---- 会话
  const sessions = state.sessions || [];
  const visible = sessions.filter((s) => !s.archived);
  const archived = sessions.filter((s) => s.archived);
  const sessionSection = h('div', { class: 'side-section' },
    h('div', { class: 'side-title' },
      h('span', { text: `会话 · ${visible.length}` }),
      state.projectFilter ? h('button', { text: '清除筛选', onClick: () => { state.projectFilter = null; scheduleRender(); } }) : null),
    h('div', { class: 'session-list' },
      visible.length ? visible.map(renderSessionItem) : h('div', { class: 'empty-hint', text: '还没有会话。点击上方「新建会话」开始。' })),
    archived.length ? h('details', { class: 'archived-block', style: { marginTop: '12px' } },
      h('summary', { class: 'side-title', style: { cursor: 'pointer' }, text: `已归档 · ${archived.length}` }),
      h('div', { class: 'session-list' }, archived.map(renderSessionItem))) : null);

  scroll.append(projectSection, sessionSection);
  root.append(scroll);
}

function renderSessionItem(s) {
  const active = state.activeSid === s.id;
  const busy = s.status === 'busy';
  const engineLabel = s.engine === 'api' ? (s.provider || 'api') : s.engine;
  return h('div', {
    class: `session-item${active ? ' active' : ''}${s.is_chief ? ' chief' : ''}`,
    title: `${s.title}\n${s.cwd || ''}`,
    onClick: () => loadSession(s.id),
  },
  h('div', { class: 'row1' },
    h('span', { class: `status-dot ${s.status || 'idle'}` }),
    h('span', { class: 'title', text: s.title }),
    s.queue > 0 ? h('span', { class: 'tag accent', text: `队列 ${s.queue}` }) : null),
  h('div', { class: 'meta' },
    h('span', { class: `tag${engineLabel === 'claude' ? ' accent' : engineLabel === 'codex' ? ' teal' : ''}`, text: engineLabel }),
    s.model ? h('span', { class: 'tag', text: s.model }) : null,
    s.archived ? h('span', { class: 'tag', text: '已归档' }) : null,
    busy ? h('span', { class: 'tag accent', text: '运行中' }) : null),
  s.preview ? h('div', { class: 'preview', text: s.preview }) : null,
  h('div', { class: 'actions', onClick: (e) => e.stopPropagation() },
    h('button', {
      title: s.archived ? '恢复会话' : '归档会话',
      text: s.archived ? '↩' : '盒',
      onClick: () => patchSession(s.id, { archived: !s.archived }),
    }),
    h('button', {
      class: 'del', title: '删除会话', text: '×',
      onClick: () => deleteSession(s.id),
    })));
}

function openAddProjectModal() {
  const nameInput = h('input', { type: 'text', placeholder: '项目名称（可选）' });
  const pathInput = h('input', { type: 'text', placeholder: '/path/to/your/project 或 ~/projects/demo' });
  let close;
  const submit = async () => {
    const path = pathInput.value.trim();
    if (!path) { toast('请填写项目目录', 'error'); return; }
    const project = await addProject(nameInput.value.trim(), path);
    if (project) { toast(`已添加项目：${project.name}`, 'ok'); close(); }
  };
  close = openModal({
    title: '添加项目目录',
    narrow: true,
    body: h('div', {},
      h('div', { class: 'notice', text: '项目目录将作为新会话的工作目录。圆桌派不会自动修改其中任何文件。' }),
      h('div', { class: 'field' }, h('label', { text: '项目名称' }), nameInput),
      h('div', { class: 'field' }, h('label', { text: '目录路径' }), pathInput)),
    footer: [
      h('button', { class: 'btn-secondary', text: '取消', onClick: () => close() }),
      h('button', { class: 'btn-primary', style: { width: 'auto' }, text: '添加', onClick: submit }),
    ],
  });
  setTimeout(() => pathInput.focus(), 30);
}

export function openNewSessionModal(preset = {}) {
  const models = state.models || { engines: [], providers: [] };
  const projects = state.projects || [];
  let engine = preset.engine || (state.settings && state.settings.default_engine) || 'claude';
  if (engine !== 'api' && !(models.engines.find((e) => e.id === engine) || {}).available) {
    const avail = models.engines.find((e) => e.available);
    const anyProvider = models.providers.find((p) => p.configured);
    if (avail) engine = avail.id;
    else if (anyProvider) engine = 'api';
  }
  const providerIds = models.providers.map((p) => p.id);
  let provider = preset.provider
    || (state.settings && state.settings.default_provider)
    || (models.providers.find((p) => p.configured) || {}).id
    || providerIds[0] || 'deepseek';

  const titleInput = h('input', { type: 'text', placeholder: '例如：接口重构方案讨论' });
  const projectSelect = h('select', {},
    projects.map((p) => h('option', { value: p.id, text: `${p.name} — ${p.path}` })));
  if (preset.project_id) projectSelect.value = preset.project_id;
  const cwdInput = h('input', { type: 'text', placeholder: '留空则使用所选项目目录；也可直接填自定义工作目录' });
  const engineSelect = h('select', {},
    models.engines.map((e) => h('option', {
      value: e.id,
      text: `${e.name}${e.available ? '（已安装）' : '（未检测到）'}`,
    })).concat([h('option', { value: 'api', text: '模型平台（API）' })]));
  const providerSelect = h('select', {},
    models.providers.map((p) => h('option', {
      value: p.id,
      text: `${p.name}${p.configured ? '（已配置）' : '（未配置 Key）'}`,
    })));
  const providerField = h('div', { class: 'field' }, h('label', { text: '模型平台' }), providerSelect);
  const modelInput = h('input', { type: 'text', list: 'new-session-models', placeholder: '留空使用默认模型' });
  const datalist = h('datalist', { id: 'new-session-models' });
  const modelHint = h('div', { class: 'hint' });
  const permissionSelect = h('select', {},
    ['default', 'plan', 'acceptEdits', 'bypassPermissions'].map((m) => h('option', { value: m, text: m })));
  if (state.settings) permissionSelect.value = state.settings.default_permission_mode || 'default';
  const messageInput = h('textarea', { rows: 3, placeholder: '可选：首条消息，创建后立即发送' });

  const syncSelection = () => {
    engine = engineSelect.value;
    provider = providerSelect.value;
    const isApi = engine === 'api';
    providerField.style.display = isApi ? '' : 'none';
    const prov = models.providers.find((p) => p.id === provider);
    const engineInfo = models.engines.find((e) => e.id === engine);
    datalist.innerHTML = '';
    if (isApi && prov) {
      for (const m of prov.models || []) datalist.append(h('option', { value: m.id, text: m.name }));
      modelInput.placeholder = `默认：${prov.default_model || (prov.models[0] && prov.models[0].id) || '请填写模型 ID'}`;
      modelHint.textContent = prov.configured
        ? `接口：${prov.base_url} · 使用环境变量或已保存的 API Key`
        : `该平台尚未配置 API Key，发送消息前请到「设置 → 模型平台」完成配置（或设置环境变量 ${prov.env_key}）。`;
    } else if (engineInfo) {
      modelInput.placeholder = '留空使用 CLI 默认模型（也可填任意该引擎支持的模型名）';
      modelHint.textContent = engineInfo.available
        ? `${engineInfo.name} 已就绪，将使用本机登录态执行。`
        : `${engineInfo.name} 未检测到，请先安装并登录，或在「设置 → 引擎与默认」中指定可执行文件路径。`;
    }
  };
  engineSelect.value = engine;
  providerSelect.value = provider;
  engineSelect.addEventListener('change', syncSelection);
  providerSelect.addEventListener('change', syncSelection);
  syncSelection();

  let close;
  const submit = async () => {
    const payload = {
      title: titleInput.value.trim(),
      project_id: projectSelect.value,
      cwd: cwdInput.value.trim() || undefined,
      engine: engineSelect.value,
      provider: providerSelect.value,
      model: modelInput.value.trim(),
      permission_mode: permissionSelect.value,
    };
    const msg = messageInput.value.trim();
    if (msg) payload.message = msg;
    try {
      close();
      await createSession(payload);
      toast('会话已创建', 'ok');
    } catch (e) {
      toast(e.message, 'error', 5000);
    }
  };

  const body = h('div', {},
    h('div', { class: 'field' }, h('label', { text: '会话标题' }), titleInput),
    h('div', { class: 'row' },
      h('div', { class: 'field' }, h('label', { text: '项目 / 工作目录' }), projectSelect),
      h('div', { class: 'field' }, h('label', { text: '自定义工作目录（可选）' }), cwdInput)),
    h('div', { class: 'row' },
      h('div', { class: 'field' }, h('label', { text: '执行引擎' }), engineSelect),
      providerField),
    h('div', { class: 'row' },
      h('div', { class: 'field' }, h('label', { text: '模型' }), modelInput, datalist, modelHint),
      h('div', { class: 'field' }, h('label', { text: '权限模式' }), permissionSelect,
        h('div', { class: 'hint', text: 'default 最安全；bypassPermissions 会跳过审批，请谨慎使用' }))),
    h('div', { class: 'field' }, h('label', { text: '首条消息（可选）' }), messageInput));

  close = openModal({
    title: '新建会话',
    body,
    footer: [
      h('button', { class: 'btn-secondary', text: '取消', onClick: () => close() }),
      h('button', { class: 'btn-primary', style: { width: 'auto' }, text: '创建会话', onClick: submit }),
    ],
  });
  setTimeout(() => titleInput.focus(), 30);
}
