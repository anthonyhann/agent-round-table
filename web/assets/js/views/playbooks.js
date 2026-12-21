// views/playbooks.js —— 内置架构蓝图：卡片列表与正文阅读。

import { h, toast, openModal } from '../util.js';
import { renderMarkdown, highlightIn } from '../md.js';
import { api } from '../api.js';
import { state } from '../store.js';

export function renderPlaybooks(container) {
  container.innerHTML = '';
  const playbooks = state.playbooks || [];

  const head = h('div', { class: 'page-head' },
    h('div', {},
      h('h1', { text: '架构蓝图 · Playbooks' }),
      h('p', { text: '经过实践打磨的工作方式，帮你快速搭起自己的 AI 团队协作流。' })));

  const cards = h('div', { class: 'cards' },
    playbooks.map((p) => h('div', {
      class: 'card playbook-card',
      onClick: () => openPlaybook(p.id),
    },
    h('h3', { text: p.title }),
    h('p', { text: p.description || '' }),
    h('div', { class: 'card-actions' },
      h('button', { class: 'btn-secondary btn-sm', text: '阅读蓝图', onClick: (e) => { e.stopPropagation(); openPlaybook(p.id); } })))));

  container.append(head, playbooks.length ? cards : h('div', { class: 'empty-hint', text: '暂无内置蓝图。' }));
}

async function openPlaybook(id) {
  try {
    const data = await api('GET', `api/playbooks/${id}`);
    const content = h('div', { class: 'md-body', html: renderMarkdown(data.content || '') });
    openModal({
      title: data.title || '蓝图',
      body: h('div', {},
        data.description ? h('div', { class: 'notice', text: data.description }) : null,
        content),
    });
    highlightIn(content);
  } catch (e) {
    toast(e.message || '读取蓝图失败', 'error');
  }
}
