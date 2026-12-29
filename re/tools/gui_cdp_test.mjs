// Minimal Chrome DevTools Protocol harness for the local Writer GUI (no npm deps).
// Node 24 provides global fetch + WebSocket.
import fs from 'node:fs';
import path from 'node:path';

const CDP_PORT = process.env.CDP_PORT || '9333';
export async function connect(urlPart = '127.0.0.1:8777') {
  const list = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json();
  const page = list.find((t) => t.type === 'page' && t.url.includes(urlPart));
  if (!page) throw new Error('page target not found');
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let nextId = 1;
  const pending = new Map();
  const events = [];
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id) {
      const p = pending.get(msg.id);
      if (p) { pending.delete(msg.id); msg.error ? p.reject(new Error(JSON.stringify(msg.error))) : p.resolve(msg.result); }
    } else events.push(msg);
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  await send('Runtime.enable');
  await send('Log.enable');
  await send('Page.enable');
  const evaluate = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (r.exceptionDetails) {
      throw new Error('JS exception: ' + (r.exceptionDetails.exception?.description || r.exceptionDetails.text) + '\n' + JSON.stringify(r.exceptionDetails.exception?.preview || {}));
    }
    return r.result.value;
  };
  const waitFor = async (expression, timeoutMs = 8000) => {
    const start = Date.now();
    while (Date.now() - start < timeoutMs) {
      try { if (await evaluate(expression)) return true; } catch (_) {}
      await new Promise((r) => setTimeout(r, 80));
    }
    throw new Error('timeout waiting for: ' + expression);
  };
  const screenshot = async (file) => {
    const r = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    fs.writeFileSync(file, Buffer.from(r.data, 'base64'));
  };
  const click = async (selector) => evaluate(`(()=>{const el=document.querySelector(${JSON.stringify(selector)}); if(!el) throw new Error('missing ${selector.replace(/'/g, '')}'); el.click(); return true;})()`);
  const typeText = async (text) => send('Input.insertText', { text });
  const pressKey = async (key, code = key, modifiers = 0, text = undefined) => send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', key, code, modifiers, ...(text ? { text } : {}) });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  return { ws, send, events, evaluate, waitFor, screenshot, click, typeText, pressKey, sleep };
}

export const ROOT = process.cwd();
export const abs = (p) => path.resolve(ROOT, p);

if (process.argv[1] && process.argv[1].endsWith('gui_cdp_test.mjs')) {
  const c = await connect();
  try {
    await c.waitFor('window.__wps && window.__wps.state.initialized === true');
    const summary = await c.evaluate(`(()=>{const w=window.__wps, ed=w.dom.editor; return {
      filename:w.state.filename, dirty:w.state.dirty, docTitle:document.title,
      topChildren:Array.from(ed.children).map(e=>e.tagName+'.'+e.className.split(' ').join('.')),
      paragraphs:ed.querySelectorAll('.doc-para').length, tables:ed.querySelectorAll('table.doc-table').length,
      headings:ed.querySelectorAll('.doc-para[data-outline-level]').length,
      navItems:document.querySelectorAll('.nav-outline-item').length, styleCards:document.querySelectorAll('.style-card').length,
      statusWords:document.querySelector('#statusWords')?.textContent, statusPage:document.querySelector('#statusPage')?.textContent,
      ribbonH:document.querySelector('#ribbon').getBoundingClientRect().height,
      paper:document.querySelector('#paper').getBoundingClientRect().toJSON(),
      headerText:w.dom.pageHeader.textContent, footerText:w.dom.pageFooter.textContent,
      modelStats:w.computeDocStats(w.buildModelFromDom())
    };})()`);
    console.log(JSON.stringify(summary, null, 2));
    const ex = c.events.filter((e) => e.method === 'Runtime.exceptionThrown' || (e.method === 'Log.entryAdded' && ['error', 'warning'].includes(e.params.entry.level)));
    console.log('console/error events:', ex.length);
    for (const e of ex) console.log(JSON.stringify(e.params).slice(0, 500));
    // Trigger real save button and wait for completion.
    await c.click('[data-cmd="save"]');
    await c.waitFor('window.__wps.state.dirty === false && window.__wps.state.doc !== null');
    await c.sleep(700);
    console.log('saved file exists:', fs.existsSync(abs('saved/rust_features.docx')), fs.existsSync(abs('saved/rust_features.docx')) ? fs.statSync(abs('saved/rust_features.docx')).size : 0);
    console.log('saveState:', await c.evaluate(`document.querySelector('#saveState').textContent`));
  } finally { c.ws.close(); }
}
