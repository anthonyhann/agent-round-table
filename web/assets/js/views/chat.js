// views/chat.js —— 对话视图：消息流、流式输出、工具调用、输入框与斜杠指令。

import { h, icon, toast, fmtTime } from '../util.js';
import { renderMarkdown, highlightIn } from '../md.js';
import {
  state, activeSession, getStream, scheduleRender, sendMessage, interruptSession,
  clearQueue, patchSession, deleteSession, setView,
} from '../store.js';
import { openNewSessionModal } from './sidebar.js';
import { openSettings } from './settings.js';

const SLASH_ITEMS = [
  { cmd: '/clear', desc: '清空当前会话历史与原生上下文' },
  { cmd: '/compact', desc: '压缩上下文：保留历史，下一轮开启新的原生会话' },
];

function toolCard(name, input, output) {
  return h('details', { class: 'tool-card' },
    h('summary', {},
      h('span', { text: `🔧 ${name}` }),
      output ? h('span', { class: 'muted', text: '已完成' }) : h('span', { class: 'muted', text: '执行中…' })),
    input ? h('pre', { text: input }) : null,
    output ? h('pre', { text: output }) : null);
}

function renderMessage(m) {
  const role = m.role || 'assistant';
  const who = role === 'user' ? '你' : role === 'assistant' ? '圆桌派' : '系统';
  const avatar = role === 'user' ? '你' : role === 'assistant' ? '圆' : '·';
  const bubble = role === 'assistant'
    ? h('div', { class: 'bubble', html: renderMarkdown(m.content) })
    : h('div', { class: 'bubble', style: role === 'user' ? { whiteSpace: 'pre-wrap' } : null, text: m.content });
  return h('div', { class: `msg-wrap ${role}` },
    h('div', { class: `avatar ${role}`, text: avatar }),
    h('div', { class: 'msg' },
      h('div', { class: 'who' },
        h('span', { text: who }),
        m.ts ? h('span', { text: fmtTime(m.ts) }) : null),
      m.reasoning ? h('details', { class: 'reasoning' },
        h('summary', { text: '思考过程' }),
        h('div', { class: 'body', text: m.reasoning })) : null,
      bubble,
      (m.tools || []).length ? h('div', {}, m.tools.map((t) => toolCard(t.name, t.input, t.output))) : null));
}

function renderStreaming(stream) {
  if (!stream) return null;
  const hasContent = stream.text || stream.reasoning || (stream.tools && stream.tools.length);
  return h('div', { class: 'msg-wrap assistant', id: 'streaming-message' },
    h('div', { class: 'avatar assistant', text: '圆' }),
    h('div', { class: 'msg' },
      h('div', { class: 'who' }, h('span', { text: '圆桌派' }), h('span', { text: '正在生成…' })),
      stream.reasoning ? h('details', { class: 'reasoning', open: false },
        h('summary', { text: '思考过程' }),
        h('div', { class: 'body', text: stream.reasoning })) : null,
      stream.text
        ? h('div', { class: 'bubble', html: `${renderMarkdown(stream.text)}<span class="streaming-cursor"></span>` })
        : (hasContent ? null : h('div', { class: 'typing' }, '正在等待模型响应…')),
      (stream.tools || []).map((t) => toolCard(t.name, t.input, t.output))));
}

