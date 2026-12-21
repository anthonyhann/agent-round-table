// store.js —— 全局状态、服务端事件流与所有 API 动作。

import { api, bootstrapSession, connectEventStream } from './api.js';
import { toast, setTheme, confirmDialog } from './util.js';

export const state = {
  ready: false,
  brand: null,
  dataDir: '',
  instanceId: '',
  settings: null,
  models: null,
  sessions: [],
  projects: [],
  notifications: [],
  unread: 0,
  missions: [],
  missionsInsights: null,
  scheduled: [],
  agentPacks: [],
  installedRoles: [],
  skills: [],
  bridgedSkills: [],
  playbooks: [],
  readiness: null,
  system: null,
  view: 'chat',
  activeSid: null,
  messages: [],
  messagesSid: null,
  streams: new Map(),
  draft: '',
  autoScroll: true,
  focusComposer: false,
  eventConnected: false,
  settingsOpen: false,
  settingsTab: 'providers',
  sidebarQuery: '',
};

let renderFn = () => {};
let scheduled = false;
let eventAbort = null;

export function registerRender(fn) { renderFn = fn; }
export function scheduleRender() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    try { renderFn(); } catch (e) { console.error('[agent-round-table] 渲染失败', e); }
  });
}

export function activeSession() {
  return state.sessions.find((s) => s.id === state.activeSid) || null;
}

export function getStream(sid) {
  return state.streams.get(sid) || null;
}

function ensureStream(sid) {
  if (!state.streams.has(sid)) {
    state.streams.set(sid, { text: '', reasoning: '', tools: [] });
  }
  return state.streams.get(sid);
}

function sortSessions() {
  state.sessions.sort((a, b) => {
    const chief = (b.is_chief ? 1 : 0) - (a.is_chief ? 1 : 0);
    if (chief) return chief;
    const arch = (a.archived ? 1 : 0) - (b.archived ? 1 : 0);
    if (arch) return arch;
    return (b.updated_at || 0) - (a.updated_at || 0);
  });
}

function upsertSession(session) {
  if (!session || !session.id) return;
  const idx = state.sessions.findIndex((s) => s.id === session.id);
  if (idx >= 0) state.sessions[idx] = { ...state.sessions[idx], ...session };
  else state.sessions.push(session);
  sortSessions();
}

function applyBootstrap(data) {
  state.brand = data.brand;
  state.dataDir = data.data_dir || '';
  state.instanceId = data.instance_id || '';
  state.settings = data.settings;
  state.models = data.models;
  state.sessions = data.sessions || [];
  state.projects = data.projects || [];
  state.notifications = (data.notifications && data.notifications.items) || [];
  state.unread = (data.notifications && data.notifications.unread) || 0;
  state.missions = data.missions || [];
  state.missionsInsights = data.missions_insights || null;
  state.scheduled = data.scheduled || [];
  state.agentPacks = data.agent_packs || [];
  state.installedRoles = data.installed_roles || [];
  state.skills = data.skills || [];
  state.bridgedSkills = data.bridged_skills || [];
  state.playbooks = data.playbooks || [];
  state.readiness = data.readiness || null;
  state.system = data.system || null;
  sortSessions();
}

export async function refreshBootstrap() {
  const data = await api('GET', 'api/bootstrap');
  applyBootstrap(data);
  scheduleRender();
}

export async function refreshSettings() {
  state.settings = await api('GET', 'api/settings');
  state.models = await api('GET', 'api/models');
  state.readiness = await api('GET', 'api/env/readiness');
  scheduleRender();
}

export async function refreshPacks() {
  const data = await api('GET', 'api/agent-packs');
  state.agentPacks = data.packs || [];
  state.installedRoles = data.installed_roles || [];
  scheduleRender();
}

export async function refreshSkills() {
  const data = await api('GET', 'api/skills/external');
  state.skills = data.skills || [];
  state.bridgedSkills = data.bridged || [];
  scheduleRender();
}

export async function refreshNotifications() {
  const data = await api('GET', 'api/notifications');
  state.notifications = data.items || [];
  state.unread = data.unread || 0;
  scheduleRender();
}

export async function refreshMissions() {
  const data = await api('GET', 'api/missions');
  state.missions = data.missions || [];
  state.missionsInsights = data.insights || null;
  scheduleRender();
}

export async function refreshScheduled() {
  const data = await api('GET', 'api/scheduled-tasks');
  state.scheduled = data.tasks || [];
  scheduleRender();
}

export async function refreshReadiness() {
  state.readiness = await api('GET', 'api/env/readiness');
  state.models = await api('GET', 'api/models');
  state.system = await api('GET', 'api/system/status');
  scheduleRender();
}

