import requests,importlib.util,json,urllib.parse,os
from html.parser import HTMLParser
from pathlib import Path
root=Path.cwd()
spec=importlib.util.spec_from_file_location('parser',root/'scripts/fetch-ems2-medical-record-snapshots.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def walk(n):
 if isinstance(n,m.Node):
  yield n
  for c in n.children:yield from walk(c)
def rows(html,table_id):
 tree=m.parse(html);table=next((n for n in walk(tree) if n.attrs.get('id')==table_id),None)
 if not table:raise ValueError('missing table '+table_id)
 return [n for n in walk(table) if n.tag=='tr' and 'data-id' in n.attrs]
class Props(HTMLParser):
 def __init__(self):super().__init__();self.on=False;self.data=''
 def handle_starttag(self,t,a):
  if t=='script' and dict(a).get('type')=='application/json':self.on=True
 def handle_endtag(self,t):
  if t=='script':self.on=False
 def handle_data(self,d):
  if self.on:self.data+=d
name=os.environ['EMS2_SOURCE_NAME'];pin=os.environ['EMS2_SOURCE_PIN']
s=requests.Session();b='https://ems2.saijaan.my.id';s.get(b+'/auth/login.php',timeout=25);s.post(b+'/auth/login_process.php',data={'full_name':name,'pin':pin,'login_unit':'roxwood','force_login':'1'},timeout=25)
t=requests.Session();a='https://roxwoodhospitalime.my.id';t.get(a+'/login',timeout=25);t.post(a+'/login',json={'full_name':name,'pin':pin},headers={'X-XSRF-TOKEN':urllib.parse.unquote(t.cookies.get('XSRF-TOKEN','')),'X-Requested-With':'XMLHttpRequest','Accept':'application/json'},timeout=25)
def target(path,unit=None):
 r=t.get(a+path,params={'unit':unit} if unit else {},timeout=30);r.raise_for_status();p=Props();p.feed(r.text);return json.loads(p.data)['props']
r=s.get(b+'/dashboard/regulasi_medis.php',timeout=30);r.raise_for_status()
src={}
for row in rows(r.text,'regTable'):
 cells=[c for c in row.children if isinstance(c,m.Node) and c.tag=='td'];d=row.attrs
 code=cells[1].text().strip()
 src[code]=(d['data-category'],d['data-name'],d.get('data-location',''),d['data-price_type'],int(d['data-min']),int(d['data-max']),int(d['data-cash']),int(d['data-cash-max']),int(d['data-billing']),int(d['data-billing-max']),d['data-payment'],int(d['data-duration']) if d.get('data-duration') else None,d.get('data-notes',''),d['data-active']=='1')
dst={x['code']:(x['category'],x['name'],x['location'] or '',x['price_type'],x['price_min'],x['price_max'],x['cash_amount'],x['cash_max_amount'],x['billing_amount'],x['billing_max_amount'],x['payment_type'],x['duration_minutes'],x['notes'] or '',x['is_active']) for x in target('/dashboard/medical-regulations')['regulations']}
common=src.keys() & dst.keys();print('medical',len(src),len(dst),'matching codes',len(common),'all fields',sum(src[k]==dst[k] for k in common))
for unit in ['roxwood','alta']:
 r=s.get(b+'/dashboard/regulasi_farmasi.php',params={'unit':unit},timeout=30);r.raise_for_status()
 src={(int(d['data-id']),d['data-name'],int(d['data-bandage']),int(d['data-ifaks']),int(d['data-painkiller']),int(d['data-price'])) for n in rows(r.text,'packageTable') for d in [n.attrs]}
 dst={(x['id'],x['name'],x['bandage_qty'],x['ifaks_qty'],x['painkiller_qty'],x['price']) for x in target('/dashboard/pharmacy-packages',unit)['packages']}
 print('pharmacy',unit,'source',len(src),'target',len(dst),'matching',len(src & dst))
