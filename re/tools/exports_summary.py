import re,sys,collections
data=open(sys.argv[1],'rb').read()
if data[:2]==b'\xff\xfe': txt=data.decode('utf-16')
elif data[:3]==b'\xef\xbb\xbf': txt=data.decode('utf-8-sig')
else: txt=data.decode('utf-8','replace')
lines=txt.splitlines()
classes=collections.Counter(); methods=collections.defaultdict(list); plain=[]
for ln in lines:
    m=re.match(r'\s*(\d+)\s+(0x[0-9a-f]+)\s+(\S+)',ln)
    if not m: continue
    ordn,rva,name=m.groups()
    if not name.startswith('?'):
        plain.append((ordn,rva,name)); continue
    d=re.match(r'\?+([A-Za-z_0-9]+)@([A-Za-z_0-9]+)',name)
    if d:
        meth,cls=d.groups(); classes[cls]+=1; methods[cls].append((meth,rva,name))
print('plain exports:',len(plain))
for p in plain: print('  ',*p)
print('classes:',len(classes))
for cls,c in classes.most_common(int(sys.argv[2]) if len(sys.argv)>2 else 70): print(f'{c:4d} {cls}')
if len(sys.argv)>3:
    for cls in sys.argv[3:]:
        print('=== methods of',cls)
        for meth,rva,name in sorted(methods[cls],key=lambda x:x[0]): print(f'  {rva} {meth}')
