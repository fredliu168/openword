// Rich-object GUI end-to-end test: watermark, columns, footnote/endnote bodies, comments,
// tracked insertion, charts, OLE, image upload, save, and rendering an engine-authored rich DOCX.
import fs from 'node:fs';
import { connect, abs } from './gui_cdp_test.mjs';

const c = await connect();
const results = [];
const check = (name, ok, detail = '') => { results.push({ name, ok, detail }); console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  — ' + detail : ''}`); if (!ok) process.exitCode = 1; };
const enter = async () => {
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, text: '\r' });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
};
const fill = async (selector, val) => c.evaluate(`(()=>{const el=document.querySelector(${JSON.stringify(selector)}); if(!el) throw new Error('missing ${selector}'); el.value=${JSON.stringify(val)}; el.dispatchEvent(new Event('input',{bubbles:true})); return true;})()`);
const click = (sel) => c.click(sel);
try {
  await c.waitFor('window.__wps && window.__wps.state.initialized === true');
  await c.evaluate(`(()=>{window.__wps.state.dirty=false; return true;})()`);
  await click('.titlebar [data-cmd="new"]');
  await c.waitFor(`window.__wps.state.filename === '未命名文档.docx'`); await c.sleep(180);

  // -------- watermark --------
  await click('.ribbon [data-cmd="watermarkDialog"]'); await c.waitFor(`!document.querySelector('#modalRoot').hidden && !!document.querySelector('#wmText')`);
  await fill('#wmText', '内部资料 · 机密'); await fill('#wmColor', '#c0c0c0'); await fill('#wmOpacity', '0.4'); await fill('#wmSize', '48');
  await click('#wmOk'); await c.sleep(180);
  let wm = await c.evaluate(`(()=>{const w=__wps; const el=document.querySelector('#watermarkLayer .watermark-text'); const m=w.buildModelFromDom(); return {model:w.state.doc.page.watermark, domText:el?.textContent, transform:el?.style.transform, opacity:el?.style.opacity, color:el?.style.color, savedModel:m.page.watermark, caption:document.querySelector('#paperCaption').textContent};})()`);
  check('watermark dialog applies model + live paper overlay', wm.model?.text === '内部资料 · 机密' && wm.model?.color === 'C0C0C0' && Math.abs(wm.model?.opacity - 0.4) < 0.001 && wm.domText === '内部资料 · 机密' && wm.transform.includes('-45') && wm.savedModel?.text === '内部资料 · 机密' && wm.caption.includes('水印'), JSON.stringify(wm));

  // -------- columns --------
  await click('.ribbon [data-cmd="columnsDialog"]'); await c.waitFor(`!!document.querySelector('#colCount')`);
  await fill('#colCount', '2'); await fill('#colGap', '24'); await c.evaluate(`document.querySelector('#colSep').checked=true; true`); await click('#colOk'); await c.sleep(180);
  let cols = await c.evaluate(`(()=>{const w=__wps; const m=w.buildModelFromDom(); return {model:m.page.columns,space:m.page.column_space_twips,sep:m.page.column_separator,domCount:getComputedStyle(w.dom.editor).columnCount,domGap:getComputedStyle(w.dom.editor).columnGap,domRule:getComputedStyle(w.dom.editor).columnRuleStyle,caption:document.querySelector('#paperCaption').textContent};})()`);
  check('columns dialog sets w:cols model and live CSS multi-column', cols.model === 2 && cols.space === 480 && cols.sep === true && cols.domCount === '2' && cols.domRule === 'solid' && cols.caption.includes('2 栏'), JSON.stringify(cols));

  // -------- type body text --------
  await c.evaluate(`(()=>{const w=__wps; w.dom.editor.focus(); const p=w.dom.editor.querySelector('.doc-para'); const r=document.createRange(); r.setStart(p,0); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await c.typeText('富对象 GUI 录入：图片、图表、OLE、批注、修订、脚注正文。'); await c.sleep(140);

  // -------- footnote body --------
  await click('.ribbon [data-cmd="insertFootnote"]'); await c.waitFor(`!!document.querySelector('#noteInput')`);
  await fill('#noteInput', '这是通过 GUI 录入的脚注正文，保存在 footnotes.xml。'); await click('#noteOk'); await c.sleep(180);
  let fn = await c.evaluate(`(()=>{const w=__wps; const m=w.buildModelFromDom(); const p=m.blocks[0]; return {ref:p.inlines.find(i=>i.type==='footnote_reference'),notes:m.footnotes,domRef:document.querySelector('sup.footnote-ref')?.dataset.footnoteId};})()`);
  check('footnote dialog inserts structured reference + body', fn.ref?.id === 2 && fn.domRef === '2' && fn.notes?.length === 1 && fn.notes[0].blocks[0].inlines[0].text.includes('GUI 录入的脚注正文'), JSON.stringify({ ref: fn.ref, body: fn.notes?.[0]?.blocks?.[0]?.inlines?.[0]?.text }));
  // click marker → edit footnote body
  await click('sup.footnote-ref'); await c.waitFor(`!!document.querySelector('#noteEditInput')`);
  await fill('#noteEditInput', '脚注正文已通过单击编号编辑。'); await click('#noteEditOk'); await c.sleep(140);
  let fn2 = await c.evaluate(`__wps.buildModelFromDom().footnotes[0].blocks[0].inlines[0].text`);
  check('clicking footnote marker edits real body', fn2.includes('已通过单击编号编辑'), fn2);

  // -------- endnote --------
  await c.evaluate(`(()=>{const w=__wps; const ref=w.dom.editor.querySelector('sup.footnote-ref'); const r=document.createRange(); r.setStartAfter(ref); r.collapse(true); const s=getSelection(); s.removeAllRanges(); s.addRange(r); w.state.savedRange=r.cloneRange(); return true;})()`);
  await click('.ribbon [data-cmd="insertEndnote"]'); await c.waitFor(`!!document.querySelector('#noteInput')`);
  await fill('#noteInput', '这是通过 GUI 录入的尾注正文，保存在 endnotes.xml。'); await click('#noteOk'); await c.sleep(160);
  let en = await c.evaluate(`(()=>{const m=__wps.buildModelFromDom(); return {inlines:m.blocks[0].inlines.map(i=>i.type),endnotes:m.endnotes};})()`);
  check('endnote dialog inserts endnote reference + body', en.inlines.includes('endnote_reference') && en.endnotes?.length === 1 && en.endnotes[0].blocks[0].inlines[0].text.includes('GUI 录入的尾注正文'), JSON.stringify(en));

  // -------- comment on selection --------
  const selWord = async (word) => c.evaluate(`(()=>{const w=__wps, ed=w.dom.editor; ed.focus(); const walker=document.createTreeWalker(ed,NodeFilter.SHOW_TEXT); let n; while(n=walker.nextNode()){ if(n.parentElement.closest('.list-marker')) continue; const idx=n.nodeValue.indexOf(${JSON.stringify(word)}); if(idx>=0){ const r=document.createRange(); r.setStart(n,idx); r.setEnd(n,idx+${JSON.stringify(word)}.length); const s=getSelection(); s.removeAllRanges(); s.addRange(r); document.dispatchEvent(new Event('selectionchange')); return true; } } return false;})()`);
  check('select text for comment', await selWord('批注')); await c.sleep(70);
  await click('.ribbon [data-cmd="insertComment"]'); await c.waitFor(`!!document.querySelector('#cmText')`);
  await fill('#cmAuthor', '审稿人'); await fill('#cmInitials', 'SGR'); await fill('#cmText', '请补充数据来源与计算口径。'); await click('#cmOk'); await c.sleep(180);
  let cm = await c.evaluate(`(()=>{const w=__wps; const m=w.buildModelFromDom(); return {comments:m.comments,anchor:document.querySelector('.comment-anchor[data-comment-id="1"]')?.textContent,ref:document.querySelector('sup.comment-ref[data-comment-id="1"]')?.dataset.commentId,inlines:m.blocks[0].inlines.map(i=>i.type)};})()`);
  check('comment dialog anchors selected text and stores author/body', cm.comments?.length === 1 && cm.comments[0].author === '审稿人' && cm.comments[0].blocks[0].inlines[0].text.includes('数据来源') && cm.anchor === '批注' && cm.ref === '1' && cm.inlines.includes('comment_reference'), JSON.stringify({ author: cm.comments?.[0]?.author, anchor: cm.anchor, ref: cm.ref }));

  // -------- tracked insertion --------
  await click('.ribbon [data-cmd="toggleTrackChanges"]'); await c.sleep(80);
  let trackOn = await c.evaluate(`(()=>({state:__wps.state.trackChanges,active:document.querySelector('#btnTrack').classList.contains('active')}))()`);
  await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelector('.doc-para'); w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await c.typeText(' 这是修订模式新增的文字。'); await c.sleep(200);
  let rev = await c.evaluate(`(()=>{const w=__wps; const ins=w.dom.editor.querySelector('ins.track-change'); const m=w.buildModelFromDom(); const ch=m.blocks[0].inlines.find(i=>i.type==='change'); return {trackOn:${JSON.stringify(trackOn)},domIns:ins?.textContent,author:ins?.dataset.revAuthor,change:ch,modelFlag:m.track_changes};})()`);
  check('track changes wraps typed text as w:ins model change', rev.trackOn.state === true && rev.domIns?.includes('修订模式新增') && rev.author === '小码酱' && rev.change?.kind === 'insertion' && rev.change?.info?.author === '小码酱' && rev.change?.runs?.some(r=>r.text.includes('修订模式新增')) && rev.modelFlag === true, JSON.stringify({ dom: rev.domIns, kind: rev.change?.kind, author: rev.change?.info?.author }));
  await click('.ribbon [data-cmd="toggleTrackChanges"]'); await c.sleep(80);

  // -------- chart --------
  await c.evaluate(`(()=>{const w=__wps; const p=w.dom.editor.querySelector('.doc-para'); w.dom.editor.focus(); const r=document.createRange(); r.selectNodeContents(p); r.collapse(false); const s=getSelection(); s.removeAllRanges(); s.addRange(r); return true;})()`);
  await enter(); await c.sleep(100);
  await click('.ribbon [data-cmd="insertChart"]'); await c.waitFor(`!!document.querySelector('#chTitle')`);
  await fill('#chTitle', 'GUI 销售图表'); await fill('#chKind', 'column'); await fill('#chCats', '一月, 二月, 三月');
  await fill('#chSeries', '2026: 10, 20, 15\n2025: 8, 14, 12'); await click('#chOk'); await c.sleep(220);
  let chart = await c.evaluate(`(()=>{const w=__wps; const el=w.dom.editor.querySelector('.doc-chart-inline'); const m=w.buildModelFromDom(); const ch=m.blocks.flatMap(b=>b.inlines||[]).find(i=>i.type==='chart'); return {domSvg:!!el?.querySelector('svg'),model:ch};})()`);
  check('chart dialog inserts structured Chart + live SVG', chart.domSvg && chart.model?.title === 'GUI 销售图表' && chart.model?.kind === 'column' && chart.model?.categories?.join('|') === '一月|二月|三月' && chart.model?.series?.length === 2 && chart.model.series[0].values.join(',') === '10,20,15', JSON.stringify({ title: chart.model?.title, kind: chart.model?.kind, categories: chart.model?.categories, s0: chart.model?.series?.[0] }));
  // click chart → edit title
  await click('.doc-chart-inline'); await c.waitFor(`!!document.querySelector('#chTitle')`);
  await fill('#chTitle', 'GUI 销售图表（已编辑）'); await click('#chOk'); await c.sleep(160);
  let chart2 = await c.evaluate(`(()=>{const el=document.querySelector('.doc-chart-inline'); return JSON.parse(el.dataset.chart).title;})()`);
  check('clicking chart opens editor and updates chart data', chart2 === 'GUI 销售图表（已编辑）', chart2);

  // -------- OLE --------
  await enter(); await c.sleep(100);
  await click('.ribbon [data-cmd="insertOle"]'); await c.waitFor(`!!document.querySelector('#oleName')`);
  await fill('#oleName', '嵌入式工作簿.xlsx'); await fill('#oleProg', 'Excel.Sheet.12'); await click('#oleOk'); await c.sleep(220);
  let ole = await c.evaluate(`(()=>{const w=__wps; const el=w.dom.editor.querySelector('.doc-ole-object'); const m=w.buildModelFromDom(); const o=m.blocks.flatMap(b=>b.inlines||[]).find(i=>i.type==='ole'); return {dom:!!el,model:o};})()`);
  check('OLE dialog embeds binary + metadata in model', ole.dom && ole.model?.name === '嵌入式工作簿.xlsx' && ole.model?.prog_id === 'Excel.Sheet.12' && Array.isArray(ole.model?.data) && ole.model.data.length > 10, JSON.stringify({ name: ole.model?.name, prog: ole.model?.prog_id, bytes: ole.model?.data?.length }));

  // -------- image upload through dynamic file input --------
  await enter(); await c.sleep(100);
  await click('.ribbon [data-cmd="insertImage"]'); await c.sleep(250);
  let evalObj = await c.send('Runtime.evaluate', { expression: "[...document.querySelectorAll('input[type=file]')].pop()" });
  check('image command creates file chooser input', !!evalObj.result?.objectId);
  await c.send('DOM.enable');
  await c.send('DOM.setFileInputFiles', { files: [abs('samples/assets/landscape.png')], objectId: evalObj.result.objectId });
  await c.sleep(900);
  let img = await c.evaluate(`(()=>{const w=__wps; const el=w.dom.editor.querySelector('img.doc-inline-image'); const m=w.buildModelFromDom(); const im=m.blocks.flatMap(b=>b.inlines||[]).find(i=>i.type==='image'); const asset=m.media.find(x=>x.id===im?.media_id); return {dom:!!el,natural:el?{w:el.naturalWidth,h:el.naturalHeight}:null,im,mediaCount:m.media.length,dataLen:asset?.data?.length,ct:asset?.content_type,stats:w.computeDocStats(m)};})()`);
  check('image upload inserts media asset + inline picture with dimensions', img.dom && img.natural?.w === 640 && img.im?.width_emu > 0 && img.dataLen === 30743 && img.ct === 'image/png' && img.stats.images === 1, JSON.stringify({ natural: img.natural, name: img.im?.name, bytes: img.dataLen, ct: img.ct }));

  // -------- save edited rich document --------
  const saved = await c.evaluate(`window.__wps.performSave('gui_rich_test.docx')`);
  check('save rich GUI document', saved === true && fs.existsSync(abs('saved/gui_rich_test.docx')), fs.existsSync(abs('saved/gui_rich_test.docx')) ? fs.statSync(abs('saved/gui_rich_test.docx')).size + ' bytes' : 'missing');
  await c.screenshot(abs('target/gui_rich_edited.png'));

  // -------- open engine-authored rich_features.docx in GUI --------
  await click('.titlebar [data-cmd="open"]'); await c.waitFor(`!document.querySelector('#modalRoot').hidden && document.querySelectorAll('.sample-item').length > 0`);
  const names = await c.evaluate(`Array.from(document.querySelectorAll('.sample-item')).map(b=>b.dataset.sample)`);
  check('sample list includes rich_features.docx', names.includes('rich_features.docx'), JSON.stringify(names));
  await click('.sample-item[data-sample="rich_features.docx"]');
  await c.waitFor(`window.__wps.state.filename === 'rich_features.docx' && window.__wps.dom.editor.querySelectorAll('.doc-chart-inline').length >= 3`, 12000);
  await c.sleep(500);
  let rich = await c.evaluate(`(()=>{const w=__wps; const ed=w.dom.editor; const m=w.buildModelFromDom(); const st=w.computeDocStats(m); return {filename:w.state.filename,images:ed.querySelectorAll('.doc-inline-image').length,charts:ed.querySelectorAll('.doc-chart-inline').length,ole:ed.querySelectorAll('.doc-ole-object').length,fn:ed.querySelectorAll('sup.footnote-ref').length,en:ed.querySelectorAll('sup.endnote-ref').length,cm:ed.querySelectorAll('sup.comment-ref').length,ins:ed.querySelectorAll('ins.track-change').length,dels:ed.querySelectorAll('del.track-change').length,watermark:document.querySelector('#watermarkLayer .watermark-text')?.textContent,columns:getComputedStyle(ed).columnCount,stats:st,modelMedia:m.media.length,modelFootnotes:m.footnotes.length,modelComments:m.comments.length};})()`);
  check('engine-authored rich DOCX renders all rich object types in GUI', rich.images === 1 && rich.charts === 3 && rich.ole === 1 && rich.fn === 1 && rich.en === 1 && rich.cm === 1 && rich.ins === 1 && rich.dels === 1 && rich.watermark === '机密 · 内部资料' && rich.columns === '2' && rich.modelMedia === 2 && rich.modelFootnotes === 1 && rich.modelComments === 1, JSON.stringify({ images: rich.images, charts: rich.charts, ole: rich.ole, fn: rich.fn, en: rich.en, cm: rich.cm, ins: rich.ins, dels: rich.dels, watermark: rich.watermark, columns: rich.columns, stats: { images: rich.stats.images, charts: rich.stats.charts, ole: rich.stats.ole_objects, revisions: rich.stats.revisions, comments: rich.stats.comments } }));
  await c.sleep(350);
  await c.screenshot(abs('target/gui_rich_model.png'));

  const errors = c.events.filter((e) => e.method === 'Runtime.exceptionThrown' || (e.method === 'Log.entryAdded' && e.params.entry.level === 'error'));
  check('no uncaught JS exceptions in rich-object GUI flow', errors.length === 0, errors.map((e) => JSON.stringify(e.params).slice(0, 300)).join(' | '));
  console.log(`SUMMARY: ${results.filter((r) => r.ok).length}/${results.length} passed`);
} finally { c.ws.close(); }