function handleEvent(ev) {
  if (!ev || !ev.type) return;
  switch (ev.type) {
    case 'hello':
      state.eventConnected = true;
      scheduleRender();
      break;
    case 'session.created':
    case 'session.updated':
      upsertSession(ev.session);
      scheduleRender();
      break;
    case 'session.deleted':
      state.sessions = state.sessions.filter((s) => s.id !== ev.sid);
      if (state.activeSid === ev.sid) {
        const next = state.sessions.find((s) => !s.archived) || null;
        if (next) loadSession(next.id);
        else { state.activeSid = null; state.messages = []; state.messagesSid = null; }
      }
      scheduleRender();
      break;
    case 'message.appended':
      if (ev.sid === state.activeSid && ev.message) {
        if (!state.messages.some((m) => m.id === ev.message.id)) {
          state.messages = [...state.messages, ev.message];
        }
        if (ev.message.role === 'assistant') state.streams.delete(ev.sid);
        state.autoScroll = true;
        const s = state.sessions.find((x) => x.id === ev.sid);
        if (s) {
          s.preview = String(ev.message.content || '').slice(0, 80);
          s.message_count = (s.message_count || 0) + 1;
          s.updated_at = ev.message.ts || s.updated_at;
        }
        scheduleRender();
      }
      break;
    case 'turn.delta': {
      const st = ensureStream(ev.sid);
      st.text += ev.text || '';
      scheduleRender();
      break;
    }
    case 'turn.reasoning': {
      const st = ensureStream(ev.sid);
      st.reasoning += ev.text || '';
      scheduleRender();
      break;
    }
    case 'turn.tool': {
      const st = ensureStream(ev.sid);
      if (ev.phase === 'start') {
        st.tools.push({ name: ev.name || 'tool', input: ev.input || '', output: '' });
      } else {
        const last = [...st.tools].reverse().find((t) => !t.output);
        if (last) last.output = ev.output || '';
        else st.tools.push({ name: ev.name || 'tool', input: '', output: ev.output || '' });
      }
      scheduleRender();
      break;
    }
    case 'turn.done':
      state.streams.delete(ev.sid);
      if (ev.status === 'error' && ev.error) toast(`执行失败：${ev.error}`, 'error', 5000);
      scheduleRender();
      break;
    case 'session.cleared':
      if (ev.sid === state.activeSid) state.messages = [];
      scheduleRender();
      break;
    case 'queue.updated': {
      const s = state.sessions.find((x) => x.id === ev.sid);
      if (s) s.queue = ev.count || 0;
      scheduleRender();
      break;
    }
    case 'notification.created': {
      if (ev.notification) {
        state.notifications = [ev.notification, ...state.notifications.filter((n) => n.id !== ev.notification.id)];
        state.unread = state.notifications.filter((n) => !n.read).length;
        const lv = ev.notification.level === 'p0' ? 'error' : 'info';
        toast(`${String(ev.notification.level || '').toUpperCase()} · ${ev.notification.title}`, lv, 4500);
      }
      scheduleRender();
      break;
    }
    case 'notifications.updated':
      refreshNotifications().catch(() => {});
      break;
    case 'missions.updated':
      refreshMissions().catch(() => {});
      break;
    case 'scheduled.updated':
      refreshScheduled().catch(() => {});
      break;
    case 'agent_packs.updated':
      refreshPacks().catch(() => {});
      break;
    default:
      break;
  }
}

async function eventLoop() {
  while (true) {
    try {
      eventAbort = new AbortController();
      await connectEventStream(handleEvent, eventAbort.signal);
    } catch (e) {
      if (e && e.name === 'AbortError') return;
      if (e && e.status === 401) {
        try { await bootstrapSession(); } catch {}
      }
    }
    state.eventConnected = false;
    scheduleRender();
    await new Promise((r) => setTimeout(r, 1600));
  }
}

export async function init() {
  await bootstrapSession();
  await refreshBootstrap();
  const savedTheme = (() => { try { return localStorage.getItem('agent-round-table.theme'); } catch { return null; } })();
  if (state.settings) setTheme(savedTheme || state.settings.theme || 'dark');
  const hashMatch = location.hash.match(/session=([a-zA-Z0-9-]+)/);
  const saved = hashMatch ? hashMatch[1] : null;
  const target = state.sessions.find((s) => s.id === saved)
    || state.sessions.find((s) => s.is_chief && !s.archived)
    || state.sessions.find((s) => !s.archived)
    || null;
  if (target) await loadSession(target.id, false);
  state.ready = true;
  eventLoop();
  scheduleRender();
}

