// Extended GUI integration checks: styles, highlights, Chinese lists, table picker, downloads, WPS reference.
import fs from 'node:fs';
import { connect, abs } from './gui_cdp_test.mjs';

const c = await connect();
const results = [];
const check = (name, ok, detail = '') => { results.push({ name, ok, detail }); console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  — ' + detail : ''}`); if (!ok) process.exitCode = 1; };
const enter = async () => {
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, text: '\r' });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
};
const selectWord = async (word) => c.evaluate(`(()=>{const w=__wps, ed=w.dom.editor; ed.focus(); const walker=document.createTreeWalker(ed,NodeFilter.SHOW_TEXT); let n; while(n=walker.nextNode()){ if(n.parentElement.closest('.list-marker')) continue; const idx=n.nodeValue.indexOf(${JSON.stringify(word)}); if(idx>=0){ const r=document.createRange(); r.setStart(n,idx); r.setEnd(n,idx+${JSON.stringify(word)}.length); const s=getSelection(); s.removeAllRanges(); s.addRange(r); document.dispatchEvent(new Event('selectionchange')); return true; } } return false;})()`);
try {
  await c.waitFor('window.__wps && window.__wps.state.initialized === true');
  // Start clean.
  await c.evaluate(`(()=>{window.__wps.state.dirty=false; return true;})()`);
  await c.click('[data-cmd="new"]');
  await c.waitFor(`window.__wps.state.filename === '未命名文档.docx'`);
  await c.sleep(150);

  // ---- Paragraph style gallery ----
  await c.evaluate(`(()=>{const w=__wps; w.dom.editor.focus(); const p=w.dom.editor.querySelector('.doc-para'); const r=document.createRange(); r.setStart(p,0); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await c.typeText('章节标题'); await c.sleep(80);
  await c.click('.style-card[data-style-id="Heading1"]'); await c.sleep(180);
  const headingInfo = await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelector('.doc-para'); const m=w.buildModelFromDom(); const r=m.blocks[0].inlines[0]; return {style_id:m.blocks[0].style_id, outline:m.blocks[0].format.outline_level, bold:r.format.bold, size:r.format.size_half_points, color:r.format.color, weight:getComputedStyle(p).fontWeight,fontSize:getComputedStyle(p).fontSize};})()`);
  check('style gallery applies Heading1 (DOM + model)', headingInfo.style_id === 'Heading1' && headingInfo.outline === 0 && headingInfo.bold === true && headingInfo.size === 32 && parseInt(headingInfo.weight, 10) >= 700, JSON.stringify(headingInfo));
  // Back to Normal and start body paragraph.
  await c.click('.style-card[data-style-id="Normal"]'); await c.sleep(120);
  await c.evaluate(`(()=>{const w=__wps; w.editorPlaceCaretEnd=null; const p=w.dom.editor.querySelector('.doc-para'); w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await enter(); await c.sleep(100);
  await c.typeText('测试文本 高亮词 斜体词 删除词'); await c.sleep(140);

  // ---- Highlight colour palette ----
  check('select highlight target', await selectWord('高亮词')); await c.sleep(60);
  await c.click('.ribbon .fmt-btn[data-palette="highlight"]'); await c.sleep(90);
  await c.click('#palettePop [data-palette-color="FFFF00"]'); await c.sleep(140);
  let hi = await c.evaluate(`(()=>{const runs=__wps.buildModelFromDom().blocks[1].inlines.filter(r=>r.type==='run'); return runs.map(r=>({t:r.text,h:r.format.highlight,c:r.format.color,s:r.format.size_half_points}));})()`);
  check('yellow highlight serialized in run format', hi.some((r) => r.t.includes('高亮词') && r.h === 'FFFF00'), JSON.stringify(hi));

  // ---- Italic + strike + underline ----
  check('select italic target', await selectWord('斜体词')); await c.sleep(50);
  await c.click('.ribbon .fmt-btn[data-fmt="italic"]'); await c.sleep(100);
  check('select strike target', await selectWord('删除词')); await c.sleep(50);
  await c.click('.ribbon .fmt-btn[data-fmt="strike"]'); await c.sleep(100);
  await c.click('.ribbon .fmt-btn[data-fmt="underline"]'); await c.sleep(120);
  let fmt2 = await c.evaluate(`(()=>{const runs=__wps.buildModelFromDom().blocks[1].inlines.filter(r=>r.type==='run'); return runs.map(r=>({t:r.text,i:r.format.italic,u:r.format.underline,st:r.format.strike,c:r.format.color}));})()`);
  check('italic/strike/underline serialized', fmt2.some((r) => r.t.includes('斜体词') && r.i) && fmt2.some((r) => r.t.includes('删除词') && r.st) && fmt2.some((r) => r.t.includes('删除词') && r.u), JSON.stringify(fmt2));
  check('default typed text stays pure black 000000', fmt2.some((r) => r.t.includes('测试文本') && r.c === '000000'), JSON.stringify(fmt2.find((r) => r.t.includes('测试文本'))));

  // ---- Chinese numbered list + Enter continues list ----
  await c.evaluate(`(()=>{const w=__wps, p=w.dom.editor.querySelectorAll(':scope > .doc-para')[1]; w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await enter(); await c.sleep(100);
  await c.typeText('第一项'); await c.sleep(100);
  await c.click('.ribbon [data-listcmd="chineseCounting"]'); await c.sleep(120);
  await enter(); await c.sleep(120);
  await c.typeText('第二项'); await c.sleep(160);
  let listInfo = await c.evaluate(`(()=>{const w=__wps; const ps=Array.from(w.dom.editor.querySelectorAll(':scope > .doc-para')).filter(p=>p.dataset.listKind); const m=w.buildModelFromDom().blocks.filter(b=>b.type==='paragraph'&&b.format.numbering); return {dom:ps.map(p=>({t:p.textContent.replace(/^[^\\u4e00-\\u9fffA-Za-z]+/,''),m:p.querySelector('.list-marker')?.textContent,k:p.dataset.listKind})),model:m.map(b=>({text:b.inlines.map(r=>r.text).join(''),n:b.format.numbering}))};})()`);
  check('Chinese numbering renders 一、二、 and continues on Enter', listInfo.dom.length === 2 && listInfo.dom[0].m === '一、' && listInfo.dom[1].m === '二、' && listInfo.model.every((x) => x.n.kind === 'chinesecounting'), JSON.stringify(listInfo));

  // ---- Table picker popover single-click insertion ----
  const beforeTables = await c.evaluate(`__wps.dom.editor.querySelectorAll('table.doc-table').length`);
  await c.click('.ribbon .big-btn[data-cmd="insertTable"]'); await c.sleep(100);
  const popOpen = await c.evaluate(`!document.querySelector('#tablePop').hidden`);
  await c.click('.table-grid .cell[data-r="2"][data-c="3"]'); await c.sleep(200);
  let tbl = await c.evaluate(`(()=>{const w=__wps; const m=w.buildModelFromDom(); const t=m.blocks.filter(b=>b.type==='table').pop(); return {domTables:w.dom.editor.querySelectorAll('table.doc-table').length, rows:t?.rows?.length, cols:t?.rows?.[0]?.cells?.length, popHidden:document.querySelector('#tablePop').hidden};})()`);
  check('table picker hover-grid click inserts 2×3 table', popOpen && tbl.domTables === beforeTables + 1 && tbl.rows === 2 && tbl.cols === 3 && tbl.popHidden, JSON.stringify(tbl));

  // ---- Export downloads (DOCX/HTML/MD/TXT/JSON) ----
  const dlDir = abs('target/gui_downloads');
  fs.mkdirSync(dlDir, { recursive: true });
  for (const f of fs.readdirSync(dlDir)) fs.unlinkSync(dlDir + '/' + f);
  await c.send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: dlDir });
  await c.evaluate(`(async()=>{const w=__wps; for(const f of ['docx','html','md','txt','json']) await w.exportDocument(f); return true;})()`);
  await c.sleep(1600);
  const files = fs.readdirSync(dlDir).sort();
  check('export sidebar produces DOCX/HTML/MD/TXT/JSON downloads', ['docx', 'html', 'md', 'txt', 'json'].every((ext) => files.some((f) => f.toLowerCase().endsWith('.' + ext))), JSON.stringify(files));
  if (files.includes('未命名文档.html')) {
    const html = fs.readFileSync(dlDir + '/未命名文档.html', 'utf8');
    check('downloaded HTML contains formatted content', html.includes('章节标题') && html.includes('高亮词'), `html bytes=${html.length}`);
  }
  if (files.includes('未命名文档.docx')) {
    check('downloaded DOCX is a ZIP/OPC package', fs.readFileSync(dlDir + '/未命名文档.docx').subarray(0, 2).toString() === 'PK' && fs.statSync(dlDir + '/未命名文档.docx').size > 3000, `docx bytes=${fs.statSync(dlDir + '/未命名文档.docx').size}`);
  }

  // ---- Save for external validation ----
  const saved = await c.evaluate(`window.__wps.performSave('gui_more_test.docx')`);
  check('save extended-format document', saved === true && fs.existsSync(abs('saved/gui_more_test.docx')), fs.existsSync(abs('saved/gui_more_test.docx')) ? fs.statSync(abs('saved/gui_more_test.docx')).size + ' bytes' : 'missing');

  // ---- Open WPS-authored reference via Open dialog ----
  await c.click('.titlebar [data-cmd="open"]'); await c.waitFor(`!document.querySelector('#modalRoot').hidden && document.querySelectorAll('.sample-item').length > 0`);
  const sampleNames = await c.evaluate(`Array.from(document.querySelectorAll('.sample-item')).map(b=>b.dataset.sample)`);
  check('open dialog lists workspace DOCX samples', sampleNames.includes('rust_features.docx') && sampleNames.includes('wps_reference.docx'), JSON.stringify(sampleNames));
  await c.click('.sample-item[data-sample="wps_reference.docx"]'); await c.waitFor(`window.__wps.state.filename === 'wps_reference.docx' && window.__wps.dom.editor.querySelectorAll('.doc-para').length > 5`);
  await c.sleep(250);
  let refInfo = await c.evaluate(`(()=>{const w=__wps; const ed=w.dom.editor; const markers=Array.from(ed.querySelectorAll('.list-marker')).map(m=>m.textContent); return {filename:w.state.filename, paragraphs:ed.querySelectorAll('.doc-para').length, tables:ed.querySelectorAll('table.doc-table').length, markers, styleCards:Array.from(document.querySelectorAll('.style-card .style-name')).map(x=>x.textContent), titleFont:getComputedStyle(ed.querySelector('.doc-para')).fontSize, titleWeight:getComputedStyle(ed.querySelector('.doc-para')).fontWeight, stats:w.computeDocStats(w.buildModelFromDom())};})()`);
  check('WPS numeric-style reference renders with Chinese markers and localized gallery', refInfo.markers.includes('一、') && refInfo.markers.includes('二、') && refInfo.tables === 1 && refInfo.styleCards.length > 0, JSON.stringify({ markers: refInfo.markers, tables: refInfo.tables, styleCards: refInfo.styleCards, titleWeight: refInfo.titleWeight }));
  await c.screenshot(abs('target/gui_wps_reference.png'));

  // ---- Find next on real document ----
  await c.click('#titleSearchBtn'); await c.sleep(100);
  await c.evaluate(`(()=>{const i=document.querySelector('#findInput'); i.value='逆向概览'; i.dispatchEvent(new Event('input',{bubbles:true})); document.querySelector('#findNext').click(); return true;})()`); await c.sleep(180);
  let findInfo = await c.evaluate(`(()=>({sel:getSelection().toString(),count:document.querySelector('#findCount').textContent,panel:!document.querySelector('#findPanel').hidden}))()`);
  check('find panel selects next match and reports count', findInfo.panel && findInfo.sel === '逆向概览' && /\d+\s*\/\s*\d+/.test(findInfo.count), JSON.stringify(findInfo));
  await c.click('#findClose');

  const errors = c.events.filter((e) => e.method === 'Runtime.exceptionThrown' || (e.method === 'Log.entryAdded' && e.params.entry.level === 'error'));
  check('no uncaught JS exceptions in extended run', errors.length === 0, errors.map((e) => JSON.stringify(e.params).slice(0, 240)).join(' | '));
  console.log(`SUMMARY: ${results.filter((r) => r.ok).length}/${results.length} passed`);
} finally { c.ws.close(); }
