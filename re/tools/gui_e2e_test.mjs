// End-to-end editing test exercised through the real contenteditable DOM + toolbar clicks.
import fs from 'node:fs';
import { connect, abs } from './gui_cdp_test.mjs';

const c = await connect();
const results = [];
const check = (name, ok, detail = '') => { results.push({ name, ok, detail }); console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  — ' + detail : ''}`); if (!ok) process.exitCode = 1; };
try {
  await c.waitFor('window.__wps && window.__wps.state.initialized === true');
  // Start from a clean new document using the real quick-access button.
  await c.evaluate(`(()=>{window.__wps.state.dirty=false; return true;})()`);
  await c.click('[data-cmd="new"]');
  await c.waitFor(`window.__wps.state.filename === '未命名文档.docx' && window.__wps.dom.editor.querySelectorAll('.doc-para').length === 1`);
  check('new document via toolbar', true, await c.evaluate('window.__wps.state.filename'));

  const setCaret = async (selector, nodeExpr, offset) => c.evaluate(`(()=>{const el=document.querySelector(${JSON.stringify(selector)}); if(!el) throw new Error('no element'); el.focus(); const n=${nodeExpr}; const r=document.createRange(); r.setStart(n, ${offset}); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  // Type first paragraph through CDP input pipeline.
  await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelector('.doc-para'); w.dom.editor.focus(); const r=document.createRange(); r.setStart(p,0); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await c.typeText('WPS Writer Rust GUI 编辑器测试'); await c.sleep(120);
  check('typed text enters contenteditable', (await c.evaluate(`window.__wps.dom.editor.querySelector('.doc-para').textContent.trim()`)) === 'WPS Writer Rust GUI 编辑器测试');
  // Real Enter key -> second paragraph.
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, text: '\r' });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
  await c.typeText('第二段：可加粗、换字体、调字号并保存为 DOCX。'); await c.sleep(150);
  let paras = await c.evaluate(`Array.from(window.__wps.dom.editor.querySelectorAll(':scope > .doc-para')).map(p=>p.textContent.trim())`);
  check('Enter creates second paragraph', paras.length === 2 && paras[1].startsWith('第二段'), JSON.stringify(paras));

  // Select "Rust" in first paragraph and click Bold.
  const selectWord = async (word, occurrence = 0) => c.evaluate(`(()=>{const w=__wps, ed=w.dom.editor; ed.focus(); const walker=document.createTreeWalker(ed,NodeFilter.SHOW_TEXT); let n, seen=0; while(n=walker.nextNode()){ if(n.parentElement.closest('.list-marker')) continue; const idx=n.nodeValue.indexOf(${JSON.stringify(word)}); if(idx>=0){ if(seen++<${occurrence}) continue; const r=document.createRange(); r.setStart(n,idx); r.setEnd(n,idx+${JSON.stringify(word)}.length); const s=getSelection(); s.removeAllRanges(); s.addRange(r); document.dispatchEvent(new Event('selectionchange')); return true; } } return false;})()`);
  check('select text through DOM Range', await selectWord('Rust'));
  await c.sleep(80);
  await c.click('.ribbon .fmt-btn[data-fmt="bold"]'); await c.sleep(120);
  let boldInfo = await c.evaluate(`(()=>{const w=__wps; const sel=getSelection(); const p=sel.anchorNode.parentElement; const m=w.buildModelFromDom(); const runs=m.blocks[0].inlines; return {sel:sel.toString(), weight:getComputedStyle(p).fontWeight, boldRun:runs.find(r=>r.type==='run'&&r.text.includes('Rust'))};})()`);
  check('Bold button formats selected word', boldInfo.sel === 'Rust' && parseInt(boldInfo.weight, 10) >= 600 && boldInfo.boldRun?.format.bold === true, JSON.stringify(boldInfo));

  // Font family + size on selected "Rust".
  await c.evaluate(`(()=>{const sel=getSelection(); const el=document.querySelector('#fontFamily'); el.value='微软雅黑'; el.dispatchEvent(new Event('change',{bubbles:true})); const fs=document.querySelector('#fontSize'); fs.value='18'; fs.dispatchEvent(new Event('change',{bubbles:true})); return true;})()`); await c.sleep(150);
  let fontInfo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const runs=m.blocks[0].inlines.filter(r=>r.type==='run'); const joined=runs.map(r=>r.text).join(''); return {joined, runs:runs.map(r=>({t:r.text,b:r.format.bold,s:r.format.size_half_points,f:r.format.font_ascii}))};})()`);
  let rustRun = fontInfo.runs.find((r) => r.t.includes('Rust'));
  check('font family + size change serialized into run format', !!rustRun && rustRun.s === 36 && /YaHei|雅黑/i.test(rustRun.f) && rustRun.b === true, JSON.stringify(fontInfo));

  // Font color through the real palette popup.
  await c.click('.ribbon .fmt-btn[data-palette="fontColor"]'); await c.sleep(80);
  const palVisible = await c.evaluate(`!document.querySelector('#palettePop').hidden`);
  check('font colour palette opens', palVisible);
  await c.click('#palettePop [data-palette-color="C00000"]'); await c.sleep(120);
  let colorInfo = await c.evaluate(`(()=>{const runs=__wps.buildModelFromDom().blocks[0].inlines.filter(r=>r.type==='run'); return runs.map(r=>({t:r.text,c:r.format.color,s:r.format.size_half_points}));})()`);
  check('palette applies red font colour', colorInfo.some((r) => r.t.includes('Rust') && r.c === 'C00000'), JSON.stringify(colorInfo));

  // Paragraph alignment on current paragraph containing caret? Selection inside first p -> center.
  await c.click('.ribbon [data-aligncmd="center"]'); await c.sleep(100);
  let alignInfo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); return {a:m.blocks[0].format.alignment, css:document.querySelector('.doc-para').style.textAlign};})()`);
  check('center alignment applies to paragraph', alignInfo.a === 'center' && alignInfo.css === 'center', JSON.stringify(alignInfo));

  // Place caret in second paragraph and toggle bullet list.
  await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelectorAll(':scope > .doc-para')[1]; w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`); await c.sleep(80);
  await c.click('.ribbon [data-listcmd="bullet"]'); await c.sleep(120);
  let listInfo = await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelectorAll(':scope > .doc-para')[1]; return {kind:p.dataset.listKind, marker:p.querySelector('.list-marker')?.textContent, model:w.buildModelFromDom().blocks[1].format.numbering};})()`);
  check('bullet list toggle reflects marker + model', listInfo.kind === 'bullet' && listInfo.marker === '•' && listInfo.model?.kind === 'bullet', JSON.stringify(listInfo));

  // Insert hyperlink in second paragraph via real modal.
  await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelectorAll(':scope > .doc-para')[1]; w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await c.click('.ribbon [data-cmd="insertLink"]'); await c.waitFor(`!document.querySelector('#modalRoot').hidden && !!document.querySelector('#linkUrl')`);
  await c.evaluate(`(()=>{const t=document.querySelector('#linkText'); t.value='Rust 官网'; const u=document.querySelector('#linkUrl'); u.value='https://www.rust-lang.org/'; u.dispatchEvent(new Event('input',{bubbles:true})); document.querySelector('#linkOk').click(); return true;})()`); await c.sleep(180);
  let linkInfo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const p=m.blocks[1]; const h=p.inlines.find(i=>i.type==='hyperlink'); return {h, hasAnchor:!!document.querySelector('.doc-para a.run-link')};})()`);
  check('hyperlink modal inserts external link into model', linkInfo.hasAnchor && linkInfo.h?.url === 'https://www.rust-lang.org/' && linkInfo.h?.runs?.[0]?.text === 'Rust 官网', JSON.stringify(linkInfo));

  // Insert table after caret using public helper (same path as table picker).
  await c.evaluate(`(()=>{window.__wps.insertTable(2,3,true); return true;})()`); await c.sleep(180);
  let tableInfo = await c.evaluate(`(()=>{const w=__wps; const t=w.dom.editor.querySelector('table.doc-table'); const m=w.buildModelFromDom(); const mt=m.blocks.find(b=>b.type==='table'); return {dom:!!t, rows:mt?.rows?.length, cols:mt?.rows?.[0]?.cells?.length, shaded:mt?.rows?.[0]?.cells?.[0]?.shading, headerBold:mt?.rows?.[0]?.cells?.[0]?.blocks?.[0]?.inlines?.[0]?.format?.bold, bodyCells:mt?.rows?.[1]?.cells?.length};})()`);
  check('insert table (2×3 header) serializes rows, cells, shading', tableInfo.dom && tableInfo.rows === 2 && tableInfo.cols === 3 && tableInfo.bodyCells === 3 && tableInfo.shaded === '4472C4', JSON.stringify(tableInfo));
  // Caret is placed in the first header cell by insertTable; type a caption there.
  await c.typeText('表头 A1'); await c.sleep(140);
  let headerTyped = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const mt=m.blocks.find(b=>b.type==='table'); const r=mt.rows[0].cells[0].blocks[0].inlines[0]; return {text:r.text,bold:r.format.bold,color:r.format.color};})()`);
  check('typing into header cell inherits bold white-blue style', headerTyped.text.trim() === '表头 A1' && headerTyped.bold === true && headerTyped.color === 'FFFFFF', JSON.stringify(headerTyped));

  // Type into a body cell and verify model cell text.
  await c.evaluate(`(()=>{const t=__wps.dom.editor.querySelector('table.doc-table'); const p=t.querySelectorAll('tr')[1].querySelector('td .doc-para'); p.innerHTML=''; const r=document.createRange(); r.setStart(p,0); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); t.closest('.doc-para')?.blur?.(); __wps.dom.editor.focus(); return true;})()`);
  await c.typeText('单元格 B2'); await c.sleep(120);
  let cellInfo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const mt=m.blocks.find(b=>b.type==='table'); return mt.rows[1].cells[0].blocks[0].inlines.map(r=>r.text).join('');})()`);
  check('typing inside table cell serializes into cell blocks', cellInfo.trim() === '单元格 B2', JSON.stringify(cellInfo));

  // Save As through API helper (same code the Save As dialog calls).
  const saveRes = await c.evaluate(`window.__wps.performSave('gui_e2e_test.docx')`);
  check('save edited document as gui_e2e_test.docx', saveRes === true && fs.existsSync(abs('saved/gui_e2e_test.docx')), fs.existsSync(abs('saved/gui_e2e_test.docx')) ? fs.statSync(abs('saved/gui_e2e_test.docx')).size + ' bytes' : 'missing');

  // Undo/redo through toolbar buttons: undo the last typed cell text then redo.
  await c.evaluate(`(()=>{window.__wps.dom.editor.focus(); return true;})()`);
  await c.click('[data-cmd="undo"]'); await c.sleep(120);
  let afterUndo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const mt=m.blocks.find(b=>b.type==='table'); return mt.rows[1].cells[0].blocks[0].inlines.map(r=>r.text).join('');})()`);
  await c.click('[data-cmd="redo"]'); await c.sleep(120);
  let afterRedo = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); const mt=m.blocks.find(b=>b.type==='table'); return mt.rows[1].cells[0].blocks[0].inlines.map(r=>r.text).join('');})()`);
  check('custom undo/redo history restores edits', afterUndo.trim() !== '单元格 B2' && afterRedo.trim() === '单元格 B2', `undo=${JSON.stringify(afterUndo)} redo=${JSON.stringify(afterRedo)}`);

  // Find and replace all.
  await c.evaluate(`(()=>{document.querySelector('#findInput').value='DOCX'; document.querySelector('#findInput').dispatchEvent(new Event('input',{bubbles:true})); document.querySelector('#replaceInput').value='OOXML'; document.querySelector('#replaceAll').click(); return true;})()`); await c.sleep(160);
  let replaced = await c.evaluate(`Array.from(__wps.dom.editor.querySelectorAll(':scope > .doc-para')).map(p=>p.textContent).join('|')`);
  check('replace all updates document text', replaced.includes('OOXML') && !replaced.includes('DOCX'), replaced.slice(0, 140));

  // Landscape toggle.
  await c.click('.ribbon-tabs [data-tab="layout"]'); await c.sleep(80);
  await c.click('#btnLandscape'); await c.sleep(180);
  let pageInfo = await c.evaluate(`(()=>{const p=__wps.state.doc.page; return {w:p.width_twips,h:p.height_twips,land:p.landscape,cssW:getComputedStyle(document.documentElement).getPropertyValue('--page-w').trim()};})()`);
  check('landscape orientation swaps page dimensions', pageInfo.land === true && pageInfo.w > pageInfo.h, JSON.stringify(pageInfo));
  await c.click('#btnPortrait'); await c.sleep(180);
  let pageInfo2 = await c.evaluate(`(()=>{const p=__wps.state.doc.page; return {w:p.width_twips,h:p.height_twips,land:p.landscape};})()`);
  check('portrait orientation restores A4', pageInfo2.land === false && pageInfo2.w < pageInfo2.h, JSON.stringify(pageInfo2));

  // Open modal smoke tests (word count / shortcuts / about).
  for (const [cmd, expectText] of [['wordCount', '字数统计'], ['shortcuts', '快捷键速查'], ['about', '关于 WPS Writer']]) {
    await c.click(`.statusbar [data-cmd="${cmd}"], .ribbon [data-cmd="${cmd}"]`);
    await c.sleep(120);
    const title = await c.evaluate(`document.querySelector('#modalCard h2')?.textContent || ''`);
    check(`modal ${cmd}`, title.includes(expectText), title);
    await c.click('#modalCard [data-close-modal]'); await c.sleep(80);
  }
  const errors = c.events.filter((e) => e.method === 'Runtime.exceptionThrown' || (e.method === 'Log.entryAdded' && e.params.entry.level === 'error'));
  check('no uncaught JS exceptions', errors.length === 0, errors.map((e) => JSON.stringify(e.params).slice(0, 200)).join(' | '));
  await c.screenshot(abs('target/gui_edited.png'));
} finally {
  c.ws.close();
}
