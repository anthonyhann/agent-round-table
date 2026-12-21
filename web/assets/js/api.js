// api.js —— 带 CSRF 令牌的 fetch 封装。

let csrfToken = '';

export function setCsrf(token) { csrfToken = token || ''; }
export function getCsrf() { return csrfToken; }

export class ApiError extends Error {
  constructor(message, status = 0, code = 'error', extra = {}) {
    super(message);
    this.status = status;
    this.code = code;
    Object.assign(this, extra);
  }
}

export async function bootstrapSession() {
  const res = await fetch('api/session', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: '{}',
    credentials: 'same-origin',
    cache: 'no-store',
  });
  let body = null;
  try { body = await res.json(); } catch {}
  if (!res.ok) {
    const err = (body && body.error) || {};
    throw new ApiError(err.message || `无法建立本机会话（HTTP ${res.status}）`, res.status, err.code);
  }
  setCsrf(body.csrf);
  return body;
}

async function rawRequest(method, path, body, opts = {}) {
  const headers = { ...(opts.headers || {}) };
  if (csrfToken) headers['X-Agent-Round-Table-CSRF'] = csrfToken;
  const init = { method, headers, credentials: 'same-origin', signal: opts.signal, cache: 'no-store' };
  if (body !== undefined && body !== null && method !== 'GET' && method !== 'HEAD') {
    headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  let res;
  try {
    res = await fetch(path, init);
  } catch (e) {
    if (e && e.name === 'AbortError') throw e;
    throw new ApiError('网络连接失败，请确认圆桌派服务仍在运行', 0, 'network');
  }
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = null; }
  if (!res.ok) {
    const err = (data && data.error) || {};
    throw new ApiError(err.message || `请求失败（HTTP ${res.status}）`, res.status, err.code || 'error', err);
  }
  return data;
}

export async function api(method, path, body, opts = {}) {
  try {
    return await rawRequest(method, path, body, opts);
  } catch (e) {
    if (e instanceof ApiError && e.status === 401 && !opts._retried) {
      await bootstrapSession();
      return rawRequest(method, path, body, { ...opts, _retried: true });
    }
    throw e;
  }
}

/** 带自定义头的 SSE 流读取（EventSource 无法携带 CSRF 头）。 */
export async function connectEventStream(onEvent, signal) {
  const res = await fetch('api/events', {
    headers: csrfToken ? { 'X-Agent-Round-Table-CSRF': csrfToken } : {},
    credentials: 'same-origin',
    cache: 'no-store',
    signal,
  });
  if (!res.ok || !res.body) throw new ApiError(`事件流连接失败（HTTP ${res.status}）`, res.status);
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    let idx;
    while ((idx = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, idx).replace(/\r$/, '');
      buffer = buffer.slice(idx + 1);
      if (!line.startsWith('data:')) continue;
      const data = line.slice(5).trim();
      if (!data) continue;
      try { onEvent(JSON.parse(data)); } catch {}
    }
  }
}
