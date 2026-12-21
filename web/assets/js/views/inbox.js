// views/inbox.js —— 通知中心：未读提醒、会话定位、批量操作。

import { h, fmtTime } from '../util.js';
import {
  state, loadSession, markNotificationsRead,
  clearReadNotifications, testNotification,
} from '../store.js';

const LEVEL_LABEL = { info: '信息', warn: '提醒', p0: '紧急', error: '错误' };

export function renderInbox(container) {
  container.innerHTML = '';
  const items = state.notifications || [];

  const head = h('div', { class: 'page-head' },
    h('div', {},
      h('h1', { text: '收件箱' }),
      h('p', { text: state.unread ? `有 ${state.unread} 条未读通知` : '所有通知均已读' })),
    h('div', { class: 'card-actions', style: { marginTop: 0 } },
      h('button', { class: 'btn-secondary', text: '全部已读', onClick: () => markNotificationsRead(['all']) }),
      h('button', { class: 'btn-secondary', text: '清理已读', onClick: clearReadNotifications }),
      h('button', { class: 'btn-ghost', text: '发送测试通知', onClick: testNotification })));

  const list = items.length
    ? h('div', { class: 'list notif-list' },
      items.map((n) => h('div', { class: `list-row notif-row${n.read ? ' read' : ''}` },
        h('span', { class: `status-dot ${n.level === 'p0' || n.level === 'error' ? 'error' : n.level === 'warn' ? 'busy' : 'idle'}` }),
        h('div', { class: 'grow' },
          h('div', { class: 'title' },
            h('span', { class: `tag ${n.level === 'p0' || n.level === 'error' ? 'danger' : n.level === 'warn' ? 'accent' : ''}`, text: LEVEL_LABEL[n.level] || n.level || '信息' }),
            ' ',
            n.title),
          n.body ? h('div', { class: 'desc', text: n.body }) : null,
          h('div', { class: 'desc', text: fmtTime(n.ts) })),
        n.sid ? h('button', {
          class: 'btn-secondary btn-sm', text: '查看会话',
          onClick: () => loadSession(n.sid),
        }) : null,
        n.read ? null : h('button', {
          class: 'btn-ghost btn-sm', text: '标为已读',
          onClick: () => markNotificationsRead([n.id]),
        }))))
    : h('div', { class: 'empty-hint', text: '暂无通知。会话执行失败、定时任务结果等事件会出现在这里。' });

  container.append(head, list);
}