export function renderChat(main) {
  main.innerHTML = '';
  const session = activeSession();
  if (!session) {
    main.append(renderEmpty());
    return;
  }
  const busy = session.status === 'busy';
  const project = (state.projects || []).find((p) => p.id === session.project_id);
  const engineLabel = session.engine === 'api' ? (session.provider || 'api') : session.engine;

  const head = h('div', { class: 'chat-head' },
    h('div', { style: { minWidth: 0 } },
      h('div', { class: 'title', text: session.title }),
      h('div', { class: 'sub' },
        h('span', { class: `status-dot ${session.status || 'idle'}` }),
        h('span', { text: busy ? '运行中' : session.status === 'error' ? '上次执行失败' : '空闲' }),
        h('span', { class: 'tag accent', text: engineLabel }),
        session.model ? h('span', { class: 'tag', text: session.model }) : null,
        h('span', { class: 'tag', text: session.permission_mode || 'default' }),
        project ? h('span', { class: 'tag', text: project.name }) : null)),
    h('div', { class: 'actions' },
      busy ? h('button', {
        class: 'btn-secondary btn-danger btn-sm',
        onClick: interruptSession,
        html: `${icon('stop', 13)} 中断`,
      }) : null,
      h('button', {
        class: 'btn-ghost btn-sm', title: '清空上下文（/clear）', text: '清空',
        onClick: async () => {
          try { await sendMessage('/clear'); toast('已清空上下文', 'ok'); } catch (e) { toast(e.message, 'error'); }
        },
      }),
      h('button', {
        class: 'btn-ghost btn-sm', title: '压缩上下文（/compact）', text: '压缩',
        onClick: async () => {
          try { await sendMessage('/compact'); toast('已压缩上下文', 'ok'); } catch (e) { toast(e.message, 'error'); }
        },
      }),
      h('button', {
        class: 'btn-ghost btn-sm', title: session.archived ? '恢复会话' : '归档会话',
        text: session.archived ? '恢复' : '归档',
        onClick: () => patchSession(session.id, { archived: !session.archived }),
      }),
      h('button', {
        class: 'btn-ghost btn-sm', title: '删除会话', html: icon('trash', 14),
        onClick: () => deleteSession(session.id),
      })));

  const messagesNode = h('div', { class: 'messages', id: 'messages' });
  for (const m of state.messages || []) messagesNode.append(renderMessage(m));
  const stream = getStream(session.id);
  const streamNode = renderStreaming(stream);
  if (streamNode) messagesNode.append(streamNode);
  if (!(state.messages || []).length && !stream) {
    messagesNode.append(h('div', { class: 'empty-state', style: { minHeight: '240px' } },
      h('h2', { text: `开始与「${session.title}」对话` }),
      h('p', { text: '在下方输入任务或问题。可以用 /clear 清空上下文，用 /compact 压缩上下文。' })));
  }

  // 输入区
  const textarea = h('textarea', {
    id: 'composer-input',
    rows: 1,
    placeholder: busy ? '当前轮次进行中，输入的消息会进入排队…' : '输入消息…（Enter 发送，Shift+Enter 换行）',
    value: state.draft || '',
  });
  const autoResize = () => {
    textarea.style.height = 'auto';
    textarea.style.height = `${Math.min(220, Math.max(24, textarea.scrollHeight))}px`;
  };
  textarea.addEventListener('input', () => {
    state.draft = textarea.value;
    autoResize();
    updateSlashMenu();
  });
  textarea.addEventListener('focus', () => { state.focusComposer = true; });
  textarea.addEventListener('blur', () => { state.focusComposer = false; });
  textarea.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      doSend();
    }
  });

  const slashMenu = h('div', { class: 'slash-menu', style: { display: 'none' } });
  const updateSlashMenu = () => {
    const v = (state.draft || '').trim();
    if (!v.startsWith('/') || v.includes(' ')) {
      slashMenu.style.display = 'none';
      return;
    }
    const matches = SLASH_ITEMS.filter((it) => it.cmd.startsWith(v));
    slashMenu.innerHTML = '';
    if (!matches.length) { slashMenu.style.display = 'none'; return; }
    slashMenu.style.display = '';
    for (const it of matches) {
      slashMenu.append(h('button', {
        type: 'button',
        onMouseDown: (e) => { e.preventDefault(); state.draft = it.cmd; textarea.value = it.cmd; slashMenu.style.display = 'none'; doSend(); },
      }, h('b', { text: it.cmd }), h('span', { class: 'muted', text: it.desc })));
    }
  };
  updateSlashMenu();

  const doSend = async () => {
    const text = (state.draft || '').trim();
    if (!text) return;
    textarea.value = '';
    state.draft = '';
    slashMenu.style.display = 'none';
    await sendMessage(text);
  };

  const sendBtn = h('button', {
    class: 'send-btn',
    title: busy ? '发送并加入队列' : '发送',
    html: icon('send', 16),
    disabled: !(state.draft || '').trim(),
    onClick: doSend,
  });
  textarea.addEventListener('input', () => { sendBtn.disabled = !(state.draft || '').trim(); });

  const composer = h('div', { class: 'composer-wrap' },
    h('div', { class: 'composer', style: { position: 'relative' } },
      session.queue > 0 ? h('div', { class: 'queue-bar' },
        h('span', { text: `有 ${session.queue} 条消息在排队等待当前轮次结束` }),
        h('button', { class: 'btn-ghost btn-sm', text: '清空队列', onClick: clearQueue })) : null,
      slashMenu,
      h('div', { class: 'composer-box' }, textarea, sendBtn),
      h('div', { class: 'composer-hint' },
        h('span', { text: 'Enter 发送 · Shift+Enter 换行 · /clear 清空 · /compact 压缩' }),
        h('span', { text: session.cwd || '' }))));

  main.append(h('div', { class: 'chat-view' }, head, messagesNode, composer));
  autoResize();
  highlightIn(messagesNode);

  if (state.autoScroll) {
    state.autoScroll = false;
    requestAnimationFrame(() => { messagesNode.scrollTop = messagesNode.scrollHeight; });
  }
  if (state.focusComposer) {
    requestAnimationFrame(() => {
      const el = document.getElementById('composer-input');
      if (el && document.activeElement !== el) {
        el.focus();
        try { el.setSelectionRange(el.value.length, el.value.length); } catch {}
      }
    });
  }
}

function renderEmpty() {
  return h('div', { class: 'empty-state' },
    h('img', { src: 'assets/icons/logo.svg', alt: '圆桌派' }),
    h('h2', { text: '圆桌派 · Round Table' }),
    h('p', { text: '一个本机优先的个人 AI 团队工作台：统一调度 Claude Code、Codex 与 DeepSeek、通义千问、Gemini、Grok 等模型平台，用岗位专员包与定时任务把想法落成结果。' }),
    h('div', { class: 'quick-grid' },
      h('button', { class: 'quick-card', onClick: () => openNewSessionModal() },
        h('b', { text: '＋ 新建会话' }), h('span', { text: '选择项目目录、引擎与模型，开始协作' })),
      h('button', { class: 'quick-card', onClick: () => openSettings('providers') },
        h('b', { text: '⚙ 配置模型平台' }), h('span', { text: 'DeepSeek / 通义千问 / Kimi / Gemini / Grok 等' })),
      h('button', { class: 'quick-card', onClick: () => openSettings('packs') },
        h('b', { text: '🧩 装配岗位专员包' }), h('span', { text: '研发 / 产品 / 测试 / 运营 / 通用 5 套角色' })),
      h('button', { class: 'quick-card', onClick: () => setView('missions') },
        h('b', { text: '📋 Mission 任务台' }), h('span', { text: '跟踪专题任务进度与纪要' }))));
}

