// app.js —— 前端入口：注册渲染器、按视图切换顶栏/侧栏/主区域。

import { state, registerRender, init, scheduleRender } from './store.js';
import { renderTopbar } from './views/topbar.js';
import { renderSidebar } from './views/sidebar.js';
import { renderChat } from './views/chat.js';
import { renderMissions } from './views/missions.js';
import { renderInbox } from './views/inbox.js';
import { renderPlaybooks } from './views/playbooks.js';

function render() {
  if (!state.ready) return;
  renderTopbar();
  renderSidebar();
  const main = document.getElementById('main');
  if (!main) return;
  const hadComposerFocus = document.activeElement && document.activeElement.id === 'composer-input';
  main.innerHTML = '';
  if (state.view === 'chat') {
    // 重渲染期间保持输入框焦点（清空 DOM 会同步触发 blur）
    if (hadComposerFocus) state.focusComposer = true;
    renderChat(main);
    return;
  }
  const view = document.createElement('div');
  view.className = 'view';
  main.appendChild(view);
  if (state.view === 'missions') renderMissions(view);
  else if (state.view === 'inbox') renderInbox(view);
  else if (state.view === 'playbooks') renderPlaybooks(view);
  else renderChat(main);
}

registerRender(render);

init().catch((e) => {
  console.error('[agent-round-table] 初始化失败', e);
  const root = document.getElementById('main');
  if (root) {
    root.innerHTML = `<div class="empty-state"><h2>无法连接到圆桌派服务</h2><p>${String(e && e.message || e)}</p><p>请确认服务已启动，然后刷新页面。</p></div>`;
  }
});

// 方便调试与视图间跳转
window.__AGENT_ROUND_TABLE__ = { state, scheduleRender };
