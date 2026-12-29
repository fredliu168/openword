import zipfile,re,sys
from xml.etree import ElementTree as ET
z=zipfile.ZipFile(r'samples\wps_reference.docx')
print('entries:')
for i in z.infolist(): print(f'  {i.filename:36} comp={i.compress_type} csize={i.compress_size} usize={i.file_size}')
ns={'w':'http://schemas.openxmlformats.org/wordprocessingml/2006/main'}
num=ET.fromstring(z.read('word/numbering.xml'))
print('--- abstractNum levels ---')
for a in num.findall('w:abstractNum',ns):
    aid=a.get('{%s}abstractNumId'%ns['w'])
    lv=a.find('w:lvl',ns)
    if lv is not None:
        print(' abstract',aid,'ilvl',lv.get('{%s}ilvl'%ns['w']),'fmt',lv.find('w:numFmt',ns).get('{%s}val'%ns['w']),'text',lv.find('w:lvlText',ns).get('{%s}val'%ns['w']))
print('--- num -> abstract ---')
for n in num.findall('w:num',ns):
    print(' num',n.get('{%s}numId'%ns['w']),'->',n.find('w:abstractNumId',ns).get('{%s}val'%ns['w']))
doc=ET.fromstring(z.read('word/document.xml'))
print('--- paragraphs with numPr/style ---')
for i,p in enumerate(doc.find('w:body',ns).findall('.//w:p',ns)):
    txt=''.join(t.text or '' for t in p.findall('.//w:t',ns))
    ppr=p.find('w:pPr',ns)
    if ppr is None: continue
    st=ppr.find('w:pStyle',ns); st=st.get('{%s}val'%ns['w']) if st is not None else ''
    npr=ppr.find('w:numPr',ns)
    if npr is not None:
        il=npr.find('w:ilvl',ns); nid=npr.find('w:numId',ns)
        print(f'  p{i} style={st!r} numId={nid.get("{%s}val"%ns["w"]) if nid is not None else None} ilvl={il.get("{%s}val"%ns["w"]) if il is not None else None} text={txt[:24]!r}')
print('--- styles ids ---')
sty=ET.fromstring(z.read('word/styles.xml'))
print([s.get('{%s}styleId'%ns['w']) for s in sty.findall('w:style',ns)])