export async function loadSession(sid, render = true) {
  if (!sid) return;
  state.activeSid = sid;
  state.view = 'chat';
  try { localStorage.setItem('agent-round-table.active', sid); } catch {}
  try { history.replaceState(null, '', `#session=${sid}`); } catch {}
  try {
    const data = await api('GET', `api/sessions/${sid}`);
    state.messages = data.messages || [];
    state.messagesSid = sid;
    if (data.session) upsertSession(data.session);
  } catch (e) {
    state.messages = [];
    state.messagesSid = sid;
    toast(e.message, 'error');
  }
  state.autoScroll = true;
  if (render) scheduleRender();
}

export async function createSession(payload) {
  const data = await api('POST', 'api/sessions', payload);
  upsertSession(data);
  await loadSession(data.id);
  return data;
}

export async function sendMessage(textArg) {
  const sid = state.activeSid;
  const text = String(textArg ?? state.draft).trim();
  if (!sid || !text) return;
  if (text === '/clear') {
    state.draft = '';
    await api('POST', `api/sessions/${sid}/clear`);
    await loadSession(sid);
    return;
  }
  if (text === '/compact') {
    state.draft = '';
    await api('POST', `api/sessions/${sid}/compact`);
    return;
  }
  state.draft = '';
  try {
    const res = await api('POST', `api/sessions/${sid}/messages`, { text });
    if (res.queued) toast(`当前轮次进行中，消息已加入队列（共 ${res.queue} 条）`, 'info');
    else if (res.message && !state.messages.some((m) => m.id === res.message.id)) {
      state.messages = [...state.messages, res.message];
      state.autoScroll = true;
      scheduleRender();
    }
  } catch (e) {
    state.draft = text;
    toast(e.message, 'error');
    scheduleRender();
  }
}

export async function interruptSession() {
  if (!state.activeSid) return;
  try {
    await api('POST', `api/sessions/${state.activeSid}/interrupt`);
    toast('已请求中断当前轮次', 'info');
  } catch (e) { toast(e.message, 'error'); }
}

export async function clearQueue() {
  if (!state.activeSid) return;
  try {
    await api('POST', `api/sessions/${state.activeSid}/queue/clear`);
    toast('已清空排队消息', 'info');
  } catch (e) { toast(e.message, 'error'); }
}

export async function patchSession(sid, patch) {
  try {
    const data = await api('PATCH', `api/sessions/${sid}`, patch);
    if (data.session) upsertSession(data.session);
    scheduleRender();
    return data.session;
  } catch (e) { toast(e.message, 'error'); return null; }
}

export async function deleteSession(sid) {
  const s = state.sessions.find((x) => x.id === sid);
  const ok = await confirmDialog(`确定删除会话「${s ? s.title : sid}」？该会话的历史记录将从本机移除，且不可恢复。`, {
    title: '删除会话', okText: '删除', danger: true,
  });
  if (!ok) return;
  try {
    await api('DELETE', `api/sessions/${sid}`);
    state.sessions = state.sessions.filter((x) => x.id !== sid);
    if (state.activeSid === sid) {
      const next = state.sessions.find((x) => !x.archived) || null;
      if (next) await loadSession(next.id);
      else { state.activeSid = null; state.messages = []; state.messagesSid = null; }
    }
    scheduleRender();
  } catch (e) { toast(e.message, 'error'); }
}

export async function addProject(name, path) {
  try {
    const data = await api('POST', 'api/projects', { name, path });
    state.projects = [...state.projects.filter((p) => p.id !== data.project.id), data.project];
    scheduleRender();
    return data.project;
  } catch (e) { toast(e.message, 'error'); return null; }
}

export async function deleteProject(id) {
  try {
    await api('DELETE', `api/projects/${id}`);
    state.projects = state.projects.filter((p) => p.id !== id);
    scheduleRender();
  } catch (e) { toast(e.message, 'error'); }
}

export async function saveSettings(patch) {
  try {
    state.settings = await api('PATCH', 'api/settings', patch);
    state.models = await api('GET', 'api/models');
    if (patch.theme) setTheme(patch.theme);
    scheduleRender();
    toast('设置已保存', 'ok');
    return true;
  } catch (e) { toast(e.message, 'error'); return false; }
}

export async function saveProvider(id, patch) {
  try {
    const updated = await api('PATCH', `api/providers/${id}`, patch);
    state.settings.providers = state.settings.providers.map((p) => (p.id === id ? updated : p));
    state.models = await api('GET', 'api/models');
    state.readiness = await api('GET', 'api/env/readiness');
    scheduleRender();
    toast('平台配置已保存', 'ok');
    return updated;
  } catch (e) { toast(e.message, 'error'); return null; }
}

