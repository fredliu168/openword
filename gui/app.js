/* =========================================================================
   WPS Writer · Rust Edition — client controller
   The browser side is a faithful editing shell; documents are serialized to
   the Rust model and written/read by wps-word-rs over the local HTTP API.
   ========================================================================= */
(() => {
  'use strict';

  // ------------------------------- helpers ------------------------------
  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const escapeHtml = (s) => String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const escAttr = escapeHtml;
  const ZWSP = '\u200B';
  const LIST_KINDS = ['bullet', 'decimal', 'lowerletter', 'upperletter', 'lowerroman', 'upperroman', 'chinesecounting'];
  const normalizeListKind = (s) => {
    const k = String(s || 'bullet').toLowerCase();
    return LIST_KINDS.includes(k) ? k : 'bullet';
  };
  const GENERIC_FONTS = ['serif', 'sans-serif', 'monospace', 'cursive', 'fantasy', 'system-ui', 'ui-sans-serif', 'ui-serif'];

  const dom = {};
  const state = {
    doc: null,
    filename: '未命名文档.docx',
    dirty: false,
    zoom: 100,
    activeTab: 'home',
    history: [],
    historyIndex: -1,
    historyTimer: null,
    savedRange: null,
    lastEditor: null,
    painter: null,
    palette: null,
    readOnly: false,
    spellcheck: true,
    navTab: 'outline',
    navVisible: true,
    rulerVisible: true,
    findQuery: '',
    findMatches: [],
    findCurrent: -1,
    findTimer: null,
    tablePopCount: 3,
    lastFontSizePt: null,
    initialized: false,
    trackChanges: false,
    revCounter: 5000,
  };

  function cacheDom() {
    dom.editor = $('#editor');
    dom.pageHeader = $('#pageHeader');
    dom.pageFooter = $('#pageFooter');
    dom.page = $('#paper');
    dom.watermarkLayer = $('#watermarkLayer');
    dom.workspace = $('#workspace');
    dom.canvasScroll = $('#canvasScroll');
    dom.paperStage = $('#paperStage');
    dom.ribbon = $('#ribbon');
    dom.navPane = $('#navPane');
    dom.navBody = $('#navBody');
    dom.modalRoot = $('#modalRoot');
    dom.modalCard = $('#modalCard');
    dom.fileInput = $('#fileInput');
    dom.findPanel = $('#findPanel');
    dom.miniToolbar = $('#miniToolbar');
    dom.palettePop = $('#palettePop');
    dom.tablePop = $('#tablePop');
    dom.toastRoot = $('#toastRoot');
    dom.loadingVeil = $('#loadingVeil');
  }

  // ------------------------------ toast/modal ---------------------------
  function toast(message, type = 'info', ms = 2800) {
    if (!dom.toastRoot) return;
    const el = document.createElement('div');
    el.className = 'toast ' + type;
    el.textContent = message;
    dom.toastRoot.appendChild(el);
    setTimeout(() => {
      el.classList.add('out');
      setTimeout(() => el.remove(), 220);
    }, ms);
  }

  function openModal({ title, subtitle = '', body = '', footer = '', wide = false, onMount = null }) {
    dom.modalCard.className = 'modal-card' + (wide ? ' wide' : '');
    dom.modalCard.innerHTML = `
      <div class="modal-head">
        <div><h2>${escapeHtml(title)}</h2>${subtitle ? `<p>${escapeHtml(subtitle)}</p>` : ''}</div>
        <button class="icon-btn tiny" data-close-modal title="关闭"><svg><use href="#i-close"/></svg></button>
      </div>
      <div class="modal-body">${body}</div>
      ${footer ? `<div class="modal-foot">${footer}</div>` : ''}`;
    dom.modalRoot.hidden = false;
    if (onMount) onMount(dom.modalCard);
  }
  function closeModal() {
    dom.modalRoot.hidden = true;
    dom.modalCard.innerHTML = '';
  }
  function confirmModal(title, message, okText, onOk, danger = false) {
    openModal({
      title,
      body: `<div style="font-size:12.5px;line-height:1.75;color:#45566f">${escapeHtml(message)}</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn ${danger ? 'danger' : 'primary'}" id="modalOkBtn">${escapeHtml(okText)}</button>`,
      onMount(card) {
        $('#modalOkBtn', card).addEventListener('click', async () => {
          closeModal();
          await onOk();
        });
      },
    });
  }

  // --------------------------- colour utilities -------------------------
  function normHex(v) {
    let h = String(v || '000000').trim().replace(/^#/, '');
    if (h.length === 3) h = h.split('').map((c) => c + c).join('');
    if (/^[0-9a-fA-F]{6}$/.test(h)) return h.toUpperCase();
    return '000000';
  }
  function parseCssColor(str) {
    if (!str) return null;
    const s = String(str).trim();
    if (s === 'transparent') return null;
    let m = s.match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+%?))?\s*\)$/i);
    if (m) {
      let a = 1;
      if (m[4] !== undefined) a = m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
      if (a <= 0.02) return null;
      const hex = [m[1], m[2], m[3]].map((x) => clamp(Math.round(parseFloat(x)), 0, 255).toString(16).padStart(2, '0')).join('').toUpperCase();
      return { hex, a };
    }
    if (s.startsWith('#')) return { hex: normHex(s), a: 1 };
    return null;
  }
  function parseColorToModel(str, fallback = '000000') {
    const p = parseCssColor(str);
    return p ? p.hex : fallback;
  }
  function cssFont(name) {
    return String(name || '').replace(/['"\\<>;{}\n\r]/g, '');
  }

  // ------------------------- document/style resolve ---------------------
  const DEFAULT_PARA_KEYS = ['alignment', 'indent_left', 'indent_right', 'first_line', 'spacing_before', 'spacing_after', 'line', 'line_rule', 'outline_level', 'keep_next', 'page_break_before', 'widow_control', 'shading', 'numbering'];
  function styleChain(styleId) {
    const sheet = state.doc?.styles;
    if (!sheet || !styleId) return [];
    const out = [];
    let cur = styleId;
    for (let i = 0; i < 32 && cur; i++) {
      const s = sheet.styles.find((x) => x.id === cur);
      if (!s || out.some((x) => x.id === s.id)) break;
      out.push(s);
      cur = s.based_on || null;
    }
    return out.reverse();
  }
  function mergeRunPartial(f, p) {
    if (!p) return f;
    for (const k of ['bold', 'italic', 'underline', 'strike', 'font_ascii', 'font_hansi', 'font_east_asia', 'size_half_points', 'color', 'vert_align', 'all_caps', 'small_caps']) {
      if (p[k] !== undefined && p[k] !== null) f[k] = p[k];
    }
    if (p.highlight !== undefined && p.highlight !== null) f.highlight = (p.highlight === 'none' || p.highlight === '') ? null : p.highlight;
    return f;
  }
  function mergeParaPartial(f, p) {
    if (!p) return f;
    for (const k of ['alignment', 'indent_left', 'indent_right', 'first_line', 'spacing_before', 'spacing_after', 'line', 'line_rule', 'outline_level', 'keep_next', 'page_break_before', 'widow_control', 'shading', 'numbering']) {
      if (k === 'numbering') {
        if (Object.prototype.hasOwnProperty.call(p, 'numbering')) f.numbering = p.numbering ? clone(p.numbering) : null;
      } else if (p[k] !== undefined && p[k] !== null) {
        f[k] = p[k];
      }
    }
    return f;
  }
  function resolveRunBase(styleId) {
    const f = clone(state.doc.default_run);
    if (styleId) {
      const chain = styleChain(styleId);
      for (const s of chain) mergeRunPartial(f, s.run);
    }
    return f;
  }
  function resolveParaFormat(styleId, direct = null) {
    const f = clone(state.doc.default_para);
    if (styleId) {
      for (const s of styleChain(styleId)) mergeParaPartial(f, s.para);
    }
    if (direct) mergeParaPartial(f, direct);
    return f;
  }
  function styleLabel(style) {
    const idMap = { Normal: '正文', Title: '标题', Subtitle: '副标题', Heading1: '标题 1', Heading2: '标题 2', Heading3: '标题 3', Heading4: '标题 4', Heading5: '标题 5', Heading6: '标题 6', Quote: '引用' };
    if (idMap[style.id]) return idMap[style.id];
    const n = String(style.name || '').trim().toLowerCase();
    if (n === 'normal') return '正文';
    if (n === 'title') return '标题';
    if (n === 'subtitle') return '副标题';
    if (n === 'quote') return '引用';
    const m = n.match(/^heading\s*([1-6])$/);
    if (m) return '标题 ' + m[1];
    return style.name || style.id;
  }
  function findParaStyle(id) {
    return state.doc?.styles?.styles?.find((s) => s.kind === 'paragraph' && s.id === id) || null;
  }
  function navLevelFor(p) {
    if (!p) return null;
    if (p.dataset.outlineLevel !== undefined && p.dataset.outlineLevel !== '') {
      const n = parseInt(p.dataset.outlineLevel, 10);
      return Number.isFinite(n) && n <= 5 ? n : null;
    }
    const sid = p.dataset.styleId || '';
    if (sid === 'Title') return 0;
    const m = sid.match(/^Heading([1-6])$/i);
    if (m) return Math.min(5, parseInt(m[1], 10) - 1);
    return null;
  }

  // ----------------------------- CSS builders ---------------------------
  function runCssForBlock(f) {
    const decl = [
      `font-family:'${cssFont(f.font_ascii)}','${cssFont(f.font_east_asia)}',sans-serif`,
      `font-size:${f.size_half_points / 2}pt`,
      `font-weight:${f.bold ? 700 : 400}`,
      `font-style:${f.italic ? 'italic' : 'normal'}`,
    ];
    const c = normHex(f.color);
    if (c !== '000000') decl.push(`color:#${c}`);
    if (f.highlight) decl.push(`background-color:#${normHex(f.highlight)}`);
    if (f.vert_align === 'superscript') decl.push('vertical-align:super');
    if (f.vert_align === 'subscript') decl.push('vertical-align:sub');
    if (f.all_caps) decl.push('text-transform:uppercase');
    if (f.small_caps) decl.push('font-variant-caps:small-caps');
    return decl.join(';');
  }
  function decoOf(f) {
    const d = [];
    if (f.underline) d.push('underline');
    if (f.strike) d.push('line-through');
    return d.length ? d.join(' ') : 'none';
  }
  function runCssOverride(f, b) {
    const decl = [];
    if (f.font_ascii !== b.font_ascii || f.font_hansi !== b.font_hansi || f.font_east_asia !== b.font_east_asia) {
      decl.push(`font-family:'${cssFont(f.font_ascii)}','${cssFont(f.font_east_asia)}',sans-serif`);
    }
    if (f.size_half_points !== b.size_half_points) decl.push(`font-size:${f.size_half_points / 2}pt`);
    if (f.bold !== b.bold) decl.push(`font-weight:${f.bold ? 700 : 400}`);
    if (f.italic !== b.italic) decl.push(`font-style:${f.italic ? 'italic' : 'normal'}`);
    if (f.underline || f.strike || b.underline || b.strike) decl.push(`text-decoration:${decoOf(f)}`);
    if (normHex(f.color) !== normHex(b.color)) decl.push(`color:#${normHex(f.color)}`);
    const fh = f.highlight ? normHex(f.highlight) : null;
    const bh = b.highlight ? normHex(b.highlight) : null;
    if (fh !== bh) decl.push(`background-color:${fh ? '#' + fh : 'transparent'}`);
    if (f.vert_align !== b.vert_align) decl.push(`vertical-align:${f.vert_align === 'superscript' ? 'super' : f.vert_align === 'subscript' ? 'sub' : 'baseline'}`);
    if (!!f.all_caps !== !!b.all_caps) decl.push(`text-transform:${f.all_caps ? 'uppercase' : 'none'}`);
    if (!!f.small_caps !== !!b.small_caps) decl.push(`font-variant-caps:${f.small_caps ? 'small-caps' : 'normal'}`);
    return decl.join(';');
  }
  function paraCss(f) {
    const decl = [];
    decl.push(`margin:${f.spacing_before / 20}pt ${f.indent_right / 20}pt ${f.spacing_after / 20}pt ${f.indent_left / 20}pt`);
    decl.push('padding:0');
    decl.push(`text-align:${f.alignment || 'left'}`);
    decl.push(`text-indent:${(f.first_line || 0) / 20}pt`);
    if (f.line !== null && f.line !== undefined) {
      const rule = f.line_rule || 'auto';
      if (rule === 'auto') decl.push(`line-height:${(f.line / 240).toFixed(3).replace(/0+$/, '').replace(/\.$/, '')}`);
      else decl.push(`line-height:${f.line / 20}pt`);
    }
    if (f.shading) decl.push(`background-color:#${normHex(f.shading)}`);
    if (f.page_break_before) decl.push('break-before:page');
    return decl.join(';');
  }
  function safeHref(url) {
    if (!url) return null;
    const t = String(url).trim();
    if (!t) return null;
    if (t.startsWith('#')) return t;
    const m = t.match(/^([a-zA-Z][a-zA-Z0-9+.-]*):/);
    if (m) return ['http', 'https', 'mailto', 'tel', 'ftp', 'ftps'].includes(m[1].toLowerCase()) ? t : null;
    return t;
  }

  // ----------------------------- render DOM -----------------------------
  function bytesToBase64(u8) {
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < u8.length; i += chunk) binary += String.fromCharCode.apply(null, u8.subarray(i, i + chunk));
    return btoa(binary);
  }
  function mediaDataUrl(asset) {
    if (!asset) return '';
    let b64;
    if (typeof asset.data === 'string') b64 = asset.data;
    else b64 = bytesToBase64(Uint8Array.from(asset.data || []));
    const ct = asset.content_type || 'image/png';
    return `data:${ct};base64,${b64}`;
  }
  function findMedia(id) {
    return (state.doc?.media || []).find((m) => m.id === id) || null;
  }
  function mediaBytes(asset) {
    if (!asset) return [];
    if (typeof asset.data === 'string') {
      try { return Array.from(Uint8Array.from(atob(asset.data), (c) => c.charCodeAt(0))); } catch (_) { return []; }
    }
    return Array.from(asset.data || []);
  }
  function renderImage(im) {
    const asset = findMedia(im.media_id);
    if (!asset) return `<span class="doc-image-missing" contenteditable="false" style="color:#94a3b8">[图片缺失：${escapeHtml(im.name || im.media_id)}]</span>`;
    const w = im.width_emu ? `width:${(im.width_emu / 9525).toFixed(2)}px;` : '';
    const h = im.height_emu ? `height:${(im.height_emu / 9525).toFixed(2)}px;` : '';
    const alt = im.alt || im.name || '';
    return `<img class="doc-inline-image" contenteditable="false" draggable="false" src="${mediaDataUrl(asset)}" alt="${escAttr(alt)}" title="${escAttr(alt)}" data-media-id="${escAttr(im.media_id)}" data-name="${escAttr(im.name || '')}" data-alt="${escAttr(im.alt || '')}" data-width-emu="${im.width_emu || 0}" data-height-emu="${im.height_emu || 0}" style="${w}${h}">`;
  }
  function renderOle(ole) {
    const payload = escAttr(JSON.stringify(ole));
    let preview = '';
    if (ole.preview_media_id) {
      const asset = findMedia(ole.preview_media_id);
      if (asset) preview = `<img src="${mediaDataUrl(asset)}" alt="" style="height:30px;width:auto;max-width:80px;border-radius:4px;box-shadow:0 1px 3px rgba(15,42,86,.18)">`;
    }
    return `<span class="doc-ole-object" contenteditable="false" draggable="false" data-ole="${payload}" title="点击查看 OLE 对象信息">${preview}<span class="ole-badge">OLE</span><span>${escapeHtml(ole.name || ole.prog_id || '嵌入对象')}</span><small>${escapeHtml(ole.prog_id || 'Package')} · ${(ole.data || []).length} B</small></span>`;
  }

  // Small dependency-free SVG renderer used inside the WYSIWYG canvas.
  function chartSvgJs(ch) {
    const W = clamp(Math.round((ch.width_emu || 5029200) / 9525), 320, 860);
    const H = clamp(Math.round((ch.height_emu || 3048000) / 9525), 200, 560);
    const colors = ['#1769F2', '#FF6B3D', '#10B981', '#8B5CF6', '#F59E0B', '#EC4899', '#0EA5E9', '#64748B'];
    const title = escapeHtml(ch.title || '图表');
    const cats = (ch.categories && ch.categories.length) ? ch.categories.slice() : Array.from({ length: Math.max(0, ...(ch.series || []).map((s) => (s.values || []).length)) }, (_, i) => String(i + 1));
    const series = ch.series || [];
    const allVals = series.flatMap((s) => s.values || []).filter((v) => Number.isFinite(v));
    let vmin = allVals.length ? Math.min(0, ...allVals) : 0, vmax = allVals.length ? Math.max(0, ...allVals) : 1;
    if (Math.abs(vmax - vmin) < 1e-9) vmax = vmin + 1;
    const top = 46, left = 54, right = 20;
    const legendH = (series.length > 1 || ch.kind === 'pie') ? 26 : 8;
    const bottom = 34 + legendH;
    const pw = W - left - right, ph = H - top - bottom;
    const esc = (s) => escapeHtml(s);
    let s = `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(ch.title || '图表')}">`;
    s += `<rect x="0.5" y="0.5" width="${W - 1}" height="${H - 1}" rx="8" fill="#ffffff" stroke="#d7e2f0"/><text x="${W / 2}" y="25" text-anchor="middle" font-family="Segoe UI, Microsoft YaHei, sans-serif" font-size="15" font-weight="600" fill="#1b3358">${title}</text>`;
    if (ch.kind === 'pie') {
      const r = Math.max(20, Math.min(ph, pw) / 2 - 12);
      const cx = W / 2, cy = top + ph / 2;
      const vals = (series[0]?.values || []);
      const total = vals.filter((v) => v > 0).reduce((a, b) => a + b, 0);
      if (total > 0) {
        let a0 = -Math.PI / 2;
        vals.forEach((v, i) => {
          if (!(v > 0)) return;
          const a1 = a0 + v / total * Math.PI * 2;
          const large = a1 - a0 > Math.PI ? 1 : 0;
          const x0 = cx + r * Math.cos(a0), y0 = cy + r * Math.sin(a0), x1 = cx + r * Math.cos(a1), y1 = cy + r * Math.sin(a1);
          s += `<path d="M ${cx.toFixed(2)} ${cy.toFixed(2)} L ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r.toFixed(2)} ${r.toFixed(2)} 0 ${large} 1 ${x1.toFixed(2)} ${y1.toFixed(2)} Z" fill="${colors[i % colors.length]}" stroke="#fff" stroke-width="1.5"/>`;
          if (v / total > 0.05) {
            const am = (a0 + a1) / 2;
            s += `<text x="${(cx + r * 0.68 * Math.cos(am)).toFixed(1)}" y="${(cy + r * 0.68 * Math.sin(am) + 4).toFixed(1)}" text-anchor="middle" font-size="11" fill="#fff" font-family="Segoe UI, sans-serif">${Math.round(v / total * 100)}%</text>`;
          }
          a0 = a1;
        });
      }
      let lx = 14; const ly = H - 12;
      cats.slice(0, vals.length).forEach((c, i) => {
        s += `<rect x="${lx}" y="${ly - 8}" width="9" height="9" rx="2" fill="${colors[i % colors.length]}"/><text x="${lx + 13}" y="${ly}" font-size="10" fill="#475569" font-family="Segoe UI, Microsoft YaHei, sans-serif">${esc(c)}</text>`;
        lx += 30 + String(c).length * 9.5;
      });
    } else {
      for (let i = 0; i <= 4; i++) {
        const y = top + ph * i / 4;
        const val = vmax - (vmax - vmin) * i / 4;
        s += `<line x1="${left}" y1="${y.toFixed(1)}" x2="${W - right}" y2="${y.toFixed(1)}" stroke="${i === 4 ? '#94a3b8' : '#e7edf5'}" stroke-width="1"/><text x="${left - 6}" y="${(y + 3).toFixed(1)}" text-anchor="end" font-size="10" fill="#64748b" font-family="Segoe UI, sans-serif">${Number(val.toFixed(3))}</text>`;
      }
      const yOf = (v) => top + ph - (v - vmin) / (vmax - vmin) * ph;
      const ncat = Math.max(1, cats.length), slot = pw / ncat;
      if (ch.kind === 'column' || ch.kind === 'bar') {
        const ns = Math.max(1, series.length), gw = slot * 0.68, bw = Math.max(2, gw / ns);
        series.forEach((ser, si) => (ser.values || []).forEach((v, ci) => {
          if (!Number.isFinite(v)) return;
          const x = left + ci * slot + (slot - gw) / 2 + si * bw;
          const yv = yOf(v), y0 = Math.min(yv, yOf(0)), hh = Math.max(1, Math.abs(yv - yOf(0)));
          s += `<rect x="${x.toFixed(1)}" y="${y0.toFixed(1)}" width="${Math.max(1, bw - 1).toFixed(1)}" height="${hh.toFixed(1)}" rx="2" fill="${colors[si % colors.length]}"/>`;
        }));
      } else {
        series.forEach((ser, si) => {
          const col = colors[si % colors.length];
          const pts = [];
          (ser.values || []).forEach((v, ci) => { if (Number.isFinite(v)) pts.push([left + (ci + 0.5) * slot, yOf(v)]); });
          if (ch.kind === 'area' && pts.length) {
            const firstX = left + 0.5 * slot, lastX = left + ((ser.values || []).length - 0.5) * slot;
            s += `<polygon points="${firstX.toFixed(1)},${yOf(0).toFixed(1)} ${pts.map((p) => p.map((x) => x.toFixed(1)).join(',')).join(' ')} ${lastX.toFixed(1)},${yOf(0).toFixed(1)}" fill="${col}" fill-opacity="0.18"/>`;
          }
          if (pts.length) s += `<polyline points="${pts.map((p) => p.map((x) => x.toFixed(1)).join(',')).join(' ')}" fill="none" stroke="${col}" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round"/>`;
          if (ch.kind === 'line' || ch.kind === 'scatter') pts.forEach((p) => { s += `<circle cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="3" fill="#fff" stroke="${col}" stroke-width="2"/>`; });
        });
      }
      cats.forEach((c, ci) => { s += `<text x="${(left + (ci + 0.5) * slot).toFixed(1)}" y="${(top + ph + 17).toFixed(1)}" text-anchor="middle" font-size="10.5" fill="#475569" font-family="Segoe UI, Microsoft YaHei, sans-serif">${esc(c)}</text>`; });
      if (series.length > 1 || (series[0] && series[0].name)) {
        let lx = left + 4; const ly = H - 11;
        series.forEach((ser, si) => {
          const label = ser.name || ('系列 ' + (si + 1));
          s += `<rect x="${lx}" y="${ly - 8}" width="9" height="9" rx="2" fill="${colors[si % colors.length]}"/><text x="${lx + 13}" y="${ly}" font-size="10.5" fill="#475569" font-family="Segoe UI, Microsoft YaHei, sans-serif">${esc(label)}</text>`;
          lx += 34 + String(label).length * 9.5;
        });
      }
    }
    s += '</svg>';
    return s;
  }
  function renderChart(ch) {
    return `<span class="doc-chart-inline" contenteditable="false" draggable="false" data-chart="${escAttr(JSON.stringify(ch))}" title="单击编辑图表数据">${chartSvgJs(ch)}</span>`;
  }
  function renderChange(ch, baseFmt) {
    const inner = (ch.runs || []).map((r) => renderRun(r, baseFmt)).join('');
    const info = ch.info || {};
    const tag = ch.kind === 'deletion' ? 'del' : 'ins';
    const cls = ch.kind === 'deletion' ? 'track-change track-delete' : 'track-change track-insert';
    return `<${tag} class="${cls}" data-rev-id="${escAttr(info.id || '')}" data-rev-author="${escAttr(info.author || '')}" data-rev-date="${escAttr(info.date || '')}" data-rev-kind="${escAttr(ch.kind || 'insertion')}" title="${escAttr((ch.kind === 'deletion' ? '删除' : '插入') + ' · ' + (info.author || '未知作者'))}">${inner}</${tag}>`;
  }
  function renderInline(i, baseFmt) {
    switch (i.type) {
      case 'run': return renderRun(i, baseFmt);
      case 'hyperlink': return renderHyperlink(i, baseFmt);
      case 'image': return renderImage(i);
      case 'chart': return renderChart(i);
      case 'ole': return renderOle(i);
      case 'footnote_reference': {
        const note = (state.doc.footnotes || []).find((n) => n.id === i.id);
        const txt = note ? note.blocks.map((b) => b.text || '').join(' ') : '';
        return `<sup class="footnote-ref" contenteditable="false" data-footnote-id="${i.id}" title="${escAttr('脚注 ' + i.id + (txt ? '：' + txt.slice(0, 80) : ''))}">[${i.id}]</sup>`;
      }
      case 'endnote_reference': {
        const note = (state.doc.endnotes || []).find((n) => n.id === i.id);
        const txt = note ? note.blocks.map((b) => b.text || '').join(' ') : '';
        return `<sup class="endnote-ref" contenteditable="false" data-endnote-id="${i.id}" title="${escAttr('尾注 ' + i.id + (txt ? '：' + txt.slice(0, 80) : ''))}">[${i.id}]</sup>`;
      }
      case 'comment_reference': {
        const cm = (state.doc.comments || []).find((c) => c.id === i.id);
        const tip = cm ? `批注 ${cm.id} · ${cm.author || ''}：${cm.blocks.map((b) => b.text || '').join(' ')}` : `批注 ${i.id}`;
        return `<sup class="comment-ref" contenteditable="false" data-comment-id="${i.id}" title="${escAttr(tip)}">[批注${i.id}]</sup>`;
      }
      case 'change': return renderChange(i, baseFmt);
      default: return '';
    }
  }

  function renderRun(r, baseFmt) {
    const css = runCssOverride(r.format, baseFmt);
    const sid = r.style_id ? ` data-run-style="${escAttr(r.style_id)}"` : '';
    return `<span class="run"${css ? ` style="${escAttr(css)}"` : ''}${sid}>${escapeHtml(r.text)}</span>`;
  }
  function renderHyperlink(h, baseFmt) {
    const inner = (h.runs || []).map((r) => renderRun(r, baseFmt)).join('');
    const url = h.url || '';
    const anchor = h.anchor || '';
    const href = url ? safeHref(url) : (anchor ? '#' + anchor : null);
    const attrs = [];
    if (href) attrs.push(`href="${escAttr(href)}"`);
    if (url) attrs.push(`data-url="${escAttr(url)}"`);
    if (anchor) attrs.push(`data-anchor="${escAttr(anchor)}"`);
    if (h.tooltip) attrs.push(`title="${escAttr(h.tooltip)}"`);
    return `<a class="run-link" ${attrs.join(' ')}>${inner}</a>`;
  }
  function headingAttr(p, styleId, counter) {
    let lvl = null;
    if (p.format.outline_level !== null && p.format.outline_level !== undefined && p.format.outline_level <= 5) lvl = p.format.outline_level;
    else if (styleId === 'Title') lvl = 0;
    if (lvl === null) return '';
    return ` id="outline-${counter.n++}"`;
  }
  function renderParagraph(p, counter) {
    const styleId = p.style_id && findParaStyle(p.style_id) ? p.style_id : null;
    const baseFmt = resolveRunBase(styleId);
    const fmt = p.format;
    const css = paraCss(fmt) + ';' + runCssForBlock(baseFmt);
    const attrs = [`class="doc-para${fmt.numbering ? ' list-item' : ''}"`, `style="${escAttr(css)}"`];
    if (p.style_id) attrs.push(`data-style-id="${escAttr(p.style_id)}"`);
    if (fmt.outline_level !== null && fmt.outline_level !== undefined) attrs.push(`data-outline-level="${fmt.outline_level}"`);
    if (fmt.keep_next) attrs.push('data-keep-next="1"');
    if (fmt.page_break_before) attrs.push('data-page-break="1"');
    if (fmt.widow_control === false) attrs.push('data-widow-control="0"');
    if (fmt.shading) attrs.push(`data-shading="${normHex(fmt.shading)}"`);
    if (fmt.line !== null && fmt.line !== undefined) attrs.push(`data-line-rule="${fmt.line_rule || 'auto'}"`);
    if (fmt.numbering) attrs.push(`data-list-kind="${normalizeListKind(fmt.numbering.kind)}" data-list-level="${fmt.numbering.level}"`);
    const idAttr = headingAttr({ format: fmt, style_id: p.style_id }, styleId || p.style_id, counter);
    let inner = '';
    if (fmt.numbering) inner += '<span class="list-marker" contenteditable="false"></span>';
    for (const inl of p.inlines || []) {
      if (inl.type === 'run' || inl.type === 'hyperlink') inner += renderInline(inl, baseFmt);
      else if (['image', 'chart', 'ole', 'footnote_reference', 'endnote_reference', 'comment_reference', 'change'].includes(inl.type)) inner += renderInline(inl, baseFmt);
    }
    if (!inner || inner === '<span class="list-marker" contenteditable="false"></span>') inner += '<br class="placeholder">';
    return `<p ${attrs.join(' ')}${idAttr}>${inner}</p>`;
  }
  function renderTable(t, counter) {
    const rows = t.rows || [];
    const cols = Math.max(1, ...rows.map((r) => (r.cells || []).reduce((n, c) => n + Math.max(1, c.grid_span || 1), 0)));
    const clauses = [];
    if (t.width_twips) clauses.push(`width:${t.width_twips / 20}pt`);
    if (t.alignment === 'center') clauses.push('margin-left:auto;margin-right:auto');
    else if (t.alignment === 'right') clauses.push('margin-left:auto;margin-right:0');
    const attrs = [`class="doc-table${t.borders ? ' bordered' : ''}"`];
    if (t.style_id) attrs.push(`data-style-id="${escAttr(t.style_id)}"`);
    attrs.push(`data-borders="${t.borders ? 1 : 0}"`);
    attrs.push(`data-align="${t.alignment || 'left'}"`);
    if (t.width_twips) attrs.push(`data-width-twips="${t.width_twips}"`);
    if (clauses.length) attrs.push(`style="${escAttr(clauses.join(';'))}"`);
    let html = `<table ${attrs.join(' ')}><tbody>`;
    rows.forEach((row, ri) => {
      html += '<tr>';
      (row.cells || []).forEach((cell, ci) => {
        if (cell.v_merge === 'continue') return;
        const cattr = [];
        const span = Math.max(1, cell.grid_span || 1);
        if (span > 1) cattr.push(`colspan="${span}"`);
        if (cell.v_merge === 'restart') {
          let rs = 1;
          for (let k = ri + 1; k < rows.length; k++) {
            const nc = rows[k].cells?.[ci];
            if (nc && nc.v_merge === 'continue') rs++; else break;
          }
          if (rs > 1) cattr.push(`rowspan="${rs}"`);
        }
        const cstyle = [];
        if (cell.width_twips) cstyle.push(`width:${cell.width_twips / 20}pt`);
        if (cell.shading) cstyle.push(`background-color:#${normHex(cell.shading)}`);
        cstyle.push(`vertical-align:${cell.vertical_align === 'center' ? 'middle' : cell.vertical_align === 'bottom' ? 'bottom' : 'top'}`);
        cattr.push(`style="${escAttr(cstyle.join(';'))}"`);
        if (cell.width_twips) cattr.push(`data-width-twips="${cell.width_twips}"`);
        if (cell.shading) cattr.push(`data-shading="${normHex(cell.shading)}"`);
        if (cell.v_merge === 'restart') cattr.push('data-vmerge="restart"');
        html += `<td ${cattr.join(' ')}>`;
        const inner = renderBlocks(cell.blocks || [], counter);
        html += inner || '<p class="doc-para"><br class="placeholder"></p>';
        html += '</td>';
      });
      html += '</tr>';
    });
    html += '</tbody></table>';
    return html;
  }
  function renderBlocks(blocks, counter) {
    let html = '';
    for (const b of blocks || []) {
      if (b.type === 'paragraph') html += renderParagraph(b, counter);
      else if (b.type === 'table') html += renderTable(b, counter);
    }
    return html;
  }

  // --------------------------- page setup / zoom ------------------------
  function applyPageSetup(page) {
    const rootStyle = document.documentElement.style;
    const px = (tw) => `${(tw / 15).toFixed(2)}px`;
    rootStyle.setProperty('--page-w', px(page.width_twips));
    rootStyle.setProperty('--page-h', px(page.height_twips));
    rootStyle.setProperty('--margin-top', px(page.margin_top));
    rootStyle.setProperty('--margin-right', px(page.margin_right));
    rootStyle.setProperty('--margin-bottom', px(page.margin_bottom));
    rootStyle.setProperty('--margin-left', px(page.margin_left));
    $$('.big-btn[data-orient]').forEach((b) => b.classList.remove('active'));
    const o = page.landscape ? 'landscape' : 'portrait';
    const ob = $(`.big-btn[data-orient="${o}"]`);
    if (ob) ob.classList.add('active');
    applyPageRichLayout(page);
    updateRulerMarkers();
    updatePaperCaption();
  }
  function applyPageRichLayout(page) {
    const ed = dom.editor;
    if (ed) {
      const n = Math.max(1, parseInt(page.columns || 1, 10) || 1);
      ed.style.columnCount = n > 1 ? String(n) : '';
      ed.style.columnGap = n > 1 ? `${(page.column_space_twips || 425) / 20}pt` : '';
      ed.style.columnRule = n > 1 && page.column_separator ? '1px solid #cbd5e1' : '';
    }
    const layer = dom.watermarkLayer;
    if (layer) {
      layer.innerHTML = '';
      const wm = page.watermark;
      if (wm && wm.text && wm.text.trim()) {
        const div = document.createElement('div');
        div.className = 'watermark-text';
        div.textContent = wm.text;
        div.style.color = '#' + normHex(wm.color || 'BFBFBF');
        div.style.opacity = String(wm.opacity ?? 0.45);
        div.style.fontSize = (wm.font_size_pt || 54) + 'pt';
        div.style.transform = `rotate(${wm.diagonal ? -45 : 0}deg)`;
        layer.appendChild(div);
      }
    }
  }
  function updateRulerMarkers() {
    const page = state.doc.page;
    const total = page.width_twips || 11906;
    const leftPct = (page.margin_left / total) * 100;
    const rightPct = 100 - (page.margin_right / total) * 100;
    let firstPct = leftPct;
    try {
      const p = currentParagraph();
      if (p) {
        const ti = parseFloat(getComputedStyle(p).textIndent) || 0;
        firstPct += (ti * 15 / total) * 100;
      }
    } catch (_) {}
    const l = $('#rhLeft'), f = $('#rhFirst'), r = $('#rhRight');
    if (l) l.style.left = leftPct + '%';
    if (f) f.style.left = firstPct + '%';
    if (r) r.style.left = rightPct + '%';
  }
  function paperName(page) {
    const w = Math.min(page.width_twips, page.height_twips), h = Math.max(page.width_twips, page.height_twips);
    if (Math.abs(w - 11906) < 30 && Math.abs(h - 16838) < 40) return 'A4';
    if (Math.abs(w - 16838) < 60 && Math.abs(h - 23811) < 80) return 'A3';
    if (Math.abs(w - 8391) < 30 && Math.abs(h - 11906) < 40) return 'A5';
    if (Math.abs(w - 9978) < 30 && Math.abs(h - 14175) < 40) return 'B5';
    if (Math.abs(w - 12240) < 30 && Math.abs(h - 15840) < 40) return 'Letter';
    return '自定义';
  }
  function updatePaperCaption() {
    const cap = $('#paperCaption');
    if (!cap || !state.doc) return;
    cap.textContent = `${paperName(state.doc.page)} · ${state.doc.page.landscape ? '横向' : '纵向'}${state.doc.page.columns > 1 ? ' · ' + state.doc.page.columns + ' 栏' : ''}${state.doc.page.watermark && state.doc.page.watermark.text ? ' · 水印' : ''} · ${state.zoom}%`;
  }
  function setZoom(z) {
    const n = clamp(Math.round(z / 5) * 5, 60, 200);
    state.zoom = n;
    document.documentElement.style.setProperty('--paper-zoom', (n / 100).toFixed(2));
    const range = $('#zoomRange'), label = $('#zoomLabel');
    if (range) range.value = String(n);
    if (label) label.textContent = n + '%';
    updatePaperCaption();
  }

  // ------------------------------ history -------------------------------
  function captureSnapshot() {
    return { main: dom.editor.innerHTML, header: dom.pageHeader.innerHTML, footer: dom.pageFooter.innerHTML };
  }
  function snapshotsEqual(a, b) {
    return a && b && a.main === b.main && a.header === b.header && a.footer === b.footer;
  }
  function pushHistory() {
    const snap = captureSnapshot();
    const cur = state.history[state.historyIndex];
    if (snapshotsEqual(cur, snap)) return;
    state.history = state.history.slice(0, state.historyIndex + 1);
    state.history.push(snap);
    if (state.history.length > 80) state.history.shift();
    state.historyIndex = state.history.length - 1;
    updateUndoButtons();
  }
  function scheduleHistorySnapshot() {
    clearTimeout(state.historyTimer);
    state.historyTimer = setTimeout(() => {
      state.historyTimer = null;
      pushHistory();
    }, 380);
  }
  function resetHistory() {
    clearTimeout(state.historyTimer);
    state.historyTimer = null;
    state.history = [captureSnapshot()];
    state.historyIndex = 0;
    updateUndoButtons();
  }
  function commitPendingHistory() {
    if (state.historyTimer) {
      clearTimeout(state.historyTimer);
      state.historyTimer = null;
      pushHistory();
    }
  }
  function restoreSnapshot(snap) {
    if (!snap) return;
    dom.editor.innerHTML = snap.main;
    dom.pageHeader.innerHTML = snap.header;
    dom.pageFooter.innerHTML = snap.footer;
    refreshListMarkers();
    refreshNav();
    markDirty();
    scheduleStatsRefresh();
    updateToolbarState();
  }
  function undo() {
    if (state.readOnly) return toast('文档处于只读保护状态，请先在“审阅”中关闭限制编辑');
    commitPendingHistory();
    if (state.historyIndex > 0) {
      state.historyIndex--;
      restoreSnapshot(state.history[state.historyIndex]);
      updateUndoButtons();
    }
  }
  function redo() {
    if (state.readOnly) return;
    if (state.historyIndex < state.history.length - 1) {
      state.historyIndex++;
      restoreSnapshot(state.history[state.historyIndex]);
      updateUndoButtons();
    }
  }
  function updateUndoButtons() {
    const u = $('#btnUndo'), r = $('#btnRedo');
    if (u) u.disabled = state.historyIndex <= 0;
    if (r) r.disabled = state.historyIndex >= state.history.length - 1;
  }

  // ------------------------ editable selection helpers ------------------
  function editableFromNode(node) {
    let el = node && node.nodeType === 3 ? node.parentElement : node;
    if (!el || !el.closest) return null;
    return el.closest('[contenteditable="true"]');
  }
  function getActiveEditable() {
    const sel = window.getSelection();
    if (sel && sel.rangeCount) {
      const ed = editableFromNode(sel.anchorNode);
      if (ed) return ed;
    }
    if (state.savedRange) {
      const ed = editableFromNode(state.savedRange.startContainer) || state.lastEditor;
      if (ed && document.contains(ed)) return ed;
    }
    return state.lastEditor && document.contains(state.lastEditor) ? state.lastEditor : null;
  }
  function restoreSelection() {
    const sel = window.getSelection();
    const ed = state.lastEditor && document.contains(state.lastEditor) ? state.lastEditor : null;
    if (sel && sel.rangeCount && editableFromNode(sel.anchorNode)) return { sel, ed: editableFromNode(sel.anchorNode) };
    if (ed) {
      ed.focus({ preventScroll: true });
      if (state.savedRange && document.contains(state.savedRange.startContainer)) {
        sel.removeAllRanges();
        sel.addRange(state.savedRange.cloneRange());
      }
      return { sel, ed };
    }
    return { sel, ed: null };
  }
  function currentParagraph() {
    const sel = window.getSelection();
    let node = sel && sel.rangeCount ? sel.anchorNode : null;
    if (!node && state.savedRange) node = state.savedRange.startContainer;
    let el = node && node.nodeType === 3 ? node.parentElement : node;
    if (!el || !el.closest) return null;
    return el.closest('.doc-para');
  }
  function getSelectedParagraphs() {
    const { sel, ed } = restoreSelection();
    if (!sel || !ed || !sel.rangeCount) return [];
    const range = sel.getRangeAt(0);
    const editable = editableFromNode(range.commonAncestorContainer) || ed;
    const all = $$('.doc-para', editable).filter((p) => !p.closest('.run-link'));
    if (range.collapsed) {
      let el = range.startContainer.nodeType === 3 ? range.startContainer.parentElement : range.startContainer;
      let p = el && el.closest ? el.closest('.doc-para') : null;
      return p && editable.contains(p) ? [p] : [];
    }
    const paras = all.filter((p) => {
      try { return range.intersectsNode(p); } catch (_) { return false; }
    });
    // A range that ends exactly at the start of the next paragraph should not include it.
    if (paras.length > 1) {
      const last = paras[paras.length - 1];
      const r = document.createRange();
      r.selectNodeContents(last);
      if (range.compareBoundaryPoints(Range.END_TO_START, r) === 0) paras.pop();
    }
    return paras;
  }
  function markDirty() {
    state.dirty = true;
    document.body.classList.add('dirty');
    const s = $('#saveState');
    if (s) s.textContent = '未保存';
  }
  function setClean(label = '本地模式') {
    state.dirty = false;
    document.body.classList.remove('dirty');
    const s = $('#saveState');
    if (s) s.textContent = label;
  }
  function updateDocTitle() {
    const t = $('#docTitle');
    if (t) t.textContent = state.filename;
    document.title = `${state.filename} - WPS Writer · Rust 重制版`;
  }

  // ----------------------- DOM → Rust document model --------------------
  function twipsFromPx(px) { return Math.round((parseFloat(px) || 0) * 15); }
  function defaultEmptyPara() {
    return { type: 'paragraph', style_id: null, format: clone(state.doc.default_para), inlines: [] };
  }
  function readFontFamilyList(cs) {
    const fams = String(cs.fontFamily || '').split(',').map((s) => s.trim().replace(/^['"]|['"]$/g, '')).filter(Boolean);
    const ascii = fams[0] || 'Calibri';
    let ea = null;
    for (let i = 1; i < fams.length; i++) {
      if (!GENERIC_FONTS.includes(fams[i].toLowerCase())) { ea = fams[i]; break; }
    }
    return { ascii, ea: ea && ea !== ascii ? ea : ascii };
  }
  function readRunFormatAt(el, paragraphEl) {
    const cs = getComputedStyle(el);
    const fam = readFontFamilyList(cs);
    const fw = cs.fontWeight === 'bold' ? 700 : parseInt(cs.fontWeight, 10) || 400;
    const f = {
      bold: fw >= 600,
      italic: cs.fontStyle === 'italic' || cs.fontStyle === 'oblique',
      underline: false,
      strike: false,
      font_ascii: fam.ascii,
      font_hansi: fam.ascii,
      font_east_asia: fam.ea,
      size_half_points: Math.max(1, Math.round(parseFloat(cs.fontSize) * 1.5)),
      color: parseColorToModel(cs.color, '000000'),
      highlight: null,
      vert_align: 'baseline',
      all_caps: cs.textTransform === 'uppercase',
      small_caps: cs.fontVariantCaps === 'small-caps' || String(cs.fontVariant || '').includes('small-caps'),
    };
    let n = el;
    let bg = null;
    while (n && n !== paragraphEl && n.nodeType === 1) {
      const ns = getComputedStyle(n);
      const deco = String(ns.textDecorationLine || ns.textDecoration || '');
      if (deco.includes('underline')) f.underline = true;
      if (deco.includes('line-through')) f.strike = true;
      if (n !== paragraphEl) {
        if (!bg) {
          const c = parseCssColor(ns.backgroundColor);
          if (c) bg = c.hex;
        }
        if (f.vert_align === 'baseline') {
          if (ns.verticalAlign === 'super' || n.tagName === 'SUP') f.vert_align = 'superscript';
          else if (ns.verticalAlign === 'sub' || n.tagName === 'SUB') f.vert_align = 'subscript';
        }
      }
      n = n.parentElement;
    }
    if (paragraphEl) {
      const ps = getComputedStyle(paragraphEl);
      const deco = String(ps.textDecorationLine || '');
      if (deco.includes('underline')) f.underline = true;
      if (deco.includes('line-through')) f.strike = true;
    }
    f.highlight = bg;
    return f;
  }
  function pushRun(target, run) {
    const last = target[target.length - 1];
    if (last && last.type === 'run' && !run.style_id && !last.style_id && JSON.stringify(last.format) === JSON.stringify(run.format)) {
      last.text += run.text;
    } else {
      target.push(run);
    }
  }
  function collectRuns(node, paragraphEl, out) {
    if (node.nodeType === 3) {
      let text = String(node.nodeValue || '').replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
      if (!text) return;
      const parent = node.parentElement || paragraphEl;
      pushRun(out, { type: 'run', text, format: readRunFormatAt(parent, paragraphEl), style_id: parent?.dataset?.runStyle || null });
      return;
    }
    if (node.nodeType !== 1) return;
    if (node.classList.contains('list-marker') || node.classList.contains('placeholder')) return;
    const tag = node.tagName.toLowerCase();
    if (tag === 'br') {
      pushRun(out, { type: 'run', text: '\n', format: readRunFormatAt(node.parentElement || paragraphEl, paragraphEl), style_id: null });
      return;
    }
    if (tag === 'script' || tag === 'style') return;
    for (const ch of Array.from(node.childNodes)) collectRuns(ch, paragraphEl, out);
  }
  function readInlines(paragraphEl) {
    const inlines = [];
    const walk = (node) => {
      if (node.nodeType === 3) {
        let text = String(node.nodeValue || '').replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
        if (!text) return;
        const parent = node.parentElement || paragraphEl;
        pushRun(inlines, { type: 'run', text, format: readRunFormatAt(parent, paragraphEl), style_id: parent?.dataset?.runStyle || null });
        return;
      }
      if (node.nodeType !== 1) return;
      if (node.classList.contains('list-marker') || node.classList.contains('placeholder')) return;
      const tag = node.tagName.toLowerCase();
      if (tag === 'br') {
        if (node.classList.contains('placeholder')) return;
        const parent = node.parentElement || paragraphEl;
        // A bare placeholder <br> directly under a paragraph is not content.
        if (parent === paragraphEl && paragraphEl.childNodes.length === 1) return;
        // Trailing sentinel breaks at the end of an edited paragraph are ignored.
        if (!node.classList.contains('placeholder')) {
          let nxt = node.nextSibling, trailing = true;
          while (nxt) {
            if (nxt.nodeType === 3 && !(nxt.nodeValue || '').replace(/[\u200B\u00A0]/g, '')) { nxt = nxt.nextSibling; continue; }
            if (nxt.nodeType === 1 && (nxt.tagName === 'BR' || nxt.classList.contains('placeholder'))) { nxt = nxt.nextSibling; continue; }
            trailing = false; break;
          }
          if (trailing) return;
        }
        pushRun(inlines, { type: 'run', text: '\n', format: readRunFormatAt(parent, paragraphEl), style_id: null });
        return;
      }
      if (tag === 'a') {
        const runs = [];
        for (const ch of Array.from(node.childNodes)) collectRuns(ch, node, runs);
        if (runs.length) {
          let url = node.dataset.url || null;
          let anchor = node.dataset.anchor || null;
          const href = node.getAttribute('href') || '';
          if (!url && href && !href.startsWith('#')) url = href;
          if (!anchor && href.startsWith('#')) anchor = href.slice(1);
          inlines.push({ type: 'hyperlink', runs, url, anchor, tooltip: node.dataset.tooltip || node.getAttribute('title') || null });
        }
        return;
      }
      if (tag === 'img' && node.classList.contains('doc-inline-image')) {
        if (node.dataset.mediaId) {
          inlines.push({ type: 'image', media_id: node.dataset.mediaId, name: node.dataset.name || 'Picture', alt: node.dataset.alt || '', width_emu: parseInt(node.dataset.widthEmu || '0', 10) || 0, height_emu: parseInt(node.dataset.heightEmu || '0', 10) || 0 });
        }
        return;
      }
      if (node.classList.contains('doc-chart-inline')) {
        try { const c = JSON.parse(node.dataset.chart || '{}'); if (c && Array.isArray(c.series)) inlines.push(Object.assign({ type: 'chart' }, c)); } catch (_) {}
        return;
      }
      if (node.classList.contains('doc-ole-object')) {
        try { const o = JSON.parse(node.dataset.ole || '{}'); if (o) inlines.push(Object.assign({ type: 'ole' }, o)); } catch (_) {}
        return;
      }
      if (tag === 'sup') {
        if (node.classList.contains('footnote-ref') && node.dataset.footnoteId !== undefined) { inlines.push({ type: 'footnote_reference', id: parseInt(node.dataset.footnoteId, 10) || 0 }); return; }
        if (node.classList.contains('endnote-ref') && node.dataset.endnoteId !== undefined) { inlines.push({ type: 'endnote_reference', id: parseInt(node.dataset.endnoteId, 10) || 0 }); return; }
        if (node.classList.contains('comment-ref') && node.dataset.commentId !== undefined) { inlines.push({ type: 'comment_reference', id: parseInt(node.dataset.commentId, 10) || 0 }); return; }
      }
      if ((tag === 'ins' || tag === 'del') && node.classList.contains('track-change')) {
        const runs = [];
        for (const ch of Array.from(node.childNodes)) collectRuns(ch, paragraphEl, runs);
        if (runs.length) {
          inlines.push({ type: 'change', info: { id: node.dataset.revId || '', author: node.dataset.revAuthor || '', date: node.dataset.revDate || '' }, kind: node.dataset.revKind || (tag === 'del' ? 'deletion' : 'insertion'), runs });
        }
        return;
      }
      if (tag === 'script' || tag === 'style') return;
      for (const ch of Array.from(node.childNodes)) walk(ch);
    };
    for (const ch of Array.from(paragraphEl.childNodes)) walk(ch);
    return inlines;
  }
  function readParaFormatFromEl(el, styleId) {
    const cs = getComputedStyle(el);
    let align = 'left';
    if (cs.textAlign === 'center') align = 'center';
    else if (cs.textAlign === 'right' || cs.textAlign === 'end') align = 'right';
    else if (cs.textAlign === 'justify') align = 'justify';
    let line = null, lineRule = null;
    const rawLH = el.style.lineHeight || '';
    if (rawLH) {
      if (/^-?[\d.]+$/.test(rawLH.trim())) {
        line = Math.round(parseFloat(rawLH) * 240);
        lineRule = 'auto';
      } else if (rawLH.trim().endsWith('pt')) {
        line = Math.round(parseFloat(rawLH) * 20);
        lineRule = el.dataset.lineRule || 'exact';
      } else if (rawLH.trim().endsWith('px')) {
        line = Math.round(parseFloat(rawLH) * 15);
        lineRule = el.dataset.lineRule || 'exact';
      }
    }
    let shading = null;
    const bg = parseCssColor(el.style.backgroundColor || cs.backgroundColor);
    if (bg) shading = bg.hex;
    const numKind = el.dataset.listKind ? normalizeListKind(el.dataset.listKind) : null;
    const numbering = numKind ? { level: clamp(parseInt(el.dataset.listLevel || '0', 10) || 0, 0, 8), kind: numKind } : null;
    return {
      alignment: align,
      indent_left: twipsFromPx(cs.marginLeft),
      indent_right: twipsFromPx(cs.marginRight),
      first_line: Math.round((parseFloat(cs.textIndent) || 0) * 15),
      spacing_before: Math.max(0, twipsFromPx(cs.marginTop)),
      spacing_after: Math.max(0, twipsFromPx(cs.marginBottom)),
      line,
      line_rule: line === null ? null : (lineRule || 'auto'),
      outline_level: el.dataset.outlineLevel !== undefined && el.dataset.outlineLevel !== '' ? parseInt(el.dataset.outlineLevel, 10) : null,
      keep_next: el.dataset.keepNext === '1',
      page_break_before: el.dataset.pageBreak === '1',
      widow_control: el.dataset.widowControl !== '0',
      shading,
      numbering,
    };
  }
  function parseParagraphFromEl(el) {
    const styleId = el.dataset.styleId || null;
    const format = readParaFormatFromEl(el, styleId);
    const inlines = readInlines(el);
    return { type: 'paragraph', ...(styleId ? { style_id: styleId } : {}), format, inlines };
  }
  function parseTableFromDom(tableEl) {
    const rows = Array.from(tableEl.rows || []);
    const outRows = [];
    let pending = new Map(); // colIndex -> {remaining, span}
    const readCell = (td) => {
      const blocks = blocksFromElement(td);
      if (!blocks.length) blocks.push(defaultEmptyPara());
      const cs = getComputedStyle(td);
      let shading = null;
      const bg = parseCssColor(td.style.backgroundColor || cs.backgroundColor);
      if (bg) shading = bg.hex;
      let width = null;
      const rawW = td.style.width || '';
      if (rawW.endsWith('pt')) width = Math.round(parseFloat(rawW) * 20);
      const va = td.style.verticalAlign || cs.verticalAlign;
      return {
        blocks,
        grid_span: Math.max(1, parseInt(td.getAttribute('colspan') || '1', 10) || 1),
        v_merge: 'none',
        width_twips: width,
        shading,
        vertical_align: va === 'middle' || va === 'center' ? 'center' : va === 'bottom' ? 'bottom' : 'top',
      };
    };
    for (const tr of rows) {
      const domCells = Array.from(tr.children).filter((c) => c.tagName === 'TD' || c.tagName === 'TH');
      const cellsOut = [];
      const scheduled = new Map();
      let col = 0, di = 0, guard = 0;
      while ((di < domCells.length || pending.has(col)) && guard++ < 500) {
        if (pending.has(col)) {
          const pend = pending.get(col);
          cellsOut.push({ blocks: [defaultEmptyPara()], grid_span: pend.span, v_merge: 'continue', width_twips: null, shading: null, vertical_align: 'top' });
          pend.remaining--;
          if (pend.remaining <= 0) pending.delete(col);
          col += pend.span;
          continue;
        }
        const td = domCells[di++];
        const cell = readCell(td);
        const startCol = col;
        col += cell.grid_span;
        const rs = parseInt(td.getAttribute('rowspan') || '1', 10) || 1;
        if (rs > 1) {
          cell.v_merge = 'restart';
          scheduled.set(startCol, { remaining: rs - 1, span: cell.grid_span });
        }
        cellsOut.push(cell);
      }
      for (const [k, v] of scheduled) pending.set(k, v);
      outRows.push({ cells: cellsOut });
    }
    let width = null;
    if (tableEl.dataset.widthTwips) width = parseInt(tableEl.dataset.widthTwips, 10) || null;
    else if (tableEl.style.width && tableEl.style.width.endsWith('pt')) width = Math.round(parseFloat(tableEl.style.width) * 20);
    return {
      type: 'table',
      ...(tableEl.dataset.styleId ? { style_id: tableEl.dataset.styleId } : {}),
      borders: tableEl.dataset.borders === '1' || tableEl.classList.contains('bordered'),
      alignment: ['left', 'center', 'right'].includes(tableEl.dataset.align) ? tableEl.dataset.align : 'left',
      width_twips: width,
      rows: outRows,
    };
  }
  function rawTextParagraph(text, container) {
    const t = String(text).replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
    return { type: 'paragraph', format: clone(state.doc.default_para), inlines: t ? [{ type: 'run', text: t, format: readRunFormatAt(container, container), style_id: null }] : [] };
  }
  function blocksFromElement(container) {
    const blocks = [];
    for (const node of Array.from(container.childNodes)) {
      if (node.nodeType === 3) {
        const t = String(node.nodeValue || '').replace(/\u200B/g, '');
        if (t.trim()) blocks.push(rawTextParagraph(t, container));
        continue;
      }
      if (node.nodeType !== 1) continue;
      const tag = node.tagName.toLowerCase();
      if (node.classList.contains('doc-table')) {
        blocks.push(parseTableFromDom(node));
      } else if (tag === 'p' || tag === 'div' || /^h[1-6]$/.test(tag)) {
        if (tag === 'div' && node.querySelector(':scope > p, :scope > div, :scope > table')) {
          blocks.push(...blocksFromElement(node));
        } else if (node.classList.contains('doc-para') || tag === 'p' || /^h[1-6]$/.test(tag) || !node.querySelector('table')) {
          if (node.classList.contains('doc-para') || tag === 'div') blocks.push(parseParagraphFromEl(node));
          else blocks.push(parseParagraphFromEl(node));
        }
      } else if (tag === 'table') {
        blocks.push(parseTableFromDom(node));
      } else if (tag === 'br' || node.classList.contains('list-marker')) {
        continue;
      } else if (node.querySelector && node.querySelector('p,table')) {
        blocks.push(...blocksFromElement(node));
      } else {
        const t = node.textContent.replace(/\u200B/g, '');
        if (t.trim()) blocks.push(rawTextParagraph(t, node));
      }
    }
    return blocks;
  }
  function buildModelFromDom() {
    const base = state.doc;
    const bodyBlocks = blocksFromElement(dom.editor);
    if (!bodyBlocks.length) bodyBlocks.push(defaultEmptyPara());
    const headerBlocks = blocksFromElement(dom.pageHeader);
    const footerBlocks = blocksFromElement(dom.pageFooter);
    const dropEmptyHF = (blocks) => blocks.every((b) => b.type === 'paragraph' && !(b.inlines || []).length) && !blocks.some((b) => b.type === 'table') ? [] : blocks;
    return {
      metadata: clone(base.metadata),
      page: clone(base.page),
      header: dropEmptyHF(headerBlocks),
      footer: dropEmptyHF(footerBlocks),
      blocks: bodyBlocks,
      default_run: clone(base.default_run),
      default_para: clone(base.default_para),
      styles: clone(base.styles),
      footnotes: clone(base.footnotes || []),
      endnotes: clone(base.endnotes || []),
      comments: clone(base.comments || []),
      media: clone(base.media || []),
      track_changes: !!state.trackChanges,
    };
  }

  // ------------------------------ statistics ----------------------------
  function isCjk(ch) {
    const u = ch.codePointAt(0);
    return (u >= 0x3400 && u <= 0x4DBF) || (u >= 0x4E00 && u <= 0x9FFF) || (u >= 0xF900 && u <= 0xFAFF) || (u >= 0x20000 && u <= 0x2FA1F);
  }
  function countWordsText(s) {
    let words = 0, inWord = false;
    for (const ch of String(s || '')) {
      if (isCjk(ch)) { if (inWord) { words++; inWord = false; } words++; }
      else if (/[A-Za-z0-9_]/.test(ch) || ch === "'") { if (!inWord) { words++; inWord = true; } }
      else inWord = false;
    }
    return words;
  }
  function computeDocStats(doc) {
    const acc = { paragraphs: 0, tables: 0, headings: 0, listItems: 0, hyperlinks: 0, words: 0, characters: 0, charactersWithSpaces: 0, images: 0, charts: 0, ole_objects: 0, footnotes: 0, endnotes: 0, comments: 0, revisions: 0, columns: 1, hasWatermark: false };
    const scan = (blocks) => {
      for (const b of blocks || []) {
        if (b.type === 'paragraph') {
          acc.paragraphs++;
          const sid = (b.style_id || '').toLowerCase();
          if ((b.format?.outline_level !== null && b.format?.outline_level !== undefined) || sid.startsWith('heading') || sid === 'title') acc.headings++;
          if (b.format?.numbering) acc.listItems++;
          for (const inl of b.inlines || []) {
            let text = '';
            if (inl.type === 'run') text = inl.text;
            else if (inl.type === 'hyperlink') { acc.hyperlinks++; text = (inl.runs || []).map((r) => r.text).join(''); }
            else if (inl.type === 'image') acc.images++;
            else if (inl.type === 'chart') acc.charts++;
            else if (inl.type === 'ole') acc.ole_objects++;
            else if (inl.type === 'footnote_reference') acc.footnotes++;
            else if (inl.type === 'endnote_reference') acc.endnotes++;
            else if (inl.type === 'comment_reference') acc.comments++;
            else if (inl.type === 'change') { acc.revisions++; text = (inl.runs || []).map((r) => r.text).join(''); }
            acc.words += countWordsText(text);
            for (const ch of text) { if (!/\s/.test(ch)) acc.characters++; acc.charactersWithSpaces++; }
          }
        } else if (b.type === 'table') {
          acc.tables++;
          for (const r of b.rows || []) for (const c of r.cells || []) scan(c.blocks);
        }
      }
    };
    scan(doc.blocks);
    acc.pages = Math.max(1, Math.ceil(acc.charactersWithSpaces / 800));
    acc.footnotes = Math.max(acc.footnotes, (doc.footnotes || []).length);
    acc.endnotes = Math.max(acc.endnotes, (doc.endnotes || []).length);
    acc.comments = Math.max(acc.comments, (doc.comments || []).length);
    acc.columns = doc.page?.columns || 1;
    acc.hasWatermark = !!(doc.page?.watermark && doc.page.watermark.text.trim());
    return acc;
  }
  function scheduleStatsRefresh() {
    clearTimeout(state.findTimer);
    state.findTimer = setTimeout(() => { refreshDerived(); }, 180);
  }
  function refreshDerived() {
    if (!state.doc) return;
    try {
      const doc = buildModelFromDom();
      const st = computeDocStats(doc);
      const sw = $('#statusWords');
      if (sw) sw.textContent = `字数: ${st.words}`;
      const sp = $('#statusPage');
      if (sp) {
        const innerH = Math.max(100, (doc.page.height_twips - doc.page.margin_top - doc.page.margin_bottom) / 15);
        const pageCount = Math.max(1, Math.ceil(dom.editor.scrollHeight / innerH));
        sp.textContent = `页面: 1 / ${pageCount}`;
      }
      if (state.navTab === 'stats') refreshNav();
      updateRulerMarkers();
    } catch (e) { console.warn('stats refresh failed', e); }
  }

  // ------------------------ paragraph formatting ops --------------------
  function editableGuard() {
    if (state.readOnly) { toast('文档处于只读保护状态，请先在“审阅”中关闭限制编辑'); return false; }
    const { ed } = restoreSelection();
    if (!ed) { toast('请先在文档中放置光标或选择文本'); return false; }
    return true;
  }
  function execFormat(cmd, value = null) {
    if (state.readOnly) { toast('文档处于只读保护状态'); return false; }
    const { sel, ed } = restoreSelection();
    if (!ed) return false;
    ed.focus({ preventScroll: true });
    try { document.execCommand('styleWithCSS', false, true); } catch (_) {}
    let ok = false;
    try { ok = document.execCommand(cmd, false, value); } catch (_) {}
    if (sel) state.savedRange = sel.rangeCount ? sel.getRangeAt(0).cloneRange() : state.savedRange;
    return ok;
  }
  function afterEditAction(options = {}) {
    normalizeSizeMarkers(dom.editor, state.pendingFontPx);
    state.pendingFontPx = null;
    markDirty();
    refreshListMarkers();
    pushHistory();
    scheduleStatsRefresh();
    refreshNav();
    updateToolbarState();
  }
  function normalizeSizeMarkers(root, px) {
    if (!root || !px) return;
    root.querySelectorAll('font[size="7"]').forEach((font) => {
      const span = document.createElement('span');
      span.style.cssText = font.getAttribute('style') || '';
      span.style.fontSize = px + 'px';
      while (font.firstChild) span.appendChild(font.firstChild);
      font.replaceWith(span);
    });
    root.querySelectorAll('span').forEach((span) => {
      const fs = span.style.fontSize;
      if (fs === 'xxx-large' || fs === '48px') {
        // Only rewrite markers generated by execCommand fontSize=7, never arbitrary images-of-text.
        if (fs === 'xxx-large') span.style.fontSize = px + 'px';
      }
    });
  }
  function insertZeroWidthStyled(cssText) {
    const { sel, ed } = restoreSelection();
    if (!ed || !sel || !sel.rangeCount) return;
    ed.focus({ preventScroll: true });
    const range = sel.getRangeAt(0);
    range.deleteContents();
    const span = document.createElement('span');
    span.style.cssText = cssText;
    span.textContent = ZWSP;
    range.insertNode(span);
    const nr = document.createRange();
    nr.setStart(span.firstChild, 1);
    nr.collapse(true);
    sel.removeAllRanges();
    sel.addRange(nr);
    state.savedRange = nr.cloneRange();
  }
  function applyFontFamily(font) {
    if (!font || state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed) return;
    const range = sel.getRangeAt(0);
    if (range.collapsed) {
      insertZeroWidthStyled(`font-family:'${cssFont(font)}',sans-serif`);
    } else {
      execFormat('fontName', font);
    }
    afterEditAction();
    toast(`字体：${font}`, 'info', 1300);
  }
  function applyFontColor(hex) {
    if (state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed) return;
    const color = hex === 'auto' ? '#000000' : '#' + normHex(hex);
    if (sel.getRangeAt(0).collapsed) insertZeroWidthStyled(`color:${color}`);
    else execFormat('foreColor', color);
    const bar = $('#fontColorBar');
    if (bar) bar.style.background = color;
    afterEditAction();
  }
  function applyBackColor(hex) {
    if (state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed) return;
    const bg = !hex || hex === 'none' ? 'transparent' : '#' + normHex(hex);
    if (sel.getRangeAt(0).collapsed) insertZeroWidthStyled(`background-color:${bg}`);
    else execFormat('backColor', bg);
    const bar = $('#highlightBar');
    if (bar) bar.style.background = !hex || hex === 'none' ? '#ffffff' : '#' + normHex(hex);
    afterEditAction();
  }
  function applyFontSizePt(pt) {
    if (!pt || state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed) return;
    const px = +(pt / 0.75).toFixed(2);
    const range = sel.getRangeAt(0);
    if (range.collapsed) {
      insertZeroWidthStyled(`font-size:${px}px`);
    } else {
      execFormat('fontSize', '7');
      state.pendingFontPx = px;
      normalizeSizeMarkers(ed, px);
    }
    state.lastFontSizePt = pt;
    afterEditAction();
  }
  function currentRunFmt() {
    const sel = window.getSelection();
    let node = sel && sel.rangeCount ? sel.anchorNode : null;
    if (!node) return null;
    const el = node.nodeType === 3 ? node.parentElement : node;
    const p = el && el.closest ? el.closest('.doc-para') : null;
    return readRunFormatAt(el, p || el);
  }
  function growFont(dir) {
    const cur = currentRunFmt();
    const pt = cur ? cur.size_half_points / 2 : 10.5;
    const sizes = [5, 5.5, 6.5, 7.5, 8, 9, 10, 10.5, 11, 12, 14, 15, 16, 18, 20, 22, 24, 26, 28, 36, 42, 48, 72];
    let idx = sizes.findIndex((s) => s >= pt - 0.01);
    if (idx < 0) idx = sizes.length - 1;
    if (dir > 0) idx = Math.min(sizes.length - 1, idx + (Math.abs(sizes[idx] - pt) < 0.01 ? 1 : 0));
    else idx = Math.max(0, idx - (Math.abs(sizes[idx] - pt) < 0.01 ? 1 : 0));
    applyFontSizePt(sizes[idx]);
  }
  function toggleBoldLike(kind) {
    const map = { bold: 'bold', italic: 'italic', underline: 'underline', strike: 'strikeThrough', superscript: 'superscript', subscript: 'subscript' };
    execFormat(map[kind]);
    afterEditAction();
  }
  function changeCase() {
    if (state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed || !sel.rangeCount) return;
    const r = sel.getRangeAt(0);
    if (r.collapsed) return toast('请先选择要更改大小写的文本');
    const txt = sel.toString();
    const cur = currentRunFmt();
    const next = cur && cur.all_caps ? txt.toLowerCase() : txt.toUpperCase();
    execFormat('insertText', next);
    afterEditAction();
  }
  function clearFormatting() {
    if (state.readOnly) return;
    const { sel, ed } = restoreSelection();
    if (!ed || !sel.rangeCount) return;
    execFormat('removeFormat');
    // removeFormat clears inline tags; also normalize selected font tags/spans that only carry char styles.
    const r = sel.getRangeAt(0);
    if (!r.collapsed) {
      const paragraphs = getSelectedParagraphs();
      $$('font', ed).forEach((f) => { if (r.intersectsNode(f)) { const sp = document.createElement('span'); while (f.firstChild) sp.appendChild(f.firstChild); f.replaceWith(sp); } });
      $$('span[style]', ed).forEach((s) => { if (!s.classList.contains('list-marker') && r.intersectsNode(s)) s.removeAttribute('style'); });
    }
    afterEditAction();
  }
  function applyParagraphStyle(styleId) {
    if (state.readOnly) return toast('文档处于只读保护状态');
    const style = findParaStyle(styleId);
    if (!style) return;
    const paras = getSelectedParagraphs();
    if (!paras.length) return toast('请先将光标放在正文段落中');
    const fmt = resolveParaFormat(styleId);
    const base = resolveRunBase(styleId);
    for (const p of paras) {
      p.dataset.styleId = styleId;
      let css = paraCss(fmt) + ';' + runCssForBlock(base);
      // Keep paragraph shading only when the resolved style defines one.
      p.style.cssText = css;
      if (fmt.outline_level !== null && fmt.outline_level !== undefined) p.dataset.outlineLevel = String(fmt.outline_level); else delete p.dataset.outlineLevel;
      if (fmt.keep_next) p.dataset.keepNext = '1'; else delete p.dataset.keepNext;
      if (fmt.page_break_before) p.dataset.pageBreak = '1'; else delete p.dataset.pageBreak;
      if (fmt.widow_control === false) p.dataset.widowControl = '0'; else delete p.dataset.widowControl;
      if (fmt.line !== null && fmt.line !== undefined) p.dataset.lineRule = fmt.line_rule || 'auto'; else delete p.dataset.lineRule;
      if (fmt.shading) p.dataset.shading = normHex(fmt.shading); else delete p.dataset.shading;
      // If the paragraph became a list via a style, reflect that; otherwise preserve explicit list attrs.
      if (fmt.numbering) { p.dataset.listKind = normalizeListKind(fmt.numbering.kind); p.dataset.listLevel = String(fmt.numbering.level); }
      // Strip inline spans that would pin old paragraph-style values to a single text node.
      $$('span.run', p).forEach((span) => {
        // Keep explicitly direct formatted spans (they differ from the old base); only remove empty styling wrappers that would lock defaults.
        if (!span.getAttribute('style')) return;
      });
    }
    markDirty();
    refreshListMarkers();
    refreshNav();
    pushHistory();
    updateToolbarState();
    scheduleStatsRefresh();
    toast(`已应用样式：${styleLabel(style)}`, 'success', 1500);
  }
  function setAlignment(align) {
    if (state.readOnly) return;
    const paras = getSelectedParagraphs();
    if (!paras.length) return;
    for (const p of paras) p.style.textAlign = align;
    updateRulerMarkers();
    afterEditAction();
  }
  function toggleList(kindRaw) {
    if (state.readOnly) return;
    const kind = normalizeListKind(kindRaw);
    const paras = getSelectedParagraphs();
    if (!paras.length) return toast('请先选择正文段落');
    const allSame = paras.every((p) => p.dataset.listKind === kind);
    for (const p of paras) {
      if (allSame) {
        delete p.dataset.listKind;
        delete p.dataset.listLevel;
        p.classList.remove('list-item');
        p.style.marginLeft = '0pt';
        p.style.textIndent = '0pt';
        const m = p.querySelector(':scope > .list-marker');
        if (m) m.remove();
      } else {
        p.dataset.listKind = kind;
        if (!p.dataset.listLevel) p.dataset.listLevel = '0';
        p.classList.add('list-item');
        const lvl = parseInt(p.dataset.listLevel || '0', 10) || 0;
        if (!p.style.marginLeft || p.style.marginLeft === '0pt') p.style.marginLeft = `${(lvl + 1) * 36}pt`;
        p.style.textIndent = '-18pt';
      }
    }
    refreshListMarkers();
    afterEditAction();
  }
  function adjustIndent(delta) {
    if (state.readOnly) return;
    const paras = getSelectedParagraphs();
    for (const p of paras) {
      const cur = parseFloat(getComputedStyle(p).marginLeft) || 0;
      const next = Math.max(0, cur + delta);
      p.style.marginLeft = `${(next / 96 * 72).toFixed(2)}pt`; // px → pt
    }
    afterEditAction();
    updateRulerMarkers();
  }
  function applyLineSpacing(value) {
    const sel = $('#lineSpacing');
    if (sel) sel.value = '';
    if (!value) return;
    const paras = getSelectedParagraphs();
    if (!paras.length) return;
    for (const p of paras) {
      if (value === 'before' || value === 'after') {
        const cs = getComputedStyle(p);
        const curPx = parseFloat(value === 'before' ? cs.marginTop : cs.marginBottom) || 0;
        const nextPt = curPx * 0.75 + 12;
        if (value === 'before') p.style.marginTop = `${nextPt}pt`; else p.style.marginBottom = `${nextPt}pt`;
      } else {
        p.style.lineHeight = value;
        p.dataset.lineRule = 'auto';
      }
    }
    afterEditAction();
  }
  function applyParaShading(hex) {
    if (state.readOnly) return;
    const paras = getSelectedParagraphs();
    if (!paras.length) return;
    for (const p of paras) {
      if (!hex || hex === 'none') { p.style.backgroundColor = 'transparent'; delete p.dataset.shading; }
      else { p.style.backgroundColor = '#' + normHex(hex); p.dataset.shading = normHex(hex); }
    }
    afterEditAction();
  }

  // ------------------------------ lists ---------------------------------
  const alphaNum = (n, upper) => {
    let s = '';
    while (n > 0) { n--; s = String.fromCharCode(65 + (n % 26)) + s; n = Math.floor(n / 26); }
    return upper ? s : s.toLowerCase();
  };
  function romanNum(n, upper) {
    if (n <= 0) return '0';
    const table = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']];
    let s = '';
    for (const [v, sym] of table) while (n >= v) { s += sym; n -= v; }
    return upper ? s : s.toLowerCase();
  }
  function chineseNum(n) {
    if (n === 0) return '零';
    if (n >= 10000) return String(n);
    const digits = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    const units = ['千', '百', '十', ''];
    let out = '', pendingZero = false, started = false;
    const divs = [1000, 100, 10, 1];
    for (let pos = 0; pos < 4; pos++) {
      const div = divs[pos];
      const d = Math.floor(n / div) % 10;
      if (d === 0) { if (started && n % div !== 0) pendingZero = true; continue; }
      if (pendingZero) { out += '零'; pendingZero = false; }
      if (!(pos === 2 && d === 1 && !started)) out += digits[d];
      out += units[pos];
      started = true;
    }
    return out;
  }
  function listMarkerText(kind, n, level) {
    switch (normalizeListKind(kind)) {
      case 'bullet': return ['•', '◦', '▪'][level % 3];
      case 'decimal': return `${n}.`;
      case 'lowerletter': return `${alphaNum(n, false)}.`;
      case 'upperletter': return `${alphaNum(n, true)}.`;
      case 'lowerroman': return `${romanNum(n, false)}.`;
      case 'upperroman': return `${romanNum(n, true)}.`;
      case 'chinesecounting': return `${chineseNum(n)}、`;
      default: return `${n}.`;
    }
  }
  function refreshListMarkers() {
    const counters = {};
    for (const p of $$('.doc-para', dom.editor)) {
      let marker = null;
      for (const ch of Array.from(p.children)) if (ch.classList.contains('list-marker')) { marker = ch; break; }
      if (!p.dataset.listKind) { if (marker) marker.remove(); p.classList.remove('list-item'); continue; }
      const kind = normalizeListKind(p.dataset.listKind);
      const level = clamp(parseInt(p.dataset.listLevel || '0', 10) || 0, 0, 8);
      p.dataset.listKind = kind;
      p.classList.add('list-item');
      if (!marker) {
        marker = document.createElement('span');
        marker.className = 'list-marker';
        marker.contentEditable = 'false';
        p.insertBefore(marker, p.firstChild);
      }
      if (!marker.isConnected || marker.parentElement !== p) p.insertBefore(marker, p.firstChild);
      if (kind === 'bullet') { marker.textContent = listMarkerText(kind, 0, level); continue; }
      for (const k of Object.keys(counters)) {
        const [kk, ll] = k.split('|');
        if (kk === kind && parseInt(ll, 10) > level) delete counters[k];
      }
      const key = `${kind}|${level}`;
      counters[key] = (counters[key] || 0) + 1;
      marker.textContent = listMarkerText(kind, counters[key], level);
    }
  }

  // -------------------------- toolbar reflection ------------------------
  function setSelectValue(select, value) {
    if (!select) return;
    if (Array.from(select.options).some((o) => o.value === String(value))) { select.value = String(value); return; }
    // choose nearest option
    let best = null, bestDiff = Infinity;
    for (const o of Array.from(select.options)) {
      const n = parseFloat(o.value);
      if (!Number.isFinite(n)) continue;
      const d = Math.abs(n - value);
      if (d < bestDiff) { bestDiff = d; best = o.value; }
    }
    if (best !== null) select.value = best;
  }
  function updateToolbarState() {
    if (!state.doc) return;
    let ed = null, p = null;
    try {
      const { ed: e, sel } = restoreSelection();
      ed = e;
      if (sel && sel.rangeCount) {
        let el = sel.anchorNode && sel.anchorNode.nodeType === 3 ? sel.anchorNode.parentElement : sel.anchorNode;
        p = el && el.closest ? el.closest('.doc-para') : null;
      }
    } catch (_) {}
    if (!p) p = currentParagraph();
    const fmt = p ? readRunFormatAt(p, p) : null;
    const cs = p ? getComputedStyle(p) : null;

    const active = $('.tab-btn.active')?.dataset.tab || 'home';
    $$('.fmt-btn[data-fmt], .mini-toolbar button[data-fmt]').forEach((btn) => {
      const kind = btn.dataset.fmt;
      const map = { bold: 'bold', italic: 'italic', underline: 'underline', strike: 'strikeThrough', superscript: 'superscript', subscript: 'subscript' };
      let on = false;
      try { on = document.queryCommandState(map[kind]); } catch (_) { on = false; }
      if (active === 'home') btn.classList.toggle('active', !!on);
      else btn.classList.remove('active');
    });
    if (fmt) {
      const ff = $('#fontFamily');
      if (ff) {
        const opts = Array.from(ff.options).map((o) => o.value);
        const match = opts.find((o) => o.toLowerCase() === fmt.font_ascii.toLowerCase()) || opts.find((o) => o.toLowerCase() === fmt.font_east_asia.toLowerCase());
        if (match) ff.value = match;
      }
      const fs = $('#fontSize');
      if (fs) setSelectValue(fs, fmt.size_half_points / 2);
      const fbar = $('#fontColorBar');
      if (fbar) fbar.style.background = '#' + normHex(fmt.color);
      const hbar = $('#highlightBar');
      if (hbar) hbar.style.background = fmt.highlight ? '#' + normHex(fmt.highlight) : '#ffe45c';
    }
    if (cs) {
      let align = 'left';
      if (cs.textAlign === 'center') align = 'center';
      else if (cs.textAlign === 'right' || cs.textAlign === 'end') align = 'right';
      else if (cs.textAlign === 'justify') align = 'justify';
      $$('[data-aligncmd]').forEach((b) => b.classList.toggle('active', b.dataset.aligncmd === align));
    }
    $$('[data-listcmd]').forEach((b) => b.classList.toggle('active', !!p && p.dataset.listKind === normalizeListKind(b.dataset.listcmd)));
    $$('.style-card').forEach((c) => c.classList.toggle('active', !!p && (c.dataset.styleId === p.dataset.styleId || (!p.dataset.styleId && c.dataset.default === '1'))));
    updateUndoButtons();
  }
  function refreshStyleGallery() {
    const host = $('#styleGallery');
    if (!host || !state.doc) return;
    const knownOrder = ['Normal', 'Title', 'Subtitle', 'Heading1', 'Heading2', 'Heading3', 'Heading4', 'Quote'];
    const paras = state.doc.styles.styles.filter((s) => s.kind === 'paragraph');
    const score = (s) => {
      if (s.default) return -2;
      if (knownOrder.includes(s.id)) return knownOrder.indexOf(s.id);
      const n = String(s.name || '').toLowerCase();
      if (n === 'title') return 1;
      if (n === 'subtitle') return 2;
      if (n === 'heading 1') return 3;
      if (n === 'heading 2') return 4;
      if (n === 'heading 3') return 5;
      if (n === 'heading 4') return 6;
      if (n === 'quote') return 7;
      return 50;
    };
    const picked = paras.filter((s) => score(s) < 50).sort((a, b) => score(a) - score(b)).slice(0, 9);
    if (!picked.length) { host.innerHTML = ''; return; }
    host.innerHTML = picked.map((s) => {
      const f = resolveRunBase(s.id);
      const previewSize = clamp(f.size_half_points / 2 * 1.15, 12, 21);
      const css = `font-family:'${cssFont(f.font_ascii)}','${cssFont(f.font_east_asia)}',sans-serif;font-weight:${f.bold ? 700 : 400};font-style:${f.italic ? 'italic' : 'normal'};font-size:${previewSize}px;color:#${normHex(f.color)};`;
      const previewText = f.size_half_points >= 36 || previewSize >= 20 ? 'AaBb' : 'AaBbCc';
      return `<button class="style-card" data-style-id="${escAttr(s.id)}" data-default="${s.default ? '1' : '0'}" title="${escAttr(styleLabel(s))}"><span class="preview" style="${escAttr(css)}">${previewText}</span><span class="style-name">${escapeHtml(styleLabel(s))}</span></button>`;
    }).join('');
  }

  // ------------------------------ navigation ----------------------------
  function ensureHeadingIds() {
    let n = 0;
    for (const p of $$('.doc-para', dom.editor)) {
      if (navLevelFor(p) !== null) {
        if (!p.id) p.id = 'outline-auto-' + (n++);
      }
    }
    // normalize ids for unique outline indexing
    let i = 0;
    for (const p of $$('.doc-para', dom.editor)) {
      if (navLevelFor(p) !== null) { p.id = 'outline-' + (i++); }
    }
  }
  function paragraphDisplayText(p) {
    const c = p.cloneNode(true);
    c.querySelectorAll('.list-marker').forEach((m) => m.remove());
    return (c.textContent || '').replace(/\u200B/g, '').replace(/\s+/g, ' ').trim();
  }
  function refreshNav() {
    if (!state.doc || !dom.navBody) return;
    const tab = state.navTab;
    if (tab === 'outline') {
      ensureHeadingIds();
      const items = [];
      for (const p of $$('.doc-para', dom.editor)) {
        const lvl = navLevelFor(p);
        if (lvl === null) continue;
        items.push({ id: p.id, lvl, text: paragraphDisplayText(p) || '（无标题）' });
      }
      if (!items.length) {
        dom.navBody.innerHTML = `<div class="nav-empty"><div class="orb">Aa</div><div>当前文档还没有带大纲级别的标题。<br>在“开始 → 样式”中应用“标题 1/2/3”后，章节会自动出现在这里。</div></div>`;
      } else {
        dom.navBody.innerHTML = `<div class="nav-section-label">文档大纲 · ${items.length} 个标题</div>` + items.map((it) => `<button class="nav-outline-item lvl-${it.lvl}" data-outline-id="${it.id}"><span class="hash">${'H' + (it.lvl + 1)}</span><span class="label">${escapeHtml(it.text)}</span></button>`).join('');
      }
    } else if (tab === 'pages') {
      const innerH = Math.max(100, (state.doc.page.height_twips - state.doc.page.margin_top - state.doc.page.margin_bottom) / 15);
      const count = Math.max(1, Math.ceil(dom.editor.scrollHeight / innerH));
      let html = `<div class="nav-section-label">页面缩略图 · 共 ${count} 页</div>`;
      for (let i = 0; i < Math.min(count, 20); i++) {
        html += `<div class="nav-page-card${i === 0 ? ' active' : ''}" data-page-index="${i}" role="button" tabindex="0"><div class="nav-page-thumb"><i></i><i></i><i class="short"></i><i></i><i class="short"></i><i></i></div><div class="nav-page-meta"><strong>第 ${i + 1} 页</strong><span>${paperName(state.doc.page)} · ${state.doc.page.landscape ? '横向' : '纵向'}</span></div></div>`;
      }
      html += '<div class="nav-foot" style="border:none;padding:8px 2px">连续视图下页面随内容自动延伸；点击缩略图可定位。</div>';
      dom.navBody.innerHTML = html;
    } else {
      let stats;
      try { stats = computeDocStats(buildModelFromDom()); } catch (_) { stats = computeDocStats(state.doc); }
      dom.navBody.innerHTML = `<div class="nav-section-label">实时文档统计</div>
        <div class="nav-stat"><span>段落</span><b>${stats.paragraphs}</b></div>
        <div class="nav-stat"><span>表格</span><b>${stats.tables}</b></div>
        <div class="nav-stat"><span>带级别标题</span><b>${stats.headings}</b></div>
        <div class="nav-stat"><span>列表项</span><b>${stats.listItems}</b></div>
        <div class="nav-stat"><span>超链接</span><b>${stats.hyperlinks}</b></div>
        <div class="nav-stat"><span>图片 / 图表 / OLE</span><b>${stats.images} / ${stats.charts} / ${stats.ole_objects}</b></div>
        <div class="nav-stat"><span>脚注 / 尾注 / 批注</span><b>${stats.footnotes} / ${stats.endnotes} / ${stats.comments}</b></div>
        <div class="nav-stat"><span>修订</span><b>${stats.revisions}</b></div>
        <div class="nav-stat"><span>分栏 / 水印</span><b>${stats.columns} 栏 / ${stats.hasWatermark ? '有' : '无'}</b></div>
        <div class="nav-stat"><span>词数（CJK 按字）</span><b>${stats.words}</b></div>
        <div class="nav-stat"><span>字符（不含空白）</span><b>${stats.characters}</b></div>
        <div class="nav-stat"><span>字符（含空白）</span><b>${stats.charactersWithSpaces}</b></div>
        <div class="nav-stat"><span>估算页数</span><b>${stats.pages}</b></div>`;
    }
  }
  function setNavVisible(visible) {
    state.navVisible = !!visible;
    document.body.classList.toggle('hide-nav', !visible);
    $('#btnNav')?.classList.toggle('active', !!visible);
  }

  // ------------------------------ palettes ------------------------------
  const PALETTE_COLORS = [
    '000000', '262626', '404040', '595959', '7F7F7F', 'A6A6A6', 'D9D9D9', 'FFFFFF',
    'C00000', 'E53935', 'FF6B3D', 'F59E0B', 'FFFF00', '7CB342', '00A86B', '00B8D4',
    '0070C0', '1769F2', '3B82F6', '60A5FA', '93C5FD', 'BFDBFE', 'DBEAFE', 'EFF6FF',
    '4A148C', '7C3AED', 'A855F7', 'C084FC', 'DB2777', 'F472B6', 'FBCFE8', 'FCE7F3',
    '1E3A5F', '0F766E', '166534', '57534E', '78350F', '9D174D', '334155', '64748B',
  ];
  function closePalette() {
    state.palette = null;
    if (dom.palettePop) dom.palettePop.hidden = true;
  }
  function openPalette(type, anchor) {
    if (!anchor) return;
    if (state.palette && state.palette.type === type && state.palette.anchor === anchor) { closePalette(); return; }
    state.palette = { type, anchor };
    const titles = { fontColor: '字体颜色', highlight: '突出显示颜色', paraShading: '段落底纹' };
    const autoLabel = type === 'fontColor' ? '自动' : '无颜色';
    const autoVal = type === 'fontColor' ? 'auto' : 'none';
    dom.palettePop.innerHTML = `
      <div class="palette-title"><span>${titles[type] || '主题颜色'}</span><span>最近使用</span></div>
      <div class="palette-grid">
        <button class="swatch ${type === 'fontColor' ? 'auto' : 'none'}" data-palette-color="${autoVal}" title="${autoLabel}"></button>
        ${PALETTE_COLORS.map((c, i) => `<button class="swatch" data-palette-color="${c}" title="#${c}" style="${i === 0 && type === 'fontColor' ? 'background:#000' : `background:#${c}`}"></button>`).join('')}
      </div>
      <div class="palette-sep"></div>
      <div class="palette-row"><span>自定义颜色</span><input type="color" id="paletteCustom" value="${type === 'fontColor' ? '#C00000' : '#FFF2A8'}" title="选择任意颜色"></div>
      <div class="palette-note">${type === 'paraShading' ? '作用于当前段落或所选段落的底色。' : '作用于所选文字；光标折叠时应用于接下来输入的字符。'}</div>`;
    dom.palettePop.hidden = false;
    const r = anchor.getBoundingClientRect();
    const popW = 228, popH = dom.palettePop.offsetHeight || 220;
    let left = clamp(r.left, 8, window.innerWidth - popW - 8);
    let top = r.bottom + 6;
    if (top + popH > window.innerHeight - 8) top = Math.max(8, r.top - popH - 6);
    dom.palettePop.style.left = left + 'px';
    dom.palettePop.style.top = top + 'px';
  }
  function applyPaletteValue(type, val) {
    if (type === 'fontColor') applyFontColor(val);
    else if (type === 'highlight') applyBackColor(val);
    else if (type === 'paraShading') applyParaShading(val);
  }

  // --------------------------- insert / tables --------------------------
  function currentAnchorElement() {
    const sel = window.getSelection();
    let node = sel && sel.rangeCount ? sel.anchorNode : null;
    return node && node.nodeType === 3 ? node.parentElement : node;
  }
  function topLevelBlockIn(node, container) {
    let el = node && node.nodeType === 3 ? node.parentElement : node;
    while (el && el.parentElement && el.parentElement !== container) el = el.parentElement;
    return el && el.parentElement === container ? el : null;
  }
  function createEmptyPara(styleId = null, baseOverride = null) {
    const p = document.createElement('p');
    p.className = 'doc-para';
    const fmt = resolveParaFormat(styleId);
    const base = baseOverride || resolveRunBase(styleId);
    p.style.cssText = paraCss(fmt) + ';' + runCssForBlock(base);
    if (styleId) p.dataset.styleId = styleId;
    if (fmt.outline_level !== null && fmt.outline_level !== undefined) p.dataset.outlineLevel = String(fmt.outline_level);
    if (fmt.keep_next) p.dataset.keepNext = '1';
    if (fmt.widow_control === false) p.dataset.widowControl = '0';
    p.innerHTML = '<br class="placeholder">';
    return p;
  }
  function ensureBodyParagraphIfEmpty() {
    if (!dom.editor.querySelector('.doc-para, .doc-table')) {
      dom.editor.innerHTML = '';
      dom.editor.appendChild(createEmptyPara());
    }
  }
  function buildTableElement(rows, cols, header) {
    rows = clamp(rows, 1, 30); cols = clamp(cols, 1, 20);
    const fmt = resolveParaFormat(null);
    const base = resolveRunBase(null);
    const normalCss = paraCss(fmt) + ';' + runCssForBlock(base);
    const headerFmt = { ...base, bold: true, color: 'FFFFFF' };
    const headerCss = paraCss(fmt) + ';' + runCssForBlock(headerFmt);
    let html = '<table class="doc-table bordered" data-borders="1" data-align="left" data-style-id="TableGrid"><tbody>';
    for (let r = 0; r < rows; r++) {
      html += '<tr>';
      for (let c = 0; c < cols; c++) {
        const isH = header && r === 0;
        const tdStyle = isH ? 'background-color:#4472C4;vertical-align:top' : 'vertical-align:top';
        const pStyle = isH ? headerCss : normalCss;
        html += `<td style="${tdStyle}"${isH ? ' data-shading="4472C4"' : ''}><p class="doc-para" style="${escAttr(pStyle)}"><br class="placeholder"></p></td>`;
      }
      html += '</tr>';
    }
    html += '</tbody></table>';
    const tpl = document.createElement('template');
    tpl.innerHTML = html;
    return tpl.content.firstElementChild;
  }
  function insertTable(rows, cols, header) {
    if (!editableGuard()) return;
    closeTablePop();
    const { sel, ed } = restoreSelection();
    if (!sel || !sel.rangeCount) return;
    ed.focus({ preventScroll: true });
    ensureBodyParagraphIfEmpty();
    const range = sel.getRangeAt(0);
    let anchorEl = range.startContainer.nodeType === 3 ? range.startContainer.parentElement : range.startContainer;
    if (!anchorEl || !ed.contains(anchorEl)) anchorEl = ed.lastElementChild || ed;
    const td = anchorEl.closest ? anchorEl.closest('td') : null;
    let mountParent, after;
    if (td && ed.contains(td)) {
      const pInTd = anchorEl.closest('.doc-para');
      mountParent = td;
      after = pInTd && pInTd.closest('td') === td ? topLevelBlockIn(pInTd, td) : null;
    } else {
      mountParent = ed;
      const p = anchorEl.closest ? anchorEl.closest('.doc-para') : null;
      after = p ? topLevelBlockIn(p, ed) : topLevelBlockIn(anchorEl, ed);
    }
    const table = buildTableElement(rows, cols, header);
    if (after) after.insertAdjacentElement('afterend', table); else mountParent.appendChild(table);
    // Word requires a paragraph after a table for comfortable continued typing.
    let next = table.nextElementSibling;
    if (!next || !(next.classList.contains('doc-para') || next.classList.contains('doc-table'))) {
      const np = createEmptyPara();
      table.insertAdjacentElement('afterend', np);
    }
    const firstP = table.querySelector('td .doc-para');
    if (firstP) {
      const br = firstP.querySelector('br.placeholder');
      const nr = document.createRange();
      nr.setStart(firstP, 0);
      nr.collapse(true);
      sel.removeAllRanges();
      sel.addRange(nr);
      state.savedRange = nr.cloneRange();
      state.lastEditor = ed;
    }
    markDirty();
    pushHistory();
    refreshNav();
    scheduleStatsRefresh();
    updateToolbarState();
    toast(`已插入 ${rows} × ${cols} 表格`, 'success', 1700);
  }
  function closeTablePop() { if (dom.tablePop) dom.tablePop.hidden = true; }
  function initTableGrid() {
    const grid = $('#tableGrid');
    if (!grid) return;
    grid.innerHTML = '';
    for (let r = 1; r <= 8; r++) for (let c = 1; c <= 8; c++) {
      const d = document.createElement('div');
      d.className = 'cell';
      d.dataset.r = r; d.dataset.c = c;
      grid.appendChild(d);
    }
    const highlight = (r, c) => { $$('.cell', grid).forEach((cell) => cell.classList.toggle('on', +cell.dataset.r <= r && +cell.dataset.c <= c)); $('#tablePopSize').textContent = `${r} × ${c}`; };
    grid.addEventListener('mouseover', (e) => { const cell = e.target.closest('.cell'); if (cell) highlight(+cell.dataset.r, +cell.dataset.c); });
    grid.addEventListener('mouseleave', () => highlight(state.tablePopCount, state.tablePopCount));
    grid.addEventListener('click', (e) => {
      const cell = e.target.closest('.cell');
      if (!cell) return;
      const rr = +cell.dataset.r, cc = +cell.dataset.c;
      state.tablePopCount = Math.max(rr, cc);
      insertTable(rr, cc, false);
    });

    $('#tableInsertCustom')?.addEventListener('click', () => openInsertTable(state.tablePopCount, state.tablePopCount));
    highlight(3, 3);
  }
  function openTablePop() {
    if (!editableGuard()) return;
    dom.tablePop.hidden = false;
    const grid = $('#tableGrid');
    $$('.cell', grid).forEach((cell) => cell.classList.toggle('on', +cell.dataset.r <= state.tablePopCount && +cell.dataset.c <= state.tablePopCount));
    $('#tablePopSize').textContent = `${state.tablePopCount} × ${state.tablePopCount}`;
  }
  function openInsertTable(rows, cols) {
    closeTablePop(); closePalette();
    openModal({
      title: '插入表格', subtitle: '表格由 Rust 文档模型保存为 OOXML w:tbl（行、列、单元格）。',
      body: `<div class="form-grid"><div class="field"><label>行数</label><input type="number" id="insRows" min="1" max="30" value="${rows || 3}"></div><div class="field"><label>列数</label><input type="number" id="insCols" min="1" max="20" value="${cols || 3}"></div></div><label class="check-row"><input type="checkbox" id="insHeader" checked> 首行作为表头（蓝底白字加粗）</label><div class="modal-note">插入后可直接在单元格中编辑，按 Tab 在单元格间移动；将光标放在单元格内可使用“表格工具”增删行列。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="insTableOk">插入表格</button>`,
      onMount(card) {
        $('#insTableOk', card).addEventListener('click', () => {
          const r = clamp(parseInt($('#insRows', card).value, 10) || 3, 1, 30);
          const c = clamp(parseInt($('#insCols', card).value, 10) || 3, 1, 20);
          const h = $('#insHeader', card).checked;
          closeModal();
          insertTable(r, c, h);
        });
      },
    });
  }
  function currentTableCell() {
    const el = currentAnchorElement();
    return el && el.closest ? el.closest('#editor td') : null;
  }
  function openTableOps() {
    const td = currentTableCell();
    if (!td) return toast('请先将光标放在表格单元格内');
    const ops = [
      ['rowAbove', '在上方插入行'], ['rowBelow', '在下方插入行'], ['colLeft', '在左侧插入列'], ['colRight', '在右侧插入列'],
      ['delRow', '删除当前行'], ['delCol', '删除当前列'], ['toggleHeader', '切换表头底纹'], ['delTable', '删除整个表格'],
    ];
    openModal({
      title: '表格工具', subtitle: '针对当前光标所在单元格执行结构操作。',
      body: `<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px">${ops.map(([k, label]) => `<button class="btn ${k.startsWith('del') ? 'danger' : ''}" data-tableop="${k}" style="height:36px;justify-content:flex-start">${label}</button>`).join('')}</div><div class="modal-note">复杂合并单元格（gridSpan / vMerge）下的增删列按视觉单元格位置处理，可能与原合并结构有差异。</div>`,
      footer: `<button class="btn ghost" data-close-modal>关闭</button>`,
      onMount(card) {
        $$('[data-tableop]', card).forEach((b) => b.addEventListener('click', () => { const ok = runTableOp(b.dataset.tableop); closeModal(); if (ok) { afterEditAction(); } }));
      },
    });
  }
  function runTableOp(op) {
    const td = currentTableCell();
    if (!td) return false;
    const tr = td.parentElement;
    const table = td.closest('table.doc-table');
    if (!table) return false;
    const rows = Array.from(table.querySelectorAll(':scope > tbody > tr, :scope > tr'));
    const makeCell = () => {
      const c = document.createElement('td');
      c.style.verticalAlign = 'top';
      const p = createEmptyPara();
      c.appendChild(p);
      return c;
    };
    if (op === 'rowAbove' || op === 'rowBelow') {
      const nr = document.createElement('tr');
      for (let i = 0; i < tr.children.length; i++) nr.appendChild(makeCell());
      tr.insertAdjacentElement(op === 'rowAbove' ? 'beforebegin' : 'afterend', nr);
      const first = nr.querySelector('.doc-para');
      placeCaretAtStart(first);
    } else if (op === 'colLeft' || op === 'colRight') {
      const idx = Array.from(tr.children).indexOf(td);
      for (const row of rows) {
        const ref = row.children[idx];
        if (!ref) continue;
        const nc = makeCell();
        ref.insertAdjacentElement(op === 'colLeft' ? 'beforebegin' : 'afterend', nc);
      }
    } else if (op === 'delRow') {
      if (rows.length <= 1) { toast('表格至少保留一行'); return false; }
      tr.remove();
    } else if (op === 'delCol') {
      const idx = Array.from(tr.children).indexOf(td);
      if (tr.children.length <= 1) { toast('表格至少保留一列'); return false; }
      for (const row of rows) if (row.children[idx]) row.children[idx].remove();
    } else if (op === 'toggleHeader') {
      const isHeader = parseCssColor(tr.children[0]?.style.backgroundColor);
      Array.from(tr.children).forEach((cell) => {
        const p = cell.querySelector('.doc-para');
        if (isHeader) { cell.style.backgroundColor = ''; delete cell.dataset.shading; if (p) { p.style.color = ''; p.style.fontWeight = '400'; } }
        else { cell.style.backgroundColor = '#4472C4'; cell.dataset.shading = '4472C4'; if (p) { p.style.color = '#FFFFFF'; p.style.fontWeight = '700'; } }
      });
      return true;
    } else if (op === 'delTable') {
      if (!confirm('确定删除整个表格？此操作可用 Ctrl+Z 撤销。')) return false;
      table.remove();
    }
    ensureBodyParagraphIfEmpty();
    return true;
  }
  function placeCaretAtStart(p) {
    if (!p) return;
    p.focus?.();
    const range = document.createRange();
    const offset = p.firstChild && p.firstChild.nodeType === 1 && p.firstChild.classList && p.firstChild.classList.contains('list-marker') ? 1 : 0;
    range.setStart(p, offset);
    range.collapse(true);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    state.savedRange = range.cloneRange();
  }

  // ------------------------ dialogs: link/paragraph ---------------------
  function openLinkDialog() {
    if (!editableGuard()) return;
    closePalette(); closeTablePop();
    const sel = window.getSelection();
    const selectedText = sel && !sel.isCollapsed ? sel.toString() : '';
    let anchor = currentAnchorElement()?.closest?.('a.run-link') || null;
    let existingUrl = anchor?.dataset?.url || (anchor?.getAttribute('href')?.startsWith('#') ? anchor.getAttribute('href') : '') || '';
    let existingTitle = anchor?.dataset?.tooltip || anchor?.getAttribute('title') || '';
    openModal({
      title: anchor ? '编辑超链接' : '插入超链接', subtitle: '外部链接写为 OPC 外部关系；以 # 开头的地址写为内部锚点。',
      body: `<div class="field"><label>要显示的文字</label><input type="text" id="linkText" value="${escAttr(selectedText || (anchor ? anchor.textContent : ''))}" placeholder="例如：WPS 官网"></div>
        <div class="field"><label>地址</label><input type="url" id="linkUrl" value="${escAttr(existingUrl)}" placeholder="https://www.wps.cn/ 或 #section2"></div>
        <div class="field"><label>屏幕提示（可选）</label><input type="text" id="linkTip" value="${escAttr(existingTitle)}" placeholder="鼠标悬停时显示的文字"></div>
        <div class="modal-note">支持 http / https / mailto / tel / ftp / ftps / 相对地址与 #锚点。其他 URL scheme 会被忽略。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="linkOk">${anchor ? '应用' : '插入链接'}</button>`,
      onMount(card) {
        $('#linkOk', card).addEventListener('click', () => {
          const display = $('#linkText', card).value.trim() || $('#linkUrl', card).value.trim();
          let raw = $('#linkUrl', card).value.trim();
          const tip = $('#linkTip', card).value.trim();
          if (!raw) return toast('请输入链接地址', 'error');
          let url = null, anchorName = null;
          if (raw.startsWith('#')) { anchorName = raw.slice(1); if (!anchorName) return toast('内部锚点名称不能为空', 'error'); }
          else {
            if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) && !raw.startsWith('/')) raw = 'https://' + raw;
            if (!safeHref(raw)) return toast('不支持的链接协议', 'error');
            url = raw;
          }
          const href = url || ('#' + anchorName);
          if (anchor && anchor.isConnected) {
            if (anchor.textContent !== display) anchor.textContent = display;
            anchor.dataset.url = url || '';
            if (url) anchor.href = url; else { delete anchor.dataset.url; anchor.setAttribute('href', href); }
            if (anchorName) anchor.dataset.anchor = anchorName; else delete anchor.dataset.anchor;
            if (tip) { anchor.title = tip; anchor.dataset.tooltip = tip; } else { anchor.removeAttribute('title'); delete anchor.dataset.tooltip; }
            closeModal(); afterEditAction(); toast('超链接已更新', 'success', 1600); return;
          }
          const { sel: s2, ed } = restoreSelection();
          if (!ed || !s2 || !s2.rangeCount) { closeModal(); return toast('请先在文档中选择文字或放置光标', 'error'); }
          ed.focus({ preventScroll: true });
          const range = s2.getRangeAt(0);
          range.deleteContents();
          const a = document.createElement('a');
          a.className = 'run-link';
          a.setAttribute('href', href);
          if (url) a.dataset.url = url; else a.dataset.anchor = anchorName;
          if (tip) { a.title = tip; a.dataset.tooltip = tip; }
          a.style.color = '#0563C1';
          a.style.textDecoration = 'underline';
          a.textContent = display;
          range.insertNode(a);
          const nr = document.createRange();
          nr.setStartAfter(a); nr.collapse(true);
          s2.removeAllRanges(); s2.addRange(nr);
          state.savedRange = nr.cloneRange();
          closeModal(); afterEditAction();
          toast(url ? '已插入外部超链接' : '已插入内部锚点链接', 'success', 1700);
        });
      },
    });
  }
  function openParagraphDialog() {
    if (!editableGuard()) return;
    closePalette(); closeTablePop();
    const paras = getSelectedParagraphs();
    const p = paras[0] || currentParagraph();
    if (!p) return toast('请将光标放在段落中');
    const cs = getComputedStyle(p);
    const pxToPt = (v) => +(parseFloat(v) * 0.75 || 0).toFixed(2);
    let align = 'left';
    if (cs.textAlign === 'center') align = 'center'; else if (cs.textAlign === 'right' || cs.textAlign === 'end') align = 'right'; else if (cs.textAlign === 'justify') align = 'justify';
    const bg = parseCssColor(p.style.backgroundColor || cs.backgroundColor);
    let lhVal = '';
    if (p.style.lineHeight && /^[\d.]+$/.test(p.style.lineHeight)) lhVal = p.style.lineHeight;
    openModal({
      title: '段落设置', subtitle: '精确控制缩进、段前段后、行距与段落底纹；部分值以 pt（磅）为单位。',
      body: `<div class="field"><label>对齐方式</label><select id="pdAlign"><option value="left">左对齐</option><option value="center">居中</option><option value="right">右对齐</option><option value="justify">两端对齐</option></select></div>
        <div class="form-section-title">缩进</div>
        <div class="form-grid">
          <div class="field"><label>左缩进 (pt)</label><input type="number" step="0.5" id="pdLeft" value="${pxToPt(cs.marginLeft)}"></div>
          <div class="field"><label>右缩进 (pt)</label><input type="number" step="0.5" id="pdRight" value="${pxToPt(cs.marginRight)}"></div>
          <div class="field"><label>首行缩进 (pt，负值为悬挂)</label><input type="number" step="0.5" id="pdFirst" value="${pxToPt(cs.textIndent)}"></div>
          <div class="field"><label>行距（倍数，如 1.5）</label><input type="number" step="0.05" min="0.5" max="5" id="pdLine" value="${escAttr(lhVal)}" placeholder="保持默认"></div>
        </div>
        <div class="form-section-title">间距</div>
        <div class="form-grid">
          <div class="field"><label>段前 (pt)</label><input type="number" step="0.5" min="0" id="pdBefore" value="${pxToPt(cs.marginTop)}"></div>
          <div class="field"><label>段后 (pt)</label><input type="number" step="0.5" min="0" id="pdAfter" value="${pxToPt(cs.marginBottom)}"></div>
          <div class="field"><label>段落底纹</label><input type="color" id="pdShade" value="#${bg ? bg.hex : 'FFFFFF'}" style="height:32px;padding:2px;width:100%;border:1px solid #cbd8e8;border-radius:7px;background:#fff"></div>
          <div class="field"><label>清除底纹</label><label class="check-row" style="height:32px"><input type="checkbox" id="pdNoShade" ${!bg ? 'checked' : ''}> 无底纹</label></div>
        </div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="pdOk">应用到 ${paras.length || 1} 个段落</button>`,
      onMount(card) {
        $('#pdAlign', card).value = align;
        $('#pdOk', card).addEventListener('click', () => {
          const a = $('#pdAlign', card).value;
          const left = parseFloat($('#pdLeft', card).value) || 0;
          const right = parseFloat($('#pdRight', card).value) || 0;
          const first = parseFloat($('#pdFirst', card).value) || 0;
          const before = Math.max(0, parseFloat($('#pdBefore', card).value) || 0);
          const after = Math.max(0, parseFloat($('#pdAfter', card).value) || 0);
          const lineVal = $('#pdLine', card).value.trim();
          const noShade = $('#pdNoShade', card).checked;
          const shade = $('#pdShade', card).value;
          const targets = getSelectedParagraphs();
          for (const tp of targets.length ? targets : [p]) {
            tp.style.textAlign = a;
            tp.style.marginLeft = left + 'pt';
            tp.style.marginRight = right + 'pt';
            tp.style.textIndent = first + 'pt';
            tp.style.marginTop = before + 'pt';
            tp.style.marginBottom = after + 'pt';
            if (lineVal !== '' && Number.isFinite(parseFloat(lineVal))) { tp.style.lineHeight = String(parseFloat(lineVal)); tp.dataset.lineRule = 'auto'; }
            if (noShade) { tp.style.backgroundColor = 'transparent'; delete tp.dataset.shading; } else { tp.style.backgroundColor = shade; tp.dataset.shading = normHex(shade); }
          }
          closeModal(); afterEditAction(); updateRulerMarkers();
          toast('段落格式已应用', 'success', 1600);
        });
      },
    });
  }
  function openFormatDialog() {
    if (!editableGuard()) return;
    const fmt = currentRunFmt();
    if (!fmt) return;
    const curPt = fmt.size_half_points / 2;
    const fams = ['等线', '宋体', '黑体', '微软雅黑', '仿宋', '楷体', 'Calibri', 'Cambria', 'Times New Roman', 'Arial', 'Consolas', 'Georgia'];
    openModal({
      title: '字体设置', subtitle: '高级字符格式：字号、字体、字形、颜色与效果。',
      body: `<div class="form-grid">
          <div class="field"><label>中文字体</label><select id="fdFamily">${fams.map((f) => `<option value="${f}" ${f === fmt.font_east_asia ? 'selected' : ''}>${f}</option>`).join('')}</select></div>
          <div class="field"><label>字号 (pt)</label><input type="number" step="0.5" min="1" max="400" id="fdSize" value="${curPt}"></div>
        </div>
        <div class="form-section-title">字形</div>
        <div class="form-grid">
          <label class="check-row"><input type="checkbox" id="fdBold" ${fmt.bold ? 'checked' : ''}> 加粗</label>
          <label class="check-row"><input type="checkbox" id="fdItalic" ${fmt.italic ? 'checked' : ''}> 斜体</label>
          <label class="check-row"><input type="checkbox" id="fdUnderline" ${fmt.underline ? 'checked' : ''}> 下划线</label>
          <label class="check-row"><input type="checkbox" id="fdStrike" ${fmt.strike ? 'checked' : ''}> 删除线</label>
          <label class="check-row"><input type="checkbox" id="fdSuper" ${fmt.vert_align === 'superscript' ? 'checked' : ''}> 上标</label>
          <label class="check-row"><input type="checkbox" id="fdSub" ${fmt.vert_align === 'subscript' ? 'checked' : ''}> 下标</label>
        </div>
        <div class="form-section-title">颜色</div>
        <div class="form-grid">
          <div class="field"><label>字体颜色</label><input type="color" id="fdColor" value="#${normHex(fmt.color)}" style="height:32px;padding:2px;width:100%;border:1px solid #cbd8e8;border-radius:7px;background:#fff"></div>
          <div class="field"><label>突出显示颜色（取消勾选为无）</label><label class="check-row" style="height:32px"><input type="checkbox" id="fdHlOn" ${fmt.highlight ? 'checked' : ''}> <input type="color" id="fdHighlight" value="#${fmt.highlight ? normHex(fmt.highlight) : 'FFF2A8'}" style="height:26px;width:54px;padding:1px;border:1px solid #cbd8e8;border-radius:5px;background:#fff"></label></div>
        </div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="fdOk">应用字符格式</button>`,
      onMount(card) {
        $('#fdOk', card).addEventListener('click', () => {
          restoreSelection();
          const family = $('#fdFamily', card).value;
          const size = parseFloat($('#fdSize', card).value) || curPt;
          if (family) execFormat('fontName', family);
          if (Math.abs(size - curPt) > 0.01) applyFontSizePt(size);
          const applyToggle = (cmd, wanted) => {
            let on = false; try { on = document.queryCommandState(cmd); } catch (_) {}
            if (!!on !== !!wanted) execFormat(cmd);
          };
          restoreSelection();
          applyToggle('bold', $('#fdBold', card).checked);
          applyToggle('italic', $('#fdItalic', card).checked);
          applyToggle('underline', $('#fdUnderline', card).checked);
          applyToggle('strikeThrough', $('#fdStrike', card).checked);
          const sup = $('#fdSuper', card).checked, sub = $('#fdSub', card).checked;
          restoreSelection();
          if (sup) applyToggle('superscript', true); else if (sub) { applyToggle('subscript', true); }
          execFormat('foreColor', $('#fdColor', card).value);
          execFormat('backColor', $('#fdHlOn', card).checked ? $('#fdHighlight', card).value : 'transparent');
          closeModal(); afterEditAction(); toast('字符格式已应用', 'success', 1600);
        });
      },
    });
  }

  // ----------------------- insert: header/footer etc --------------------
  function headerBaseRun() {
    return { ...resolveRunBase(null), size_half_points: 18, color: '5B6A7E' };
  }
  function ensureHFParagraph(el, header) {
    let p = el.querySelector('.doc-para');
    if (!p) {
      el.innerHTML = '';
      p = createEmptyPara(null, headerBaseRun());
      el.appendChild(p);
    }
    return p;
  }
  function focusHeaderFooter(which) {
    if (state.readOnly) return toast('只读保护状态下不能编辑页眉页脚');
    closePalette(); closeTablePop();
    const el = which === 'header' ? dom.pageHeader : dom.pageFooter;
    const p = ensureHFParagraph(el, which === 'header');
    el.focus({ preventScroll: true });
    placeCaretAtStart(p);
    state.lastEditor = el;
    if (dom.canvasScroll) dom.canvasScroll.scrollTo({ top: 0, behavior: 'smooth' });
    toast(`正在编辑${which === 'header' ? '页眉' : '页脚'} · 直接输入即可，单击正文返回`, 'info', 2200);
    markDirty();
    pushHistory();
  }
  function insertPageNumber() {
    if (state.readOnly) return toast('文档处于只读保护状态');
    const p = ensureHFParagraph(dom.pageFooter, false);
    const range = document.createRange();
    range.selectNodeContents(p);
    range.collapse(false);
    const sel = window.getSelection();
    sel.removeAllRanges(); sel.addRange(range);
    state.savedRange = range.cloneRange(); state.lastEditor = dom.pageFooter;
    const prefix = p.textContent.trim() ? '\u2003\u2003' : '';
    document.execCommand('insertText', false, prefix + '第 1 页');
    cleanupPlaceholders();
    refreshNav(); pushHistory(); markDirty(); scheduleStatsRefresh();
    toast('已插入页码文字（连续视图下为静态“第 1 页”）', 'success', 2600);
  }
  function insertPageBreak() {
    if (!editableGuard()) return;
    const { sel, ed } = restoreSelection();
    const p = currentParagraph();
    if (!p || p.closest('.hf-block')) { toast('请将光标放在正文段落中'); return; }
    const top = topLevelBlockIn(p, dom.editor) || p;
    const np = createEmptyPara(null);
    np.dataset.pageBreak = '1';
    np.style.breakBefore = 'page';
    np.classList.add('page-break-para');
    top.insertAdjacentElement('afterend', np);
    placeCaretAtStart(np);
    afterEditAction();
    toast('已插入分页符（保存为下一段的段前分页属性）', 'success', 2200);
  }
  function insertHorizontalRule() {
    if (!editableGuard()) return;
    const p = currentParagraph();
    if (!p || p.closest('.hf-block')) return toast('请将光标放在正文段落中');
    const top = topLevelBlockIn(p, dom.editor) || p;
    const np = createEmptyPara(null, { ...resolveRunBase(null), color: '94A3B8' });
    np.style.textAlign = 'center';
    np.innerHTML = `<span class="run" style="color:#94A3B8">────────────────────────────────</span>`;
    top.insertAdjacentElement('afterend', np);
    placeCaretAtStart(np);
    afterEditAction();
  }
  function insertFootnote() {
    if (!editableGuard()) return;
    const { sel, ed } = restoreSelection();
    if (!ed) return;
    ed.focus({ preventScroll: true });
    const range = sel.getRangeAt(0);
    range.deleteContents();
    const n = $$('.footnote-ref', dom.editor).length + 1;
    const sup = document.createElement('sup');
    sup.className = 'footnote-ref';
    sup.textContent = `[${n}]`;
    range.insertNode(sup);
    const nr = document.createRange();
    nr.setStartAfter(sup); nr.collapse(true);
    sel.removeAllRanges(); sel.addRange(nr);
    state.savedRange = nr.cloneRange();
    afterEditAction();
    toast(`已插入脚注引用 [${n}]；当前 Rust 模型会将其保存为上标文本`, 'info', 3200);
  }
  function insertTOC() {
    if (!editableGuard()) return;
    closePalette(); closeTablePop();
    const headings = [];
    for (const p of $$('.doc-para', dom.editor)) {
      if (p.dataset.toc === '1') continue;
      const lvl = navLevelFor(p);
      if (lvl === null) continue;
      const txt = paragraphDisplayText(p);
      if (txt) headings.push({ lvl, txt });
    }
    if (!headings.length) return toast('文档中还没有标题。请先对段落应用“标题 1/2/3”等样式。', 'info', 3200);
    const base = resolveRunBase(null);
    const fmt = resolveParaFormat(null);
    const frag = document.createDocumentFragment();
    const title = createEmptyPara(null, { ...base, bold: true, size_half_points: 32, color: '17365D' });
    title.dataset.toc = '1';
    title.style.textAlign = 'center';
    title.style.marginBottom = '12pt';
    title.innerHTML = `<span class="run" style="color:#17365D;font-size:16pt;font-weight:700">目　录</span>`;
    frag.appendChild(title);
    for (const h of headings) {
      const p = createEmptyPara(null, base);
      p.dataset.toc = '1';
      p.style.marginLeft = `${h.lvl * 18}pt`;
      p.style.marginBottom = '4pt';
      const dots = ' ' + '·'.repeat(Math.max(4, 34 - h.txt.length - h.lvl * 2)) + ' ';
      const span = document.createElement('span');
      span.className = 'run';
      span.textContent = h.txt;
      if (h.lvl === 0) span.style.fontWeight = '700';
      const page = document.createElement('span');
      page.className = 'run';
      page.style.color = '#64748B';
      page.textContent = dots + (h.lvl + 1);
      p.innerHTML = '';
      p.appendChild(span);
      p.appendChild(page);
      frag.appendChild(p);
    }
    const cur = currentParagraph();
    const top = cur ? topLevelBlockIn(cur, dom.editor) : null;
    if (top && top.parentElement === dom.editor) top.insertAdjacentElement('beforebegin', frag);
    else dom.editor.insertBefore(frag, dom.editor.firstChild);
    ensureBodyParagraphIfEmpty();
    refreshNav(); pushHistory(); markDirty(); scheduleStatsRefresh();
    toast(`已根据 ${headings.length} 个标题生成目录（静态条目，可继续编辑）`, 'success', 2600);
  }
  function openSymbolDialog() {
    if (!editableGuard()) return;
    const symbols = ['¥', '€', '£', '$', '©', '®', '™', '§', '±', '×', '÷', '≠', '≤', '≥', '∞', '→', '←', '↑', '↓', '↔', '•', '◦', '▪', '—', '–', '…', '“', '”', '‘', '’', '《', '》', '【', '】', '（', '）', '、', '。', '，', '；', '：', '？', '！', '℃', '‰', 'α', 'β', 'γ', 'π', 'Σ', 'Ω', '√', '∑', '∫', '≈', '□', '☑', '★', '☆', '✓', '✗', '♥', '☞'];
    openModal({
      title: '插入符号', subtitle: '单击符号插入到光标位置。',
      body: `<div class="symbol-grid">${symbols.map((s) => `<button data-symbol="${escAttr(s)}">${escapeHtml(s)}</button>`).join('')}</div>`,
      footer: `<button class="btn ghost" data-close-modal>关闭</button>`,
      onMount(card) {
        $$('[data-symbol]', card).forEach((b) => b.addEventListener('click', () => {
          const sym = b.dataset.symbol;
          closeModal();
          restoreSelection();
          execFormat('insertText', sym);
          afterEditAction();
        }));
      },
    });
  }

  // ------------------------ info & settings dialogs ---------------------
  function openWordCount() {
    const stats = computeDocStats(buildModelFromDom());
    openModal({
      title: '字数统计', subtitle: '实时统计自当前编辑内容；CJK 字符按字计词，拉丁数字按词计数。',
      body: `<div class="stat-hero"><div class="stat-tile"><b>${stats.words}</b><span>词数</span></div><div class="stat-tile"><b>${stats.characters}</b><span>字符数（不含空白）</span></div><div class="stat-tile"><b>${stats.pages}</b><span>估算页数</span></div></div>
        <div class="stat-table"><div class="stat-line"><span>字符数（含空白）</span><b>${stats.charactersWithSpaces}</b></div><div class="stat-line"><span>段落数</span><b>${stats.paragraphs}</b></div><div class="stat-line"><span>表格数</span><b>${stats.tables}</b></div><div class="stat-line"><span>带级别标题</span><b>${stats.headings}</b></div><div class="stat-line"><span>列表项</span><b>${stats.listItems}</b></div><div class="stat-line"><span>超链接</span><b>${stats.hyperlinks}</b></div><div class="stat-line"><span>图片 / 图表 / OLE</span><b>${stats.images} / ${stats.charts} / ${stats.ole_objects}</b></div><div class="stat-line"><span>脚注 / 尾注 / 批注</span><b>${stats.footnotes} / ${stats.endnotes} / ${stats.comments}</b></div><div class="stat-line"><span>修订条数</span><b>${stats.revisions}</b></div><div class="stat-line"><span>分栏 / 水印</span><b>${stats.columns} 栏 / ${stats.hasWatermark ? '有' : '无'}</b></div><div class="stat-line"><span>统计口径</span><b>wps-word-rs 引擎</b></div></div><div class="modal-note">说明：WPS/Word 的字数口径与页数是基于自身排版引擎的计数，本客户端按文档模型实时估算，可能与原版略有差异。</div>`,
      footer: `<button class="btn primary" data-close-modal>确定</button>`,
    });
  }
  function openAbout() {
    openModal({
      title: '关于 WPS Writer · Rust 重制版', wide: true,
      body: `<div class="about-hero"><div class="brand-mark">W</div><div><h3>WPS Writer <span style="font-weight:500;color:#5b7fb5">Rust Edition</span></h3><p>版本 0.3.0 · 高级富对象模型 · 纯 Rust 文档内核 + 桌面级编辑界面</p></div></div>
        <div class="about-lines">
          <div class="about-line"><span>逆向目标</span><code>WPS Office 12.1.0.30321</code></div>
          <div class="about-line"><span>文档内核</span><code>wps-word-rs · ZIP/Deflate/OPC/OOXML</code></div>
          <div class="about-line"><span>版本</span><code>0.3.0 · 高级富对象模型</code></div>
          <div class="about-line"><span>界面宿主</span><code>Rust std HTTP 服务 + Edge 应用窗口</code></div>
          <div class="about-line"><span>已接入</span><span>DOCX 读写 · 字符/段落/样式/列表/表格/链接/页眉页脚 · <b>图片/图表/OLE/批注/修订/脚注尾注正文/水印/分栏</b></span></div>
          <div class="about-line"><span>边界</span><span>实时多节分页、图片精确裁剪/文字环绕、形状/SmartArt、自动更新域等仍属排版内核增强范围；当前为连续纸张 + 估算页数。</span></div>
        </div>
        <div class="modal-note">界面负责所见即所得交互；每次保存时内容被序列化为 Rust 文档模型并写回标准 DOCX，打开时由 Rust 解析 WPS 生成的 OOXML。静态参考与实测报告见项目 re/REPORT.md。</div>`,
      footer: `<button class="btn primary" data-close-modal>关闭</button>`,
    });
  }
  function openShortcuts() {
    const rows = [
      ['保存文档', 'Ctrl + S'], ['另存为', 'Ctrl + Shift + S'], ['打开文档', 'Ctrl + O'], ['新建文档', 'Ctrl + N'],
      ['撤销 / 重做', 'Ctrl + Z / Ctrl + Y'], ['查找 / 替换', 'Ctrl + F / Ctrl + H'], ['打印或另存 PDF', 'Ctrl + P'],
      ['加粗 / 斜体 / 下划线', 'Ctrl + B / I / U'], ['复制 / 剪切 / 粘贴', 'Ctrl + C / X / V'], ['全选', 'Ctrl + A'],
      ['增大 / 减小字号', 'Ctrl + ] / Ctrl + ['], ['左 / 居 / 右 / 两端对齐', 'Ctrl + L / E / R / J'], ['插入超链接', 'Ctrl + K'],
      ['专注模式', 'Ctrl + Shift + F'], ['缩放 100%', 'Ctrl + 0'], ['关闭面板 / 弹窗', 'Esc'],
    ];
    openModal({
      title: '快捷键速查', subtitle: '常用的 Writer 编辑快捷键。', wide: true,
      body: `<div class="shortcut-grid">${rows.map(([n, k]) => `<div class="shortcut-row"><span>${n}</span><kbd>${k}</kbd></div>`).join('')}</div>`,
      footer: `<button class="btn primary" data-close-modal>知道了</button>`,
    });
  }
  function openSaveAsDialog() {
    const def = state.filename && state.filename !== '未命名文档.docx' ? state.filename.replace(/\.docx$/i, '') + ' - 副本.docx' : '未命名文档.docx';
    openModal({
      title: '另存为', subtitle: '文件将保存到工作区的 saved 目录；同名文件会被覆盖。',
      body: `<div class="field"><label>文件名</label><input type="text" id="saveAsName" value="${escAttr(def)}" autocomplete="off"></div><div class="field-hint">保存目录：<code>${escapeHtml(location.origin)} → saved/</code>（工作区根目录下）</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="saveAsOk">保存</button>`,
      onMount(card) {
        const inp = $('#saveAsName', card);
        inp.focus(); inp.select();
        const submit = async () => { const n = inp.value.trim(); if (!n) return toast('请输入文件名', 'error'); const ok = await performSave(n); if (ok) closeModal(); };
        $('#saveAsOk', card).addEventListener('click', submit);
        inp.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); submit(); } });
      },
    });
  }
  function quitClient() {
    confirmModal('退出客户端', '将停止本地 Rust 文档服务并关闭此 Writer 窗口。未保存的更改不会写入磁盘。', '退出', async () => {
      try { await fetch('/api/shutdown', { method: 'POST' }); } catch (_) {}
      try { window.close(); } catch (_) {}
      setTimeout(() => {
        openModal({ title: '本地服务已停止', body: '<div style="font-size:12.5px;line-height:1.8;color:#45566f">Rust 后端已经退出。若此窗口仍然可见，请直接关闭它；重新启动请运行 <code>wps-word gui</code>。</div>', footer: '<button class="btn primary" data-close-modal>好的</button>' });
      }, 350);
    }, true);
  }
  function toggleProtect() {
    state.readOnly = !state.readOnly;
    dom.editor.contentEditable = state.readOnly ? 'false' : 'true';
    dom.pageHeader.contentEditable = state.readOnly ? 'false' : 'true';
    dom.pageFooter.contentEditable = state.readOnly ? 'false' : 'true';
    dom.editor.classList.toggle('readonly', state.readOnly);
    $('#btnProtect')?.classList.toggle('active', state.readOnly);
    if (state.readOnly) { closePalette(); closeTablePop(); hideMiniToolbar(); }
    toast(state.readOnly ? '已开启只读保护：内容不可编辑，仍可保存与导出' : '已解除只读保护', state.readOnly ? 'info' : 'success', 2200);
  }
  function toggleSpell() {
    state.spellcheck = !state.spellcheck;
    dom.editor.spellcheck = state.spellcheck;
    dom.pageHeader.spellcheck = state.spellcheck;
    dom.pageFooter.spellcheck = state.spellcheck;
    $('#btnSpell')?.classList.toggle('active', state.spellcheck);
    toast(state.spellcheck ? '已开启浏览器拼写检查' : '已关闭拼写检查', 'info', 1600);
  }
  function toggleReadMode(force) {
    const next = force !== undefined ? force : !document.body.classList.contains('read-mode');
    document.body.classList.toggle('read-mode', next);
    if (next) { closePalette(); closeTablePop(); hideMiniToolbar(); if (dom.findPanel) dom.findPanel.hidden = true; }
    $('#btnRead')?.classList.toggle('active', next);
    toast(next ? '已进入阅读模式 · 再次点击“阅读模式”或按 Esc 退出' : '已返回编辑模式', 'info', 1900);
  }
  function toggleFocusMode(force) {
    const next = force !== undefined ? force : !document.body.classList.contains('focus-mode');
    document.body.classList.toggle('focus-mode', next);
    toast(next ? '已进入专注模式 · 按 Esc 或 Ctrl+Shift+F 退出' : '已退出专注模式', 'info', 1800);
  }
  function toggleFullscreen() {
    try {
      if (!document.fullscreenElement) document.documentElement.requestFullscreen?.();
      else document.exitFullscreen?.();
    } catch (_) { toast('浏览器未允许进入全屏', 'error'); }
  }

  // ------------------------------ find/replace --------------------------
  function openFind(focusReplace = false) {
    dom.findPanel.hidden = false;
    setTimeout(() => { (focusReplace ? $('#replaceInput') : $('#findInput'))?.focus(); (focusReplace ? $('#replaceInput') : $('#findInput'))?.select(); }, 20);
  }
  function closeFind() { dom.findPanel.hidden = true; }
  function textPieces() {
    const pieces = [];
    let pos = 0;
    const walker = document.createTreeWalker(dom.editor, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        const p = node.parentElement;
        if (!p) return NodeFilter.FILTER_REJECT;
        if (p.closest('.list-marker')) return NodeFilter.FILTER_REJECT;
        if (!node.nodeValue) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    let n;
    while ((n = walker.nextNode())) {
      const text = n.nodeValue;
      pieces.push({ node: n, start: pos, end: pos + text.length, text });
      pos += text.length;
    }
    return pieces;
  }
  function locatePiece(pieces, index, isEnd) {
    for (const p of pieces) {
      if (isEnd) { if (index > p.start && index <= p.end) return { node: p.node, offset: index - p.start }; }
      else if (index >= p.start && index < p.end) return { node: p.node, offset: index - p.start };
    }
    if (isEnd && pieces.length) { const p = pieces[pieces.length - 1]; return { node: p.node, offset: p.end - p.start }; }
    if (pieces.length) return { node: pieces[0].node, offset: 0 };
    return null;
  }
  function selectionEditableRange() {
    const sel = window.getSelection();
    if (!sel || !sel.rangeCount) return null;
    const range = sel.getRangeAt(0);
    if (editableFromNode(range.commonAncestorContainer) !== dom.editor) return null;
    return range;
  }
  function selectionGlobalIndex(pieces, node, offset, isEnd) {
    for (const p of pieces) if (p.node === node) return p.start + offset;
    // Element container fallback: map to nearest following/preceding text piece.
    let best = isEnd ? 0 : (pieces.length ? pieces[pieces.length - 1].end : 0);
    for (const p of pieces) {
      if (node.contains(p.node)) { if (!isEnd) { best = p.start; break; } else best = p.end; }
    }
    return best;
  }
  function buildFindMatches(query) {
    const pieces = textPieces();
    const full = pieces.map((p) => p.text).join('');
    const matches = [];
    if (!query) return { pieces, matches };
    let idx = 0;
    while (idx <= full.length - query.length) {
      const found = full.indexOf(query, idx);
      if (found < 0) break;
      matches.push({ start: found, end: found + query.length });
      idx = found + Math.max(1, query.length);
    }
    return { pieces, matches };
  }
  function updateFindCount() {
    const c = $('#findCount');
    if (!c) return;
    if (!state.findQuery) { c.textContent = ''; return; }
    c.textContent = state.findMatches.length ? `${Math.max(1, state.findCurrent + 1)} / ${state.findMatches.length} 处` : '0 处';
  }
  function findInDoc(query, backwards = false) {
    state.findQuery = query || '';
    if (!query) { state.findMatches = []; state.findCurrent = -1; updateFindCount(); return false; }
    const { pieces, matches } = buildFindMatches(query);
    state.findMatches = matches;
    if (!matches.length) { state.findCurrent = -1; updateFindCount(); return false; }
    const range = selectionEditableRange();
    let curStart = 0, curEnd = 0;
    if (range) {
      curStart = selectionGlobalIndex(pieces, range.startContainer, range.startOffset, false);
      curEnd = selectionGlobalIndex(pieces, range.endContainer, range.endOffset, true);
      if (range.collapsed) curStart = curEnd = selectionGlobalIndex(pieces, range.endContainer, range.endOffset, false);
    }
    let idx = -1;
    if (backwards) {
      for (let i = matches.length - 1; i >= 0; i--) if (matches[i].start < curStart) { idx = i; break; }
      if (idx < 0) idx = matches.length - 1;
    } else {
      for (let i = 0; i < matches.length; i++) if (matches[i].start >= curEnd) { idx = i; break; }
      if (idx < 0) idx = 0;
    }
    state.findCurrent = idx;
    const m = matches[idx];
    const a = locatePiece(pieces, m.start, false);
    const b = locatePiece(pieces, m.end, true);
    if (a && b) {
      dom.editor.focus({ preventScroll: true });
      const nr = document.createRange();
      try {
        nr.setStart(a.node, a.offset);
        nr.setEnd(b.node, b.offset);
        const sel = window.getSelection();
        sel.removeAllRanges(); sel.addRange(nr);
        state.savedRange = nr.cloneRange(); state.lastEditor = dom.editor;
        const el = a.node.parentElement;
        el?.scrollIntoView({ block: 'center', behavior: 'smooth' });
      } catch (e) { console.warn(e); }
    }
    updateFindCount();
    return true;
  }
  function replaceOne() {
    if (state.readOnly) return toast('文档处于只读保护状态');
    const q = $('#findInput').value;
    const r = $('#replaceInput').value;
    if (!q) return;
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed && sel.toString() === q && editableFromNode(sel.anchorNode) === dom.editor) {
      document.execCommand('insertText', false, r);
      afterEditAction();
      setTimeout(() => findInDoc(q, false), 20);
    } else {
      if (!findInDoc(q, false)) toast('未找到匹配内容', 'info', 1600);
    }
  }
  function replaceAll() {
    if (state.readOnly) return toast('文档处于只读保护状态');
    const q = $('#findInput').value;
    const r = $('#replaceInput').value;
    if (!q) return;
    let n = 0;
    const walker = document.createTreeWalker(dom.editor, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        if (!node.nodeValue || node.parentElement?.closest('.list-marker')) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    const nodes = [];
    let node;
    while ((node = walker.nextNode())) nodes.push(node);
    for (const t of nodes) {
      if (t.nodeValue.includes(q)) {
        const parts = t.nodeValue.split(q);
        n += parts.length - 1;
        t.nodeValue = parts.join(r);
      }
    }
    if (!n) { toast('未找到匹配内容', 'info', 1700); return; }
    markDirty(); refreshListMarkers(); refreshNav(); pushHistory(); scheduleStatsRefresh();
    findInDoc(q, false);
    toast(`已全部替换 ${n} 处`, 'success', 2000);
  }

  // --------------------------- page setup actions -----------------------
  const PAPER_SIZES = {
    A4: { w: 11906, h: 16838 },
    A3: { w: 16838, h: 23811 },
    A5: { w: 8391, h: 11906 },
    B5: { w: 9978, h: 14175 },
    Letter: { w: 12240, h: 15840 },
  };
  const MARGIN_PRESETS = {
    normal: { t: 1440, b: 1440, l: 1800, r: 1800, hd: 851, ft: 992 },
    narrow: { t: 720, b: 720, l: 720, r: 720, hd: 360, ft: 360 },
    moderate: { t: 1440, b: 1440, l: 1080, r: 1080, hd: 720, ft: 720 },
    wide: { t: 1440, b: 1440, l: 2880, r: 2880, hd: 720, ft: 720 },
  };
  function changePaperSize(name) {
    const sz = PAPER_SIZES[name];
    if (!sz) return;
    const page = state.doc.page;
    page.width_twips = page.landscape ? sz.h : sz.w;
    page.height_twips = page.landscape ? sz.w : sz.h;
    applyPageSetup(page);
    markDirty(); pushHistory(); scheduleStatsRefresh();
    toast(`纸张已切换为 ${name}`, 'success', 1600);
  }
  function changeOrientation(mode) {
    const page = state.doc.page;
    let wantLand = page.landscape;
    if (mode === 'landscape') wantLand = true;
    else if (mode === 'portrait') wantLand = false;
    else if (mode === 'toggle') wantLand = !wantLand;
    if (wantLand === page.landscape) { applyPageSetup(page); return; }
    page.landscape = wantLand;
    const t = page.width_twips;
    page.width_twips = page.height_twips;
    page.height_twips = t;
    applyPageSetup(page);
    markDirty(); pushHistory(); scheduleStatsRefresh();
    toast(`纸张方向：${wantLand ? '横向' : '纵向'}`, 'success', 1600);
  }
  function changeMarginPreset(name) {
    const m = MARGIN_PRESETS[name];
    if (!m) return;
    const page = state.doc.page;
    page.margin_top = m.t; page.margin_bottom = m.b; page.margin_left = m.l; page.margin_right = m.r; page.header_distance = m.hd; page.footer_distance = m.ft;
    applyPageSetup(page);
    markDirty(); pushHistory(); scheduleStatsRefresh();
    toast('页边距已更新', 'success', 1500);
  }
  function syncPageControls() {
    if (!state.doc) return;
    const page = state.doc.page;
    const name = paperName(page);
    const ps = $('#paperSize'); if (ps) ps.value = PAPER_SIZES[name] ? name : 'A4';
    const mp = $('#marginPreset'); if (mp) {
      let found = '';
      for (const [k, m] of Object.entries(MARGIN_PRESETS)) if (m.t === page.margin_top && m.b === page.margin_bottom && m.l === page.margin_left && m.r === page.margin_right) { found = k; break; }
      if (found) mp.value = found;
    }
  }

  // ----------------------------- file / API -----------------------------
  async function loadSample(name, initial = false) {
    try {
      const r = await fetch('/api/open_sample', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name }) });
      const j = await r.json();
      if (!j.ok) { toast(j.error || '打开样本失败', 'error', 3600); return false; }
      loadModel(j.doc, j.name);
      if (!initial) toast(`已打开样本：${j.name}`, 'success', 1800);
      return true;
    } catch (e) { toast('打开样本失败：' + e.message, 'error', 3600); return false; }
  }
  async function openSampleDialog() {
    closePalette(); closeTablePop();
    let samples = [];
    try { const r = await fetch('/api/samples'); const j = await r.json(); if (j.ok) samples = j.samples || []; } catch (_) {}
    openModal({
      title: '打开文档', subtitle: '选择工作区 samples 中的 DOCX，或从本机打开其他 .docx 文件。', wide: true,
      body: `<div class="dropzone" id="dropzone"><strong>从本机选择 DOCX 文件</strong><span>单击浏览文件 · 由 Rust 引擎安全解析 OPC / WordprocessingML</span></div>
        <div class="form-section-title">工作区样本</div>
        <div class="sample-list">${samples.length ? samples.map((s) => `<button class="sample-item" data-sample="${escAttr(s.name)}"><span class="sample-icon">W</span><span class="sample-meta"><strong>${escapeHtml(s.title || s.name)}</strong><span>${escapeHtml(s.name)} · ${(s.size / 1024).toFixed(1)} KB</span></span><span class="sample-arrow">›</span></button>`).join('') : '<div class="nav-empty">samples 目录中没有 DOCX 文件。</div>'}</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button>`,
      onMount(card) {
        $('#dropzone', card).addEventListener('click', () => dom.fileInput.click());
        $$('.sample-item', card).forEach((b) => b.addEventListener('click', () => { closeModal(); loadSample(b.dataset.sample); }));
      },
    });
  }
  async function openLocalFile(file) {
    if (!file) return;
    if (!/\.docx$/i.test(file.name)) { toast('请选择 .docx 文档', 'error'); return; }
    try {
      const buf = await file.arrayBuffer();
      const r = await fetch('/api/open', { method: 'POST', headers: { 'X-Filename': encodeURIComponent(file.name) }, body: buf });
      const j = await r.json();
      if (!j.ok) { toast(j.error || '无法解析该 DOCX', 'error', 4200); return; }
      closeModal();
      loadModel(j.doc, j.name);
      toast(`已打开本机文档：${j.name}`, 'success', 1900);
    } catch (e) { toast('打开失败：' + e.message, 'error', 3800); }
  }
  async function newDocument(force = false) {
    if (!force && state.dirty && !confirm('当前文档有未保存的更改，确定新建空白文档？')) return;
    try {
      const r = await fetch('/api/new');
      const j = await r.json();
      if (!j.ok) { toast(j.error || '新建失败', 'error'); return; }
      loadModel(j.doc, '未命名文档.docx');
      toast('已新建空白文档', 'success', 1600);
    } catch (e) { toast('新建失败：' + e.message, 'error'); }
  }
  async function performSave(name = state.filename) {
    if (!state.doc) return false;
    try {
      const s = $('#saveState'); if (s) s.textContent = '正在保存…';
      const doc = buildModelFromDom();
      const r = await fetch('/api/save', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name, doc }) });
      const j = await r.json();
      if (!j.ok) { toast(j.error || '保存失败', 'error', 4200); const s2 = $('#saveState'); if (s2) s2.textContent = '保存失败'; return false; }
      state.doc = doc;
      state.filename = j.name;
      updateDocTitle();
      const now = new Date();
      const hh = String(now.getHours()).padStart(2, '0'), mm = String(now.getMinutes()).padStart(2, '0');
      setClean(`已保存 ${hh}:${mm}`);
      toast(`已保存：${j.path} · ${j.bytes} bytes`, 'success', 3200);
      return true;
    } catch (e) { toast('保存失败：' + e.message, 'error', 4200); return false; }
  }
  function triggerDownload(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = filename;
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
  }
  async function exportDocument(format) {
    try {
      const doc = buildModelFromDom();
      if (format === 'docx') {
        const r = await fetch('/api/build', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name: state.filename, doc }) });
        if (!r.ok) throw new Error('HTTP ' + r.status);
        const blob = await r.blob();
        const name = state.filename.replace(/\.docx$/i, '') + '.docx';
        triggerDownload(blob, name);
        toast(`已下载 DOCX：${name}`, 'success', 2200);
        return;
      }
      const r = await fetch('/api/export', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ format, name: state.filename, doc }) });
      const j = await r.json();
      if (!j.ok) { toast(j.error || '导出失败', 'error', 3600); return; }
      const ext = j.extension;
      const mime = ext === 'html' ? 'text/html;charset=utf-8' : ext === 'md' ? 'text/markdown;charset=utf-8' : ext === 'json' ? 'application/json;charset=utf-8' : 'text/plain;charset=utf-8';
      triggerDownload(new Blob([j.content], { type: mime }), j.name);
      toast(`已导出 ${j.name}`, 'success', 2200);
    } catch (e) { toast('导出失败：' + e.message, 'error', 3800); }
  }

  function cleanupPlaceholders() {
    for (const p of $$('.doc-para', dom.editor)) {
      const meaningfulNode = (n) => {
        if (n.nodeType === 1) return !n.classList.contains('placeholder') && !n.classList.contains('list-marker') && n.tagName !== 'BR';
        if (n.nodeType === 3) return (n.nodeValue || '').replace(/\u200B/g, '').replace(/\u00A0/g, '').length > 0;
        return false;
      };
      let meaningful = Array.from(p.childNodes).some(meaningfulNode);
      if (meaningful) {
        // Chrome leaves a sentinel <br> at the end of edited paragraphs. It is a caret
        // affordance, not document content: drop trailing breaks and placeholders.
        p.querySelectorAll('br.placeholder').forEach((br) => br.remove());
        let last = p.lastChild;
        while (last) {
          if (last.nodeType === 1 && last.tagName === 'BR') { const prev = last.previousSibling; last.remove(); last = prev; continue; }
          if (last.nodeType === 3 && (last.nodeValue || '').replace(/\u200B/g, '') === '') { const prev = last.previousSibling; last.remove(); last = prev; continue; }
          break;
        }
      } else {
        // Empty (or list-marker-only) paragraph: keep exactly one caret placeholder.
        const breaks = Array.from(p.children).filter((c) => c.tagName === 'BR');
        const placeholders = breaks.filter((b) => b.classList.contains('placeholder'));
        if (breaks.length === 0) {
          const br = document.createElement('br'); br.className = 'placeholder'; p.appendChild(br);
        } else {
          // Prefer a single placeholder break; remove duplicates left by Enter.
          let kept = false;
          for (const br of breaks) {
            if (!kept && (br.classList.contains('placeholder') || placeholders.length === 0)) { br.className = 'placeholder'; kept = true; }
            else br.remove();
          }
        }
      }
    }
  }
  function paragraphHasMeaningfulContent(p) {
    const txt = (p.textContent || '').replace(/\u200B/g, '').replace(/\u00A0/g, '');
    if (txt.length > 0) return true;
    return !!p.querySelector('.run:not(:empty), img, table');
  }
  function isCaretAtParagraphEnd(p, range) {
    try {
      const probe = document.createRange();
      probe.setStart(range.endContainer, range.endOffset);
      probe.setEnd(p, p.childNodes.length);
      let rest = probe.toString().replace(/[\u200B\u00A0]/g, '').trim();
      if (rest.length) return false;
      // Ensure no meaningful element (e.g. image) lies after the caret.
      const frag = probe.cloneContents();
      const stray = frag.querySelector ? frag.querySelector('img, table, .run:not(:empty)') : null;
      return !stray;
    } catch (_) { return false; }
  }
  function handleEnterAtParagraphEnd(e) {
    const sel = window.getSelection();
    if (!sel || !sel.rangeCount) return false;
    const range = sel.getRangeAt(0);
    if (!range.collapsed) return false;
    if (editableFromNode(range.startContainer) !== dom.editor) return false;
    let el = range.startContainer.nodeType === 3 ? range.startContainer.parentElement : range.startContainer;
    const p = el && el.closest ? el.closest('.doc-para') : null;
    if (!p || p.closest('.hf-block') || p.closest('td')) return false;
    if (topLevelBlockIn(p, dom.editor) !== p) return false;
    if (!isCaretAtParagraphEnd(p, range)) return false;

    e.preventDefault();
    let targetStyle = null;
    let copyPara = true;
    if (p.dataset.listKind) {
      targetStyle = p.dataset.styleId || null;
    } else {
      const curStyle = p.dataset.styleId || null;
      const styleObj = curStyle ? findParaStyle(curStyle) : null;
      const next = styleObj && styleObj.next_style ? styleObj.next_style : curStyle;
      targetStyle = next;
      copyPara = (next || null) === (curStyle || null);
    }
    const np = createEmptyPara(targetStyle);
    if (copyPara) {
      // Keep explicit paragraph formatting (alignment, indents, spacing, background).
      for (const prop of ['textAlign', 'marginLeft', 'marginRight', 'marginTop', 'marginBottom', 'textIndent', 'lineHeight', 'backgroundColor']) {
        if (p.style[prop]) np.style[prop] = p.style[prop];
      }
      if (p.dataset.lineRule) np.dataset.lineRule = p.dataset.lineRule;
      if (p.dataset.shading) np.dataset.shading = p.dataset.shading;
    }
    if (p.dataset.listKind) {
      np.dataset.listKind = normalizeListKind(p.dataset.listKind);
      np.dataset.listLevel = p.dataset.listLevel || '0';
      np.classList.add('list-item');
    }
    p.insertAdjacentElement('afterend', np);
    refreshListMarkers();
    placeCaretAtStart(np);
    state.lastEditor = dom.editor;
    markDirty();
    pushHistory();
    refreshNav();
    scheduleStatsRefresh();
    updateToolbarState();
    return true;
  }
  function loadModel(doc, name) {
    doc.footnotes = doc.footnotes || [];
    doc.endnotes = doc.endnotes || [];
    doc.comments = doc.comments || [];
    doc.media = doc.media || [];
    if (doc.page) {
      if (!doc.page.columns) doc.page.columns = 1;
      if (doc.page.column_space_twips === undefined) doc.page.column_space_twips = 425;
      if (doc.page.column_separator === undefined) doc.page.column_separator = false;
      if (doc.page.watermark === undefined) doc.page.watermark = null;
    }
    state.doc = doc;
    state.filename = name || '未命名文档.docx';
    state.readOnly = false;
    state.spellcheck = false;
    state.painter = null;
    state.savedRange = null;
    state.lastEditor = dom.editor;
    state.trackChanges = !!doc.track_changes;
    state.revCounter = 5000;
    $('#btnTrack')?.classList.toggle('active', state.trackChanges);
    state.findQuery = ''; state.findMatches = []; state.findCurrent = -1;
    document.body.classList.remove('read-mode', 'focus-mode');
    dom.editor.contentEditable = 'true';
    dom.pageHeader.contentEditable = 'true';
    dom.pageFooter.contentEditable = 'true';
    dom.editor.classList.remove('readonly');
    dom.editor.spellcheck = false; dom.pageHeader.spellcheck = false; dom.pageFooter.spellcheck = false;
    $('#btnProtect')?.classList.remove('active');
    $('#btnSpell')?.classList.remove('active');
    $('#btnRead')?.classList.remove('active');
    $('#btnPainter')?.classList.remove('active');
    closeModal(); closePalette(); closeTablePop(); hideMiniToolbar(); closeFind();
    const counter = { n: 0 };
    dom.editor.innerHTML = renderBlocks(doc.blocks || [], counter);
    dom.pageHeader.innerHTML = (doc.header && doc.header.length) ? renderBlocks(doc.header, { n: 0 }) : '';
    dom.pageFooter.innerHTML = (doc.footer && doc.footer.length) ? renderBlocks(doc.footer, { n: 0 }) : '';
    ensureBodyParagraphIfEmpty();
    cleanupPlaceholders();
    setZoom(100);
    applyPageSetup(doc.page);
    syncPageControls();
    $('#btnNav')?.classList.toggle('active', state.navVisible);
    $('#btnRuler')?.classList.toggle('active', state.rulerVisible);
    refreshListMarkers();
    refreshStyleGallery();
    refreshNav();
    state.history = [];
    state.historyIndex = -1;
    resetHistory();
    setClean('本地模式');
    updateDocTitle();
    updateToolbarState();
    refreshDerived();
    if (dom.canvasScroll) dom.canvasScroll.scrollTop = 0;
  }

  // --------------------------- copy / painter ---------------------------
  function applyPainterAtSelection() {
    const fmt = state.painter;
    if (!fmt) return;
    const { sel, ed } = restoreSelection();
    if (!ed || !sel || !sel.rangeCount || sel.isCollapsed) return;
    const setState = (cmd, wanted) => {
      let on = false; try { on = document.queryCommandState(cmd); } catch (_) {}
      if (!!on !== !!wanted) execFormat(cmd);
    };
    restoreSelection();
    execFormat('fontName', fmt.font_east_asia || fmt.font_ascii);
    applyFontSizePt(fmt.size_half_points / 2);
    restoreSelection();
    setState('bold', fmt.bold); setState('italic', fmt.italic); setState('underline', fmt.underline); setState('strikeThrough', fmt.strike);
    restoreSelection();
    if (fmt.vert_align === 'superscript') setState('superscript', true); else if (fmt.vert_align === 'subscript') setState('subscript', true);
    execFormat('foreColor', '#' + fmt.color);
    execFormat('backColor', fmt.highlight ? '#' + fmt.highlight : 'transparent');
    state.painter = null;
    $('#btnPainter')?.classList.remove('active');
    afterEditAction();
    toast('格式刷已应用到所选文本', 'success', 1500);
  }
  function updateMiniToolbar() {
    const tb = dom.miniToolbar;
    if (!tb) return;
    if (state.readOnly || !dom.modalRoot.hidden || dom.palette) { tb.hidden = true; return; }
    const sel = window.getSelection();
    if (!sel || !sel.rangeCount || sel.isCollapsed) { tb.hidden = true; return; }
    const range = sel.getRangeAt(0);
    const ed = editableFromNode(range.commonAncestorContainer);
    if (!ed) { tb.hidden = true; return; }
    let rect;
    try { rect = range.getBoundingClientRect(); } catch (_) { tb.hidden = true; return; }
    if (!rect || (!rect.width && !rect.height)) { tb.hidden = true; return; }
    const ws = dom.workspace.getBoundingClientRect();
    if (rect.bottom < ws.top + 4 || rect.top > ws.bottom - 4) { tb.hidden = true; return; }
    tb.hidden = false;
    const tw = tb.offsetWidth || 240;
    let left = rect.left + rect.width / 2 - ws.left - tw / 2;
    left = clamp(left, 8, Math.max(8, ws.width - tw - 8));
    let top = rect.top - ws.top - 43;
    if (top < 4) top = rect.bottom - ws.top + 9;
    tb.style.left = left + 'px';
    tb.style.top = top + 'px';
  }
  function hideMiniToolbar() { if (dom.miniToolbar) dom.miniToolbar.hidden = true; }

  // ------------------------------ commands ------------------------------
  // --------------------- advanced rich-object authoring ------------------
  function plainParagraphBlock(text, fmtOverride = null, paraOverride = null) {
    const fmt = clone(fmtOverride || state.doc.default_run);
    const para = clone(paraOverride || state.doc.default_para);
    return { type: 'paragraph', style_id: null, format: para, inlines: text ? [{ type: 'run', text, format: fmt, style_id: null }] : [] };
  }
  function inlinePlainText(i) {
    if (!i) return '';
    if (i.type === 'run') return i.text || '';
    if (i.type === 'hyperlink') return (i.runs || []).map((r) => r.text).join('');
    if (i.type === 'change') return (i.runs || []).map((r) => r.text).join('');
    if (i.type === 'footnote_reference' || i.type === 'endnote_reference') return `[${i.id}]`;
    return '';
  }
  function blocksPlainText(blocks) {
    return (blocks || []).map((b) => {
      if (b.type === 'paragraph') return (b.inlines || []).map(inlinePlainText).join('');
      if (b.type === 'table') return (b.rows || []).map((r) => (r.cells || []).map((c) => blocksPlainText(c.blocks)).join('\t')).join('\n');
      return '';
    }).join('\n');
  }
  function noteArray(kind) {
    if (kind === 'endnote') { state.doc.endnotes = state.doc.endnotes || []; return state.doc.endnotes; }
    state.doc.footnotes = state.doc.footnotes || []; return state.doc.footnotes;
  }
  function afterRichInsert() {
    markDirty();
    refreshListMarkers();
    refreshNav();
    pushHistory();
    scheduleStatsRefresh();
    updateToolbarState();
  }
  function insertInlineElement(node) {
    const { sel, ed } = restoreSelection();
    if (!ed || !sel || !sel.rangeCount) return false;
    ed.focus({ preventScroll: true });
    let range = sel.getRangeAt(0);
    // Ensure the caret lives in a paragraph; if the editor is empty, its placeholder paragraph is used.
    let p = range.startContainer.nodeType === 3 ? range.startContainer.parentElement.closest('.doc-para') : (range.startContainer.closest ? range.startContainer.closest('.doc-para') : null);
    if (!p && ed === dom.editor) {
      ensureBodyParagraphIfEmpty();
      const np = dom.editor.querySelector('.doc-para');
      if (np) { range = document.createRange(); range.selectNodeContents(np); range.collapse(false); sel.removeAllRanges(); sel.addRange(range); p = np; }
    }
    range.deleteContents();
    range.insertNode(node);
    const nr = document.createRange();
    nr.setStartAfter(node);
    nr.collapse(true);
    sel.removeAllRanges();
    sel.addRange(nr);
    state.savedRange = nr.cloneRange();
    state.lastEditor = ed;
    return true;
  }
  function openNoteDialog(kind) {
    if (!editableGuard()) return;
    const isEnd = kind === 'endnote';
    closePalette(); closeTablePop();
    // Persist the current caret before the modal takes focus.
    const selNow = window.getSelection();
    if (selNow && selNow.rangeCount && editableFromNode(selNow.anchorNode)) state.savedRange = selNow.getRangeAt(0).cloneRange();
    openModal({
      title: isEnd ? '插入尾注' : '插入脚注', subtitle: '引用标记插入到正文；正文内容保存在独立的 word/' + (isEnd ? 'endnotes' : 'footnotes') + '.xml 部件中。',
      body: `<div class="field"><label>${isEnd ? '尾注' : '脚注'}正文</label><textarea id="noteInput" placeholder="输入${isEnd ? '尾注' : '脚注'}内容，可包含多行…"></textarea></div><div class="modal-note">创建后单击正文中的上标编号即可再次编辑${isEnd ? '尾注' : '脚注'}正文；保存时写回标准 OOXML 部件。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="noteOk">插入${isEnd ? '尾注' : '脚注'}</button>`,
      onMount(card) {
        const ta = $('#noteInput', card);
        ta.focus();
        $('#noteOk', card).addEventListener('click', () => {
          const text = ta.value.trim();
          if (!text) return toast('请输入' + (isEnd ? '尾注' : '脚注') + '正文', 'error', 1700);
          const arr = noteArray(kind);
          const id = Math.max(1, ...arr.map((n) => n.id || 0)) + 1;
          const fmt = { ...clone(state.doc.default_run), size_half_points: 18 };
          const blocks = text.split(/\r?\n/).map((line) => plainParagraphBlock(line, fmt));
          arr.push({ id, blocks });
          restoreSelection();
          const sup = document.createElement('sup');
          sup.className = isEnd ? 'endnote-ref' : 'footnote-ref';
          sup.contentEditable = 'false';
          sup.dataset[isEnd ? 'endnoteId' : 'footnoteId'] = String(id);
          sup.title = `${isEnd ? '尾注' : '脚注'} ${id}：${text.slice(0, 80)}`;
          sup.textContent = `[${id}]`;
          const ok = insertInlineElement(sup);
          closeModal();
          if (!ok) { arr.pop(); return toast('请先在正文中放置光标', 'error'); }
          afterRichInsert();
          toast(`已插入${isEnd ? '尾注' : '脚注'} [${id}] 及正文（${text.length} 字）`, 'success', 2200);
        });
      },
    });
  }
  function editNoteDialog(kind, id) {
    const isEnd = kind === 'endnote';
    const arr = noteArray(kind);
    const note = arr.find((n) => n.id === id);
    if (!note) return toast('未找到对应的' + (isEnd ? '尾注' : '脚注') + '正文', 'info');
    openModal({
      title: `编辑${isEnd ? '尾注' : '脚注'} #${id}`, subtitle: `该正文来自 word/${isEnd ? 'endnotes' : 'footnotes'}.xml 的语义对象。`,
      body: `<div class="field"><label>${isEnd ? '尾注' : '脚注'}正文</label><textarea id="noteEditInput" style="min-height:120px">${escapeHtml(blocksPlainText(note.blocks))}</textarea></div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="noteEditOk">保存正文</button>`,
      onMount(card) {
        const ta = $('#noteEditInput', card); ta.focus();
        $('#noteEditOk', card).addEventListener('click', () => {
          const text = ta.value.trim();
          if (!text) return toast('正文不能为空', 'error');
          note.blocks = text.split(/\r?\n/).map((line) => plainParagraphBlock(line, { ...clone(state.doc.default_run), size_half_points: 18 }));
          $$(`sup[data-${isEnd ? 'endnote-id' : 'footnote-id'}="${id}"]`, dom.editor).forEach((el) => { el.title = `${isEnd ? '尾注' : '脚注'} ${id}：${text.slice(0, 80)}`; });
          closeModal(); markDirty(); pushHistory(); scheduleStatsRefresh(); refreshNav();
          toast(`${isEnd ? '尾注' : '脚注'} #${id} 正文已更新`, 'success', 1700);
        });
      },
    });
  }
  function openCommentDialog(editId = null) {
    if (editId === null && !editableGuard()) return;
    closePalette(); closeTablePop();
    let existing = editId !== null ? (state.doc.comments || []).find((c) => c.id === editId) : null;
    if (editId !== null && !existing) return toast('未找到该批注', 'info');
    if (editId === null) {
      const selNow = window.getSelection();
      if (selNow && selNow.rangeCount && editableFromNode(selNow.anchorNode)) state.savedRange = selNow.getRangeAt(0).cloneRange();
    }
    const author = existing?.author || '小码酱';
    const initials = existing?.initials || (author === '小码酱' ? 'XMJ' : author.slice(0, 2).toUpperCase());
    const text = existing ? blocksPlainText(existing.blocks) : '';
    openModal({
      title: existing ? `编辑批注 #${existing.id}` : '新建批注', subtitle: '批注正文与作者信息写入 word/comments.xml，正文中以批注标记锚定。',
      body: `<div class="form-grid"><div class="field"><label>作者</label><input type="text" id="cmAuthor" value="${escAttr(author)}"></div><div class="field"><label>缩写</label><input type="text" id="cmInitials" value="${escAttr(initials)}" maxlength="6"></div></div><div class="field" style="margin-top:12px"><label>批注内容</label><textarea id="cmText" placeholder="输入审阅意见…">${escapeHtml(text)}</textarea></div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="cmOk">${existing ? '保存批注' : '添加批注'}</button>`,
      onMount(card) {
        const ta = $('#cmText', card); ta.focus();
        $('#cmOk', card).addEventListener('click', () => {
          const body = ta.value.trim();
          if (!body) return toast('请输入批注内容', 'error', 1700);
          const a = $('#cmAuthor', card).value.trim() || '小码酱';
          const ini = $('#cmInitials', card).value.trim() || a.slice(0, 2).toUpperCase();
          state.doc.comments = state.doc.comments || [];
          if (existing) {
            existing.author = a; existing.initials = ini;
            existing.blocks = body.split(/\r?\n/).map((line) => plainParagraphBlock(line, { ...clone(state.doc.default_run), size_half_points: 18 }));
            $$(`.comment-ref[data-comment-id="${existing.id}"]`, dom.editor).forEach((el) => { el.title = `批注 ${existing.id} · ${a}：${body.slice(0, 80)}`; });
            closeModal(); markDirty(); pushHistory(); scheduleStatsRefresh(); refreshNav();
            toast(`批注 #${existing.id} 已更新`, 'success', 1700);
            return;
          }
          const id = Math.max(0, ...state.doc.comments.map((c) => c.id || 0)) + 1;
          const date = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');
          state.doc.comments.push({ id, author: a, initials: ini, date, blocks: body.split(/\r?\n/).map((line) => plainParagraphBlock(line, { ...clone(state.doc.default_run), size_half_points: 18 })) });
          restoreSelection();
          const sel = window.getSelection();
          if (sel && sel.rangeCount) {
            let range = sel.getRangeAt(0);
            const ed = editableFromNode(range.commonAncestorContainer) || state.lastEditor;
            if (ed) {
              ed.focus({ preventScroll: true });
              if (!range.collapsed) {
                try {
                  const p1 = (range.startContainer.nodeType === 3 ? range.startContainer.parentElement : range.startContainer).closest?.('.doc-para');
                  const p2 = (range.endContainer.nodeType === 3 ? range.endContainer.parentElement : range.endContainer).closest?.('.doc-para');
                  if (p1 && p1 === p2) {
                    const span = document.createElement('span');
                    span.className = 'comment-anchor'; span.dataset.commentId = String(id);
                    const frag = range.extractContents(); span.appendChild(frag); range.insertNode(span);
                    range = document.createRange(); range.setStartAfter(span); range.collapse(true);
                  } else { range.collapse(false); }
                } catch (_) { range.collapse(false); }
              }
              const sup = document.createElement('sup');
              sup.className = 'comment-ref'; sup.contentEditable = 'false'; sup.dataset.commentId = String(id);
              sup.title = `批注 ${id} · ${a}：${body.slice(0, 80)}`; sup.textContent = `[批注${id}]`;
              range.insertNode(sup);
              const nr = document.createRange(); nr.setStartAfter(sup); nr.collapse(true);
              sel.removeAllRanges(); sel.addRange(nr); state.savedRange = nr.cloneRange(); state.lastEditor = ed;
              closeModal(); afterRichInsert();
              toast(`已添加批注 #${id}`, 'success', 1900);
            } else { state.doc.comments.pop(); closeModal(); toast('请先在正文中选择要批注的内容', 'error', 1900); }
          } else { state.doc.comments.pop(); closeModal(); toast('请先在正文中选择要批注的内容', 'error', 1900); }
        });
      },
    });
  }
  function toggleTrackChanges() {
    state.trackChanges = !state.trackChanges;
    state.doc.track_changes = state.trackChanges;
    const b = $('#btnTrack'); if (b) b.classList.toggle('active', state.trackChanges);
    markDirty(); pushHistory();
    toast(state.trackChanges ? '修订模式已开启：新键入的文字会记录为插入修订（作者：小码酱）' : '修订模式已关闭', state.trackChanges ? 'info' : 'success', 2500);
  }
  function trackedInsertText(text) {
    const { sel, ed } = restoreSelection();
    if (!sel || !ed || !sel.rangeCount || ed !== dom.editor) return false;
    const range = sel.getRangeAt(0);
    let ins = null;
    let n = range.startContainer;
    let el = n.nodeType === 3 ? n.parentElement : n;
    if (el && el.closest) ins = el.closest('ins.track-insert');
    if (!ins) {
      if (!range.collapsed) range.deleteContents();
      ins = document.createElement('ins');
      ins.className = 'track-change track-insert';
      ins.dataset.revId = String(++state.revCounter);
      ins.dataset.revAuthor = '小码酱';
      ins.dataset.revDate = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');
      ins.dataset.revKind = 'insertion';
      const tn = document.createTextNode(text);
      ins.appendChild(tn);
      range.insertNode(ins);
      const nr = document.createRange(); nr.setStart(tn, tn.nodeValue.length); nr.collapse(true);
      sel.removeAllRanges(); sel.addRange(nr); state.savedRange = nr.cloneRange(); state.lastEditor = dom.editor;
    } else {
      range.deleteContents();
      const tn = document.createTextNode(text);
      range.insertNode(tn);
      const nr = document.createRange(); nr.setStart(tn, tn.nodeValue.length); nr.collapse(true);
      sel.removeAllRanges(); sel.addRange(nr); state.savedRange = nr.cloneRange();
    }
    markDirty(); refreshListMarkers(); scheduleHistorySnapshot(); scheduleStatsRefresh(); updateToolbarState();
    return true;
  }
  function mimeForExtJs(ext) {
    const m = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', bmp: 'image/bmp', webp: 'image/webp', svg: 'image/svg+xml', tif: 'image/tiff', tiff: 'image/tiff' };
    return m[ext] || 'image/png';
  }
  function pickImageAndInsert() {
    if (!editableGuard()) return;
    closePalette(); closeTablePop();
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/png,image/jpeg,image/gif,image/webp,image/svg+xml,image/bmp';
    input.style.display = 'none';
    document.body.appendChild(input);
    input.addEventListener('change', async () => {
      const file = input.files && input.files[0];
      input.remove();
      if (!file) return;
      if (file.size > 12 * 1024 * 1024) return toast('图片超过 12 MB，示例客户端仅保留合理的本地体积', 'error', 2800);
      try {
        const buf = await file.arrayBuffer();
        const bytes = Array.from(new Uint8Array(buf));
        const ext = (file.name.split('.').pop() || 'png').toLowerCase();
        let ct = file.type || mimeForExtJs(ext);
        if (ct === 'application/octet-stream') ct = mimeForExtJs(ext);
        let base = file.name.replace(/[^\w.\-\u4e00-\u9fff]/g, '_');
        if (!base.includes('.')) base += '.' + ext;
        let id = 'gui_' + Date.now().toString(36) + '_' + Math.floor(Math.random() * 1e6).toString(36);
        while (findMedia(id)) id += 'x';
        const asset = { id, filename: base, content_type: ct, data: bytes };
        state.doc.media.push(asset);
        const dataUrl = mediaDataUrl(asset);
        const img = new Image();
        const loaded = await new Promise((resolve) => { img.onload = () => resolve(true); img.onerror = () => resolve(false); img.src = dataUrl; });
        let w = loaded && img.naturalWidth ? img.naturalWidth : 420;
        let h = loaded && img.naturalHeight ? img.naturalHeight : 240;
        const maxW = Math.max(240, (state.doc.page.width_twips - state.doc.page.margin_left - state.doc.page.margin_right) / 15);
        if (w > maxW) { h = Math.round(h * maxW / w); w = Math.round(maxW); }
        const im = { media_id: id, name: file.name, alt: file.name, width_emu: Math.round(w * 9525), height_emu: Math.round(h * 9525) };
        const tpl = document.createElement('template');
        tpl.innerHTML = renderImage(im);
        const node = tpl.content.firstElementChild;
        if (!insertInlineElement(node)) { state.doc.media.pop(); return toast('请先在正文段落中放置光标', 'error'); }
        afterRichInsert();
        toast(`已插入图片 ${file.name} · ${w}×${h}px · ${(file.size / 1024).toFixed(1)} KB`, 'success', 2400);
      } catch (e) { toast('读取图片失败：' + e.message, 'error', 2600); }
    });
    input.click();
  }
  function openChartDialog(existingEl = null, prefill = null) {
    if (!existingEl && !editableGuard()) return;
    closePalette(); closeTablePop();
    let ch = prefill;
    if (!ch && existingEl) { try { ch = JSON.parse(existingEl.dataset.chart || '{}'); } catch (_) { ch = null; } }
    const kinds = [['column', '柱形图'], ['bar', '条形图'], ['line', '折线图'], ['pie', '饼图'], ['scatter', '散点图'], ['area', '面积图']];
    const kind = ch?.kind || 'column';
    const cats = (ch?.categories || ['一季度', '二季度', '三季度', '四季度']).join(', ');
    const seriesText = (ch?.series?.length ? ch.series : [{ name: '系列 1', values: [12, 19, 15, 24] }, { name: '系列 2', values: [8, 14, 17, 20] }]).map((s) => `${s.name}: ${s.values.join(', ')}`).join('\n');
    openModal({
      title: existingEl ? '编辑图表' : '插入图表', subtitle: '结构化数据写入 DrawingML chart 部件（word/charts/chartN.xml）；界面实时渲染 SVG。',
      body: `<div class="form-grid"><div class="field"><label>图表标题</label><input type="text" id="chTitle" value="${escAttr(ch?.title || '季度销售额（万元）')}"></div><div class="field"><label>图表类型</label><select id="chKind">${kinds.map(([v, l]) => `<option value="${v}" ${v === kind ? 'selected' : ''}>${l}</option>`).join('')}</select></div></div><div class="field" style="margin-top:12px"><label>分类（逗号或顿号分隔）</label><input type="text" id="chCats" value="${escAttr(cats)}"></div><div class="field"><label>数据系列（每行：系列名: 数值1, 数值2, …）</label><textarea id="chSeries" style="min-height:92px">${escapeHtml(seriesText)}</textarea></div><div class="modal-note">支持柱形、条形、折线、饼图、散点与面积图。编辑已有图表后保存会重写对应图表部件。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="chOk">${existingEl ? '应用图表' : '插入图表'}</button>`,
      onMount(card) {
        $('#chOk', card).addEventListener('click', () => {
          const title = $('#chTitle', card).value.trim();
          const k = $('#chKind', card).value;
          const categories = $('#chCats', card).value.split(/[,，、\n]/).map((s) => s.trim()).filter(Boolean);
          const series = [];
          $('#chSeries', card).value.split(/\r?\n/).forEach((line, idx) => {
            const t = line.trim(); if (!t) return;
            let name = `系列 ${idx + 1}`, raw = t;
            const m = t.match(/^([^:：]+)[:：](.*)$/);
            if (m) { name = m[1].trim(); raw = m[2]; }
            const values = raw.split(/[,，\s]+/).map((v) => parseFloat(v)).filter((v) => Number.isFinite(v));
            if (values.length) series.push({ name, values });
          });
          if (!series.length) return toast('至少需要一个有效的数据系列', 'error', 1800);
          const chart = { id: ch?.id || ('chart-' + Date.now().toString(36)), title, kind: k, categories, series, width_emu: ch?.width_emu || 5029200, height_emu: ch?.height_emu || 3048000 };
          closeModal();
          if (existingEl && existingEl.isConnected) {
            const tpl = document.createElement('template'); tpl.innerHTML = renderChart(chart);
            existingEl.replaceWith(tpl.content.firstElementChild);
            afterRichInsert();
            toast('图表数据已更新', 'success', 1700);
          } else {
            const tpl = document.createElement('template'); tpl.innerHTML = renderChart(chart);
            if (!insertInlineElement(tpl.content.firstElementChild)) return toast('请先在正文中放置光标', 'error');
            afterRichInsert();
            toast(`已插入${kinds.find((x) => x[0] === k)?.[1] || '图表'} · ${series.length} 个系列`, 'success', 2000);
          }
        });
      },
    });
  }
  function openOleDialog(existingEl = null) {
    if (!existingEl && !editableGuard()) return;
    closePalette(); closeTablePop();
    let existing = null;
    if (existingEl) { try { existing = JSON.parse(existingEl.dataset.ole || '{}'); } catch (_) {} }
    openModal({
      title: existingEl ? 'OLE 对象信息' : '插入 OLE 对象', subtitle: '二进制写入 word/embeddings/oleObjectN.bin，并用 VML/OLEObject 关系引用；模型保留原始字节与 ProgID。',
      body: `<div class="form-grid"><div class="field"><label>显示名称</label><input type="text" id="oleName" value="${escAttr(existing?.name || '嵌入对象.bin')}"></div><div class="field"><label>ProgID</label><input type="text" id="oleProg" value="${escAttr(existing?.prog_id || 'Package')}"></div></div><div class="field" style="margin-top:12px"><label>嵌入文件（不选则使用内置示例包）</label><input type="file" id="oleFile" style="padding:6px;height:auto"></div>${existing ? `<div class="modal-note">已嵌入 ${((existing.data || []).length)} 字节 · ObjectID ${escapeHtml(existing.id || '')} · ShapeID ${escapeHtml(existing.shape_id || '')}。预览媒体：${existing.preview_media_id ? '有' : '无'}。</div>` : '<div class="modal-note">文件大小建议不超过 2 MB；整个二进制会作为 JSON 数值数组保存在文档模型中。</div>'}`,
      footer: `<button class="btn ghost" data-close-modal>${existingEl ? '关闭' : '取消'}</button>${existingEl ? '' : '<button class="btn primary" id="oleOk">插入对象</button>'}`,
      onMount(card) {
        if (existingEl) return;
        $('#oleOk', card).addEventListener('click', async () => {
          const nameInput = $('#oleName', card).value.trim() || '嵌入对象.bin';
          const prog = $('#oleProg', card).value.trim() || 'Package';
          const file = $('#oleFile', card).files && $('#oleFile', card).files[0];
          let data, name = nameInput;
          if (file) {
            if (file.size > 2 * 1024 * 1024) return toast('OLE 嵌入文件超过 2 MB 限制', 'error', 2400);
            data = Array.from(new Uint8Array(await file.arrayBuffer()));
            name = file.name || nameInput;
          } else {
            data = Array.from(new TextEncoder().encode('WPS-WORD-RS-OLE-PACKAGE-DEMO-2026'));
          }
          const ole = { id: '_ole_' + Date.now().toString(36), name, prog_id: prog, shape_id: '_x0000_i' + (1100 + Math.floor(Math.random() * 800)), data, preview_media_id: null };
          closeModal();
          const tpl = document.createElement('template'); tpl.innerHTML = renderOle(ole);
          if (!insertInlineElement(tpl.content.firstElementChild)) return toast('请先在正文中放置光标', 'error');
          afterRichInsert();
          toast(`已嵌入 OLE 对象 ${name} · ${data.length} 字节`, 'success', 2100);
        });
      },
    });
  }
  function openWatermarkDialog() {
    if (state.readOnly) return toast('文档处于只读保护状态');
    closePalette(); closeTablePop();
    const wm = state.doc.page.watermark || { text: '', color: '#C0C0C0', opacity: 0.35, font_size_pt: 48, diagonal: true };
    openModal({
      title: '水印设置', subtitle: '文字水印写入默认页眉的 VML v:shape/v:textpath，并在纸张上实时叠加预览。清空文字即移除水印。',
      body: `<div class="field"><label>水印文字</label><input type="text" id="wmText" value="${escAttr(wm.text || '')}" placeholder="例如：机密 · 内部资料"></div><div class="form-grid"><div class="field"><label>颜色</label><input type="color" id="wmColor" value="#${normHex((wm.color || 'C0C0C0').replace('#', '').toUpperCase())}" style="height:32px;padding:2px;width:100%;border:1px solid #cbd8e8;border-radius:7px;background:#fff"></div><div class="field"><label>不透明度（0.05–1）</label><input type="number" id="wmOpacity" min="0.05" max="1" step="0.05" value="${wm.opacity ?? 0.35}"></div><div class="field"><label>字号 (pt)</label><input type="number" id="wmSize" min="8" max="200" value="${wm.font_size_pt || 48}"></div><div class="field"><label>方向</label><label class="check-row" style="height:32px"><input type="checkbox" id="wmDiag" ${wm.diagonal ? 'checked' : ''}> 对角倾斜（-45°）</label></div></div><div class="modal-note">当前页面效果：${wm.text ? '有文字水印' : '无'}；颜色 ${escapeHtml(wm.color || '#C0C0C0')}；保存后重新读回可恢复全部参数。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="wmOk">应用水印</button>`,
      onMount(card) {
        $('#wmOk', card).addEventListener('click', () => {
          const text = $('#wmText', card).value.trim();
          if (!text) state.doc.page.watermark = null;
          else state.doc.page.watermark = { text, color: $('#wmColor', card).value.replace('#', '').toUpperCase(), opacity: clamp(parseFloat($('#wmOpacity', card).value) || 0.35, 0.02, 1), font_size_pt: clamp(parseInt($('#wmSize', card).value, 10) || 48, 8, 200), diagonal: $('#wmDiag', card).checked };
          applyPageSetup(state.doc.page);
          closeModal(); markDirty(); pushHistory(); scheduleStatsRefresh(); refreshNav();
          toast(text ? `水印已应用：${text}` : '水印已移除', 'success', 1900);
        });
      },
    });
  }
  function openColumnsDialog() {
    if (state.readOnly) return toast('文档处于只读保护状态');
    closePalette(); closeTablePop();
    const cols = state.doc.page.columns || 1, gap = (state.doc.page.column_space_twips || 425) / 20;
    openModal({
      title: '分栏设置', subtitle: '分栏写入节属性 w:sectPr/w:cols（num / space / sep），画布实时切换多栏排版。',
      body: `<div class="form-grid"><div class="field"><label>栏数</label><select id="colCount"><option value="1">1 栏（单栏）</option><option value="2">2 栏</option><option value="3">3 栏</option><option value="4">4 栏</option></select></div><div class="field"><label>栏间距 (pt)</label><input type="number" id="colGap" min="0" max="144" step="0.5" value="${gap}"></div></div><label class="check-row" style="margin-top:12px"><input type="checkbox" id="colSep" ${state.doc.page.column_separator ? 'checked' : ''}> 在栏间显示分隔线</label><div class="modal-note">当前：${cols} 栏，间距 ${gap}pt。分栏为页面级设置，表格与图片按 CSS 多栏规则流动。</div>`,
      footer: `<button class="btn ghost" data-close-modal>取消</button><button class="btn primary" id="colOk">应用分栏</button>`,
      onMount(card) {
        $('#colCount', card).value = String(cols);
        $('#colOk', card).addEventListener('click', () => {
          state.doc.page.columns = clamp(parseInt($('#colCount', card).value, 10) || 1, 1, 16);
          state.doc.page.column_space_twips = Math.max(0, Math.round((parseFloat($('#colGap', card).value) || 0) * 20));
          state.doc.page.column_separator = $('#colSep', card).checked;
          applyPageSetup(state.doc.page);
          closeModal(); markDirty(); pushHistory(); scheduleStatsRefresh(); refreshNav();
          toast(`已设置为 ${state.doc.page.columns} 栏${state.doc.page.column_separator ? '（带分隔线）' : ''}`, 'success', 1800);
        });
      },
    });
  }

  function switchTab(tab) {
    state.activeTab = tab;
    $$('.tab-btn').forEach((b) => b.classList.toggle('active', b.dataset.tab === tab));
    $$('.tab-panel').forEach((p) => p.classList.toggle('active', p.dataset.panel === tab));
    closePalette(); closeTablePop();
    updateToolbarState();
  }
  async function handleCommand(cmd, el) {
    switch (cmd) {
      case 'new': await newDocument(); break;
      case 'open': await openSampleDialog(); break;
      case 'save': await performSave(); break;
      case 'saveAs': openSaveAsDialog(); break;
      case 'print': window.print(); break;
      case 'undo': undo(); break;
      case 'redo': redo(); break;
      case 'paste': {
        if (state.readOnly) return toast('文档处于只读保护状态');
        try { const text = await navigator.clipboard.readText(); restoreSelection(); execFormat('insertText', text); if (editableGuard()) afterEditAction(); }
        catch (_) { toast('浏览器未授予剪贴板读取权限，请直接按 Ctrl+V 粘贴', 'info', 2800); }
        break;
      }
      case 'cut': if (state.readOnly) return toast('文档处于只读保护状态'); if (execFormat('cut')) setTimeout(afterEditAction, 20); break;
      case 'copy': execFormat('copy'); break;
      case 'formatPainter': {
        if (state.painter) { state.painter = null; $('#btnPainter')?.classList.remove('active'); toast('已取消格式刷', 'info', 1200); break; }
        if (state.readOnly) return toast('文档处于只读保护状态');
        const fmt = currentRunFmt();
        if (!fmt) return toast('请先将光标放在带格式的文本中再取格式', 'info');
        state.painter = fmt;
        $('#btnPainter')?.classList.add('active');
        toast('格式刷已取样 · 请拖选要应用格式的文本', 'success', 2200);
        break;
      }
      case 'growFont': growFont(1); break;
      case 'shrinkFont': growFont(-1); break;
      case 'changeCase': changeCase(); break;
      case 'clearFormat': clearFormatting(); break;
      case 'formatDialog': openFormatDialog(); break;
      case 'paraDialog': openParagraphDialog(); break;
      case 'selectAll': {
        restoreSelection();
        const ed = state.lastEditor || dom.editor;
        if (ed) { ed.focus({ preventScroll: true }); try { document.execCommand('selectAll'); } catch (_) {} }
        break;
      }
      case 'find': openFind(false); break;
      case 'replace': openFind(true); break;
      case 'insertTable': if (el?.dataset.quick === '3x3') insertTable(3, 3, false); else if (el?.dataset.quick === 'header') insertTable(3, 4, true); else openTablePop(); break;
      case 'tableOps': openTableOps(); break;
      case 'insertLink': openLinkDialog(); break;
      case 'insertHeader': focusHeaderFooter('header'); break;
      case 'insertFooter': focusHeaderFooter('footer'); break;
      case 'insertPageNumber': insertPageNumber(); break;
      case 'insertPageBreak': insertPageBreak(); break;
      case 'insertSymbol': openSymbolDialog(); break;
      case 'insertHorizontalRule': insertHorizontalRule(); break;
      case 'insertTOC': insertTOC(); break;
      case 'insertImage': pickImageAndInsert(); break;
      case 'insertChart': openChartDialog(); break;
      case 'insertOle': openOleDialog(); break;
      case 'insertComment': openCommentDialog(); break;
      case 'toggleTrackChanges': toggleTrackChanges(); break;
      case 'columnsDialog': openColumnsDialog(); break;
      case 'watermarkDialog': openWatermarkDialog(); break;
      case 'insertFootnote': openNoteDialog('footnote'); break;
      case 'insertEndnote': openNoteDialog('endnote'); break;
      case 'toggleBorders': {
        if (state.readOnly) return;
        const paras = getSelectedParagraphs();
        paras.forEach((p) => p.classList.toggle('bordered'));
        if (paras.length) toast('已切换段落底端参考线（仅界面显示，不写入 OOXML）', 'info', 2400);
        break;
      }
      case 'toggleSpell': toggleSpell(); break;
      case 'wordCount': openWordCount(); break;
      case 'toggleProtect': toggleProtect(); break;
      case 'toggleNav': setNavVisible(!state.navVisible); break;
      case 'toggleRuler': state.rulerVisible = !state.rulerVisible; document.body.classList.toggle('hide-ruler', !state.rulerVisible); $('#btnRuler')?.classList.toggle('active', state.rulerVisible); break;
      case 'toggleGrid': document.body.classList.toggle('grid-strong'); $('#btnGrid')?.classList.toggle('active', document.body.classList.contains('grid-strong')); break;
      case 'zoom100': setZoom(100); break;
      case 'zoomIn': setZoom(state.zoom + 10); break;
      case 'zoomOut': setZoom(state.zoom - 10); break;
      case 'zoomFit': {
        const avail = Math.max(320, dom.canvasScroll.clientWidth - 132);
        const pageW = (state.doc.page.width_twips / 15);
        setZoom(clamp(Math.floor((avail / pageW) * 100 / 5) * 5, 60, 160));
        break;
      }
      case 'readMode': toggleReadMode(); break;
      case 'focusMode': toggleFocusMode(); break;
      case 'fullscreen': toggleFullscreen(); break;
      case 'shortcuts': openShortcuts(); break;
      case 'about': openAbout(); break;
      case 'quit': quitClient(); break;
      default: break;
    }
  }

  // ------------------------------ events --------------------------------
  let selTimer = null;
  function bindEvents() {
    // Keep the editor selection when clicking ribbon / palette buttons.
    document.addEventListener('mousedown', (e) => {
      if (e.target.closest('.ribbon button, .mini-toolbar button, .palette-pop button, .statusbar button')) e.preventDefault();
      if (dom.palettePop && !dom.palettePop.hidden && !e.target.closest('#palettePop') && !e.target.closest('[data-palette]')) closePalette();
      if (dom.tablePop && !dom.tablePop.hidden && !e.target.closest('#tablePop') && !e.target.closest('[data-cmd="insertTable"]')) closeTablePop();
      if (!e.target.closest('#miniToolbar')) hideMiniToolbar();
    }, true);

    document.addEventListener('click', async (e) => {
      const unsupported = e.target.closest('[data-unsupported]');
      if (unsupported) { toast(`“${unsupported.dataset.unsupported}”仍属于高级排版/富对象范围（当前富对象重点是图片、图表、OLE、批注、修订、脚注尾注正文、水印、分栏），此入口尚未接入，不会写入文档。`, 'info', 3400); return; }
      const closer = e.target.closest('[data-close-modal]');
      if (closer) { closeModal(); return; }
      const tab = e.target.closest('.tab-btn[data-tab]');
      if (tab) { switchTab(tab.dataset.tab); return; }
      const palColor = e.target.closest('[data-palette-color]');
      if (palColor) {
        const type = state.palette?.type;
        if (type) applyPaletteValue(type, palColor.dataset.paletteColor);
        closePalette();
        return;
      }
      const fmtBtn = e.target.closest('[data-fmt]');
      if (fmtBtn) { toggleBoldLike(fmtBtn.dataset.fmt); return; }
      const palBtn = e.target.closest('[data-palette]');
      if (palBtn) { openPalette(palBtn.dataset.palette, palBtn); return; }
      const listBtn = e.target.closest('[data-listcmd]');
      if (listBtn) { toggleList(listBtn.dataset.listcmd); return; }
      const alignBtn = e.target.closest('[data-aligncmd]');
      if (alignBtn) { setAlignment(alignBtn.dataset.aligncmd); return; }
      const levelBtn = e.target.closest('[data-levelcmd]');
      if (levelBtn) { adjustIndent(levelBtn.dataset.levelcmd === 'indent' ? 32 : -32); return; }
      const orient = e.target.closest('[data-orient]');
      if (orient) { changeOrientation(orient.dataset.orient); return; }
      const styleCard = e.target.closest('.style-card');
      if (styleCard) { applyParagraphStyle(styleCard.dataset.styleId); return; }
      const navItem = e.target.closest('[data-outline-id]');
      if (navItem) {
        const target = document.getElementById(navItem.dataset.outlineId);
        if (target) { target.scrollIntoView({ behavior: 'smooth', block: 'start' }); target.classList.add('selected-para'); setTimeout(() => target.classList.remove('selected-para'), 1000); }
        return;
      }
      const pageCard = e.target.closest('[data-page-index]');
      if (pageCard) {
        const idx = parseInt(pageCard.dataset.pageIndex, 10) || 0;
        dom.canvasScroll.scrollTo({ top: Math.max(0, dom.canvasScroll.scrollHeight * idx / Math.max(1, Math.ceil(dom.editor.scrollHeight / Math.max(100, (state.doc.page.height_twips) / 15)))), behavior: 'smooth' });
        return;
      }
      const navTab = e.target.closest('[data-navtab]');
      if (navTab) { state.navTab = navTab.dataset.navtab; $$('.nav-tabs button').forEach((b) => b.classList.toggle('active', b === navTab)); refreshNav(); return; }
      const exportBtn = e.target.closest('[data-export]');
      if (exportBtn) { await exportDocument(exportBtn.dataset.export); return; }
      const cmdBtn = e.target.closest('[data-cmd]');
      if (cmdBtn) { await handleCommand(cmdBtn.dataset.cmd, cmdBtn); return; }
    });

    $('#ribbonCollapse').addEventListener('click', () => { const collapsed = dom.ribbon.classList.toggle('collapsed'); document.body.classList.toggle('ribbon-collapsed', collapsed); });
    $('#titleSearchBtn').addEventListener('click', () => openFind(false));
    $('#navClose').addEventListener('click', () => setNavVisible(false));
    $('#findClose').addEventListener('click', closeFind);
    $('#findNext').addEventListener('click', () => findInDoc($('#findInput').value, false));
    $('#findPrev').addEventListener('click', () => findInDoc($('#findInput').value, true));
    $('#replaceOne').addEventListener('click', replaceOne);
    $('#replaceAll').addEventListener('click', replaceAll);
    $('#findInput').addEventListener('input', (e) => { state.findQuery = e.target.value; const { matches } = buildFindMatches(state.findQuery); state.findMatches = matches; state.findCurrent = -1; updateFindCount(); });
    $('#findInput').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); findInDoc($('#findInput').value, e.shiftKey); } else if (e.key === 'Escape') closeFind(); });
    $('#replaceInput').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); replaceOne(); } else if (e.key === 'Escape') closeFind(); });
    $('#palettePop').addEventListener('input', (e) => { if (e.target.id === 'paletteCustom' && state.palette) { const type = state.palette.type; applyPaletteValue(type, e.target.value.replace('#', '').toUpperCase()); } });

    $('#fontFamily').addEventListener('change', (e) => { if (e.target.value) { applyFontFamily(e.target.value); updateToolbarState(); } });
    $('#fontSize').addEventListener('change', (e) => { const v = parseFloat(e.target.value); if (v) { applyFontSizePt(v); updateToolbarState(); } });
    $('#lineSpacing').addEventListener('change', (e) => { applyLineSpacing(e.target.value); updateToolbarState(); });
    $('#paperSize').addEventListener('change', (e) => changePaperSize(e.target.value));
    $('#marginPreset').addEventListener('change', (e) => changeMarginPreset(e.target.value));
    $('#zoomRange').addEventListener('input', (e) => setZoom(parseInt(e.target.value, 10)));
    dom.modalRoot.addEventListener('mousedown', (e) => { if (e.target === dom.modalRoot || e.target.classList.contains('modal-backdrop')) closeModal(); });

    dom.fileInput.addEventListener('change', async (e) => { const f = e.target.files && e.target.files[0]; e.target.value = ''; if (f) await openLocalFile(f); });

    // Editable events
    const onAnyInput = (e) => {
      cleanupPlaceholders();
      markDirty();
      refreshListMarkers();
      scheduleHistorySnapshot();
      scheduleStatsRefresh();
      updateToolbarState();
    };
    for (const el of [dom.editor, dom.pageHeader, dom.pageFooter]) {
      el.addEventListener('input', onAnyInput);
      el.addEventListener('paste', (e) => { if (state.readOnly) { e.preventDefault(); return; } e.preventDefault(); const text = (e.clipboardData || window.clipboardData).getData('text/plain'); if (text) { document.execCommand('insertText', false, text); } });
      el.addEventListener('drop', (e) => e.preventDefault());
      el.addEventListener('focusin', (e) => {
        state.lastEditor = el;
        if ((el === dom.pageHeader || el === dom.pageFooter) && e.target === el && el.textContent.trim() === '') {
          const p = ensureHFParagraph(el, el === dom.pageHeader);
          placeCaretAtStart(p);
        }
      });
    }
    dom.editor.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && !e.ctrlKey && !e.altKey && !e.metaKey) {
        const p = currentParagraph();
        if (p && p.dataset.listKind && paragraphDisplayText(p) === '') {
          e.preventDefault();
          delete p.dataset.listKind; delete p.dataset.listLevel;
          p.classList.remove('list-item');
          p.querySelector(':scope > .list-marker')?.remove();
          p.style.marginLeft = '0pt'; p.style.textIndent = '0pt';
          markDirty(); refreshListMarkers(); pushHistory(); scheduleStatsRefresh(); updateToolbarState();
          return;
        }
        if (handleEnterAtParagraphEnd(e)) return;
      }
      if (e.key === 'Tab' && !e.ctrlKey && !e.altKey && !e.metaKey) {
        const td = currentTableCell();
        if (td) {
          e.preventDefault();
          const cells = Array.from(td.closest('table').querySelectorAll('td')).filter((c) => !c.hidden);
          let idx = cells.indexOf(td);
          if (idx >= 0) {
            idx = (idx + (e.shiftKey ? -1 : 1) + cells.length) % cells.length;
            const target = cells[idx];
            const p = target.querySelector('.doc-para') || target;
            placeCaretAtStart(p);
            state.lastEditor = dom.editor;
          }
        }
      }
    });
    dom.editor.addEventListener('click', (e) => {
      const a = e.target.closest('a.run-link');
      if (!a) return;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const url = a.dataset.url;
        if (url && safeHref(url)) window.open(url, '_blank', 'noopener'); else if (a.dataset.anchor) toast(`内部锚点：#${a.dataset.anchor}`, 'info');
      }
    });
    dom.editor.addEventListener('click', (e) => {
      const fnRef = e.target.closest('sup.footnote-ref');
      if (fnRef && fnRef.dataset.footnoteId !== undefined) { e.preventDefault(); editNoteDialog('footnote', parseInt(fnRef.dataset.footnoteId, 10)); return; }
      const enRef = e.target.closest('sup.endnote-ref');
      if (enRef && enRef.dataset.endnoteId !== undefined) { e.preventDefault(); editNoteDialog('endnote', parseInt(enRef.dataset.endnoteId, 10)); return; }
      const cmRef = e.target.closest('sup.comment-ref');
      if (cmRef && cmRef.dataset.commentId !== undefined) { e.preventDefault(); openCommentDialog(parseInt(cmRef.dataset.commentId, 10)); return; }
      const chartEl = e.target.closest('.doc-chart-inline');
      if (chartEl) { e.preventDefault(); openChartDialog(chartEl); return; }
      const oleEl = e.target.closest('.doc-ole-object');
      if (oleEl) { e.preventDefault(); openOleDialog(oleEl); return; }
    });
    dom.editor.addEventListener('beforeinput', (e) => {
      if (!state.trackChanges || state.readOnly) return;
      if (e.inputType === 'insertText' && typeof e.data === 'string' && e.data && !e.isComposing) {
        if (trackedInsertText(e.data)) e.preventDefault();
      }
    });
    dom.editor.addEventListener('mouseup', () => { setTimeout(() => { if (state.painter) applyPainterAtSelection(); else { updateToolbarState(); updateMiniToolbar(); } }, 10); });
    dom.canvasScroll.addEventListener('scroll', () => { hideMiniToolbar(); closePalette(); }, { passive: true });

    document.addEventListener('selectionchange', () => {
      clearTimeout(selTimer);
      selTimer = setTimeout(() => {
        if (!state.doc) return;
        const sel = window.getSelection();
        if (sel && sel.rangeCount) {
          const ed = editableFromNode(sel.anchorNode);
          if (ed) { state.lastEditor = ed; try { state.savedRange = sel.getRangeAt(0).cloneRange(); } catch (_) {} }
        }
        updateToolbarState();
        updateMiniToolbar();
      }, 35);
    });

    document.addEventListener('keydown', (e) => {
      const key = (e.key || '').toLowerCase();
      const mod = e.ctrlKey || e.metaKey;
      const inForm = e.target.closest && e.target.closest('input, textarea, select');
      if (e.key === 'Escape') {
        if (state.palette) { closePalette(); return; }
        if (dom.tablePop && !dom.tablePop.hidden) { closeTablePop(); return; }
        if (!dom.modalRoot.hidden) { closeModal(); return; }
        if (!dom.findPanel.hidden) { closeFind(); return; }
        if (document.body.classList.contains('read-mode')) { toggleReadMode(false); return; }
        if (document.body.classList.contains('focus-mode')) { toggleFocusMode(false); return; }
        hideMiniToolbar(); return;
      }
      if (inForm) return;
      if (mod && key === 's') { e.preventDefault(); if (e.shiftKey) openSaveAsDialog(); else performSave(); return; }
      if (mod && key === 'o') { e.preventDefault(); openSampleDialog(); return; }
      if (mod && key === 'n') { e.preventDefault(); newDocument(); return; }
      if (mod && key === 'f') { e.preventDefault(); openFind(false); return; }
      if (mod && key === 'h') { e.preventDefault(); openFind(true); return; }
      if (mod && key === 'p') { e.preventDefault(); window.print(); return; }
      if (mod && key === 'k') { e.preventDefault(); openLinkDialog(); return; }
      if (mod && key === '0') { e.preventDefault(); setZoom(100); return; }
      if (mod && e.shiftKey && key === 'f') { e.preventDefault(); toggleFocusMode(); return; }
      if (mod && e.shiftKey && key === 'z') { e.preventDefault(); redo(); return; }
      if (mod && key === 'y') { e.preventDefault(); redo(); return; }
      if (mod && key === 'z') { e.preventDefault(); undo(); return; }
      const editableFocused = !!editableFromNode(document.activeElement) || !!editableFromNode(window.getSelection()?.anchorNode);
      if (mod && !e.altKey && ['b', 'i', 'u'].includes(key) && editableFocused) {
        e.preventDefault();
        toggleBoldLike({ b: 'bold', i: 'italic', u: 'underline' }[key]);
        return;
      }
      if (mod && !e.altKey && editableFocused && (key === ']' || key === '[')) { e.preventDefault(); growFont(key === ']' ? 1 : -1); return; }
      if (mod && !e.altKey && editableFocused && ['l', 'e', 'r', 'j'].includes(key)) {
        e.preventDefault();
        setAlignment({ l: 'left', e: 'center', r: 'right', j: 'justify' }[key]);
        return;
      }
    });

    window.addEventListener('resize', () => { closePalette(); hideMiniToolbar(); updatePaperCaption(); });
    window.addEventListener('beforeunload', (e) => { if (state.dirty) { e.preventDefault(); e.returnValue = ''; } });
  }
  function populateFontSelects() {
    const fonts = ['等线', '宋体', '黑体', '微软雅黑', '仿宋', '楷体', 'Calibri', 'Cambria', 'Times New Roman', 'Arial', 'Consolas', 'Georgia'];
    const ff = $('#fontFamily');
    if (ff) ff.innerHTML = fonts.map((f) => `<option value="${escAttr(f)}">${escapeHtml(f)}</option>`).join('');
    const sizes = [
      [5, '八号'], [5.5, '七号'], [6.5, '小六'], [7.5, '六号'], [8, ''], [9, '小五'], [10, ''], [10.5, '五号'], [11, ''], [12, '小四'],
      [14, '四号'], [15, '小三'], [16, '三号'], [18, '小二'], [20, ''], [22, '二号'], [24, '小一'], [26, '一号'], [28, ''], [36, '小初'], [42, '初号'], [48, ''], [72, ''],
    ];
    const fs = $('#fontSize');
    if (fs) fs.innerHTML = sizes.map(([v, label]) => `<option value="${v}">${label ? label + ' · ' : ''}${v} pt</option>`).join('');
  }

  async function init() {
    cacheDom();
    populateFontSelects();
    initTableGrid();
    bindEvents();
    setZoom(100);
    try {
      let opened = false;
      try {
        const r = await fetch('/api/samples');
        const j = await r.json();
        if (j.ok && j.samples && j.samples.length) {
          const first = j.samples.find((s) => s.name === 'rich_features.docx') || j.samples.find((s) => s.name === 'rust_features.docx') || j.samples[0];
          if (first) opened = await loadSample(first.name, true);
        }
      } catch (_) {}
      if (!opened) await newDocument(true);
    } catch (e) {
      console.error(e);
      if (dom.editor) dom.editor.textContent = '无法连接本地 Rust 文档服务：' + e.message;
    }
    state.initialized = true;
    setTimeout(() => { dom.loadingVeil?.classList.add('gone'); }, 260);
    setTimeout(() => { dom.loadingVeil?.remove(); }, 950);
  }

  // Debug / automation surface for local integration checks (no external exposure: server binds 127.0.0.1).
  window.__wps = {
    state, dom, buildModelFromDom, computeDocStats, renderBlocks, insertTable, applyParagraphStyle, toggleList, setAlignment,
    undo, redo, performSave, exportDocument, openAbout, openShortcuts, openWordCount, openParagraphDialog, openLinkDialog, findInDoc, refreshDerived,
  };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
