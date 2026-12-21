// views/missions.js —— Mission 任务台：总览统计、任务卡片、状态流转与纪要。

import { h, fmtTime, openModal, toast } from '../util.js';
import {
  state, scheduleRender, loadSession, createMission, patchMission, deleteMission,
} from '../store.js';

const STATUS_LABEL = {
  planning: '规划中',
  in_progress: '进行中',
  review: '评审中',
  done: '已完成',
  closed: '已关闭',
};
const STATUS_ORDER = ['planning', 'in_progress', 'review', 'done', 'closed'];

export function renderMissions(container) {
  container.innerHTML = '';
  const insights = state.missionsInsights || { total: 0, active: 0, by_status: {} };
  const missions = state.missions || [];

  const head = h('div', { class: 'page-head' },
    h('div', {},
      h('h1', { text: 'Mission 任务台' }),
      h('p', { text: '把专题工作当成 Mission 来跟踪：目标、状态、进度、纪要与负责会话，一屏掌握。' })),
    h('button', { class: 'btn-primary', style: { width: 'auto' }, text: '＋ 新建 Mission', onClick: openCreateMission }));

  const stats = h('div', { class: 'stat-row' },
    h('div', { class: 'stat' }, h('div', { class: 'num', text: String(insights.total || 0) }), h('div', { class: 'label', text: '全部任务' })),
    h('div', { class: 'stat' }, h('div', { class: 'num', text: String(insights.active ?? insights.total ?? 0) }), h('div', { class: 'label', text: '进行中' })),
    h('div', { class: 'stat' }, h('div', { class: 'num', text: String((insights.by_status && insights.by_status.done) || 0) }), h('div', { class: 'label', text: '已完成' })),
    h('div', { class: 'stat' }, h('div', { class: 'num', text: String((insights.by_status && insights.by_status.review) || 0) }), h('div', { class: 'label', text: '待评审' })));

  const cards = missions.length
    ? h('div', { class: 'cards' }, missions.map(renderMissionCard))
    : h('div', { class: 'empty-hint', text: '还没有 Mission。点击右上角「新建 Mission」创建第一个专题任务，或直接在对话里让主控帮你规划。' });

  container.append(head, stats, cards);
}

function renderMissionCard(m) {
  const owner = (state.sessions || []).find((s) => s.id === m.owner_session);
  const statusSel = h('select', { class: 'status-select' },
    STATUS_ORDER.map((s) => h('option', { value: s, text: STATUS_LABEL[s] || s })));
  statusSel.value = m.status || 'planning';
  statusSel.addEventListener('change', () => patchMission(m.id, { status: statusSel.value }));

  const noteInput = h('input', { type: 'text', placeholder: '追加一条纪要…' });
  const addNote = async () => {
    const text = noteInput.value.trim();
    if (!text) return;
    noteInput.value = '';
    await patchMission(m.id, { note: text });
  };
  noteInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') addNote(); });

  return h('div', { class: 'card mission-card' },
    h('h3', {},
      h('span', { style: { flex: 1, minWidth: 0 }, text: m.title }),
      h('span', { class: `tag ${m.status === 'done' ? 'ok' : m.status === 'review' ? 'accent' : ''}`, text: STATUS_LABEL[m.status] || m.status })),
    m.goal ? h('p', { text: m.goal }) : null,
    h('div', { class: 'progress', title: `${m.progress || 0}%` }, h('div', { style: { width: `${Math.max(2, m.progress || 0)}%` } })),
    h('div', { class: 'mission-meta' },
      statusSel,
      h('span', { class: 'muted', text: `${m.progress || 0}% · 更新于 ${fmtTime(m.updated_at)}` })),
    m.owner_session ? h('div', { class: 'mission-owner' },
      h('span', { class: 'muted', text: '负责会话：' }),
      h('button', {
        class: 'link-btn',
        text: owner ? owner.title : m.owner_session,
        onClick: () => loadSession(m.owner_session),
      })) : null,
    (m.notes || []).length ? h('div', { class: 'mission-notes' },
      (m.notes || []).map((n) => h('div', { class: 'note-line', text: n }))) : null,
    h('div', { class: 'mission-note-add' }, noteInput,
      h('button', { class: 'btn-secondary btn-sm', text: '添加纪要', onClick: addNote })),
    h('div', { class: 'card-actions' },
      h('button', {
        class: 'btn-ghost btn-sm', text: '打开会话',
        disabled: !owner,
        title: owner ? '定位到负责会话' : '未关联会话',
        onClick: () => { if (m.owner_session) loadSession(m.owner_session); },
      }),
      h('button', {
        class: 'btn-ghost btn-sm btn-danger', text: '删除',
        onClick: () => deleteMission(m.id),
      })));
}

function openCreateMission() {
  const titleInput = h('input', { type: 'text', placeholder: '例如：v2 接口重构与回归' });
  const goalInput = h('textarea', { rows: 3, placeholder: '任务目标与验收标准' });
  const statusSel = h('select', {}, STATUS_ORDER.map((s) => h('option', { value: s, text: STATUS_LABEL[s] })));
  statusSel.value = 'planning';
  const ownerSel = h('select', {},
    h('option', { value: '', text: '暂不关联会话' }),
    (state.sessions || []).filter((s) => !s.archived).map((s) => h('option', { value: s.id, text: s.title })));
  if (state.activeSid) ownerSel.value = state.activeSid;

  let close;
  const submit = async () => {
    if (!titleInput.value.trim()) { toast('请填写任务标题', 'error'); return; }
    await createMission({
      title: titleInput.value.trim(),
      goal: goalInput.value.trim(),
      status: statusSel.value,
      owner_session: ownerSel.value || null,
    });
    close();
    scheduleRender();
  };
  close = openModal({
    title: '新建 Mission',
    narrow: true,
    body: h('div', {},
      h('div', { class: 'field' }, h('label', { text: '任务标题' }), titleInput),
      h('div', { class: 'field' }, h('label', { text: '目标与验收标准' }), goalInput),
      h('div', { class: 'row' },
        h('div', { class: 'field' }, h('label', { text: '初始状态' }), statusSel),
        h('div', { class: 'field' }, h('label', { text: '负责会话' }), ownerSel))),
    footer: [
      h('button', { class: 'btn-secondary', text: '取消', onClick: () => close() }),
      h('button', { class: 'btn-primary', style: { width: 'auto' }, text: '创建', onClick: submit }),
    ],
  });
  setTimeout(() => titleInput.focus(), 30);
}