export async function testProvider(id) {
  try {
    const res = await api('POST', `api/providers/${id}/test`);
    if (res.ok) toast(`连接成功：发现 ${(res.models || []).length} 个模型`, 'ok');
    else toast(`连接失败（HTTP ${res.status}）：${res.message || '无响应'}`, 'error', 5000);
    return res;
  } catch (e) { toast(e.message, 'error'); return null; }
}

export async function installPack(id) {
  try {
    const res = await api('POST', `api/agent-packs/${id}/install`);
    toast(`已装配：新增 ${res.added.length} 个角色，跳过 ${res.skipped.length} 个${res.errors.length ? `，失败 ${res.errors.length} 个` : ''}`, res.errors.length ? 'error' : 'ok', 4500);
    await refreshPacks();
  } catch (e) { toast(e.message, 'error'); }
}

export async function uninstallPack(id) {
  try {
    const res = await api('POST', `api/agent-packs/${id}/uninstall`);
    toast(`已卸载：移除 ${res.removed.length} 个角色${res.kept_shared.length ? `，保留共享 ${res.kept_shared.length} 个` : ''}`, 'ok', 4000);
    await refreshPacks();
  } catch (e) { toast(e.message, 'error'); }
}

export async function syncSkills(names) {
  try {
    const res = await api('POST', 'api/skills/bridge/sync', { names });
    state.bridgedSkills = res.bridged || [];
    toast(`已桥接 ${res.linked.length} 个技能`, 'ok');
    await refreshSkills();
  } catch (e) { toast(e.message, 'error'); }
}

export async function unsyncSkills(names) {
  try {
    const res = await api('POST', 'api/skills/bridge/unsync', { names });
    state.bridgedSkills = res.bridged || [];
    toast('已取消桥接', 'ok');
    await refreshSkills();
  } catch (e) { toast(e.message, 'error'); }
}

export async function markNotificationsRead(ids = []) {
  try {
    const res = await api('POST', 'api/notifications/read', { ids });
    state.unread = res.unread || 0;
    state.notifications = state.notifications.map((n) => (ids.length === 0 || ids.includes('all') || ids.includes(n.id) ? { ...n, read: true } : n));
    scheduleRender();
  } catch (e) { toast(e.message, 'error'); }
}

export async function clearReadNotifications() {
  try {
    await api('POST', 'api/notifications/clear-read');
    await refreshNotifications();
    toast('已清理已读通知', 'ok');
  } catch (e) { toast(e.message, 'error'); }
}

export async function testNotification() {
  try {
    await api('POST', 'api/notifications/test');
  } catch (e) { toast(e.message, 'error'); }
}

export async function createMission(payload) {
  try {
    await api('POST', 'api/missions', payload);
    await refreshMissions();
    toast('Mission 已创建', 'ok');
  } catch (e) { toast(e.message, 'error'); }
}

export async function patchMission(id, patch) {
  try {
    await api('PATCH', `api/missions/${id}`, patch);
    await refreshMissions();
  } catch (e) { toast(e.message, 'error'); }
}

export async function deleteMission(id) {
  const ok = await confirmDialog('确定删除这个 Mission 吗？', { title: '删除 Mission', okText: '删除', danger: true });
  if (!ok) return;
  try {
    await api('DELETE', `api/missions/${id}`);
    await refreshMissions();
  } catch (e) { toast(e.message, 'error'); }
}

export async function createScheduled(payload) {
  try {
    await api('POST', 'api/scheduled-tasks', payload);
    await refreshScheduled();
    toast('定时任务已创建', 'ok');
  } catch (e) { toast(e.message, 'error'); }
}

export async function patchScheduled(id, patch) {
  try {
    await api('PATCH', `api/scheduled-tasks/${id}`, patch);
    await refreshScheduled();
  } catch (e) { toast(e.message, 'error'); }
}

export async function deleteScheduled(id) {
  try {
    await api('DELETE', `api/scheduled-tasks/${id}`);
    await refreshScheduled();
  } catch (e) { toast(e.message, 'error'); }
}

export async function runScheduled(id) {
  try {
    await api('POST', `api/scheduled-tasks/${id}/run`);
    toast('已触发执行', 'info');
    setTimeout(() => refreshScheduled().catch(() => {}), 800);
  } catch (e) { toast(e.message, 'error'); }
}

export async function restoreChief() {
  try {
    const res = await api('POST', 'api/chief/restore');
    state.sessions = res.sessions || state.sessions;
    sortSessions();
    const chief = state.sessions.find((s) => s.is_chief);
    if (chief) await loadSession(chief.id);
    toast('已恢复默认主控会话', 'ok');
  } catch (e) { toast(e.message, 'error'); }
}

export async function setView(view) {
  state.view = view;
  if (view === 'inbox') await refreshNotifications().catch(() => {});
  if (view === 'missions') await refreshMissions().catch(() => {});
  scheduleRender();
}
