// views/topbar.js —— 顶栏：品牌、主导航、连接与就绪状态、主题与设置。

import { h, icon, setTheme } from '../util.js';
import { state, setView, scheduleRender } from '../store.js';
import { openSettings } from './settings.js';

const NAV = [
  { id: 'chat', label: '对话', icon: 'chat' },
  { id: 'missions', label: '任务台', icon: 'mission' },
  { id: 'inbox', label: '收件箱', icon: 'inbox' },
  { id: 'playbooks', label: '蓝图', icon: 'book' },
];

const THEMES = ['dark', 'light', 'midnight'];
const THEME_LABEL = { dark: '深色', light: '浅色', midnight: '午夜' };

export function renderTopbar() {
  const root = document.getElementById('topbar');
  root.innerHTML = '';
  const brand = state.brand || { zh: '圆桌派', name: 'Round Table' };
  const currentTheme = document.documentElement.dataset.theme || 'dark';

  const nav = h('nav', { class: 'nav' },
    NAV.map((item) => h('button', {
      class: state.view === item.id ? 'active' : '',
      title: item.label,
      onClick: () => setView(item.id),
    },
    h('span', { html: icon(item.icon, 15) }),
    h('span', { class: 'label', text: item.label }),
    item.id === 'inbox' && state.unread > 0 ? h('span', { class: 'badge', text: state.unread > 99 ? '99+' : String(state.unread) }) : null)));

  const engineCount = (state.readiness && state.readiness.engines || []).filter((e) => e.available).length;
  const providerCount = (state.readiness && state.readiness.providers || []).filter((p) => p.ready).length;
  const readyChip = h('button', {
    class: 'chip',
    title: '查看环境与模型平台配置',
    onClick: () => openSettings('general'),
  },
  h('span', { class: `dot ${state.eventConnected ? 'ok' : 'warn'}` }),
  state.eventConnected ? '已连接' : '重连中',
  h('span', { class: 'label', text: `· 引擎 ${engineCount} · 平台 ${providerCount}` }));

  const themeBtn = h('button', {
    class: 'icon-btn',
    title: `切换主题（当前：${THEME_LABEL[currentTheme] || currentTheme}）`,
    html: icon('theme'),
    onClick: () => {
      const next = THEMES[(THEMES.indexOf(currentTheme) + 1) % THEMES.length];
      setTheme(next);
      if (state.settings) state.settings.theme = next;
      scheduleRender();
    },
  });
  const settingsBtn = h('button', {
    class: 'icon-btn',
    title: '设置',
    html: icon('settings'),
    onClick: () => openSettings(),
  });

  root.append(
    h('div', { class: 'brand' },
      h('img', { src: 'assets/icons/logo.svg', alt: brand.zh }),
      h('span', { class: 'zh', text: brand.zh }),
      h('span', { class: 'en', text: `· ${brand.name}` })),
    nav,
    h('div', { class: 'spacer' }),
    readyChip,
    themeBtn,
    settingsBtn,
  );
}
