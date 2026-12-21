// md.js —— Markdown 渲染与代码高亮（基于 vendor 的 marked / DOMPurify / highlight.js）。

import { escapeHtml } from './util.js';

export function renderMarkdown(text) {
  const src = String(text ?? '');
  if (typeof window !== 'undefined' && window.marked && window.DOMPurify) {
    try {
      const html = window.marked.parse(src, { gfm: true, breaks: true });
      return window.DOMPurify.sanitize(html, { USE_PROFILES: { html: true } });
    } catch {
      // 回退到转义文本
    }
  }
  return `<p>${escapeHtml(src).replaceAll('\n', '<br>')}</p>`;
}

export function highlightIn(root) {
  if (!root || typeof window === 'undefined' || !window.hljs) return;
  for (const block of root.querySelectorAll('pre code')) {
    try { window.hljs.highlightElement(block); } catch {}
  }
}
