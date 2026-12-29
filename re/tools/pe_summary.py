import json,sys
j=json.load(open(sys.argv[1],encoding='utf-8'))
print('sha256',j['sha256'])
print('size',j['size'],'machine',j['machine'],'ep',j['entry_rva'],'base',j['image_base'])
for s in j['sections']: print('  sec',s['name'],hex(s['vaddr']),hex(s['rsize']),'H',s['entropy'])
print('exports',len(j['exports']),'imports',sum(len(i['symbols']) for i in j['imports']),'dlls',len(j['imports']))
