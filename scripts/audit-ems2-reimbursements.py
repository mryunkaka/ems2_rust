import requests,importlib.util,json,urllib.parse,re,datetime,os,argparse
from pathlib import Path
parser=argparse.ArgumentParser(description="Compare reimbursement summaries without printing personal data.")
parser.add_argument("--from",dest="start",required=True)
parser.add_argument("--to",dest="end",required=True)
args=parser.parse_args()
root=Path(__file__).resolve().parents[1]
name=os.environ["EMS2_SOURCE_NAME"]; pin=os.environ["EMS2_SOURCE_PIN"]
from decimal import Decimal
from html.parser import HTMLParser
spec=importlib.util.spec_from_file_location('parser',str(root/'scripts/fetch-ems2-medical-record-snapshots.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def walk(n):
 if isinstance(n,m.Node):
  yield n
  for c in n.children: yield from walk(c)
def cells(n):
 return [x for x in n.children if isinstance(x,m.Node) and x.tag=='td']
s=requests.Session();b='https://ems2.saijaan.my.id';s.get(b+'/auth/login.php',timeout=20);s.post(b+'/auth/login_process.php',data={'full_name':name,'pin':pin,'login_unit':'roxwood','force_login':'1'},timeout=25)
r=s.get(b+'/dashboard/reimbursement.php',params={'range':'custom','from':args.start,'to':args.end},timeout=25)
tree=m.parse(r.text);table=next(n for n in walk(tree) if n.attrs.get('id')=='reimTable')
source={}
for tr in (n for n in walk(table) if n.tag=='tr'):
 c=cells(tr)
 if len(c)<10: continue
 v=[' '.join(x.text().split()) for x in c]
 try:
  date=datetime.datetime.strptime(v[1],'%d %b %Y %H:%M').strftime('%Y-%m-%d %H:%M')
  total=Decimal(re.sub(r'[^0-9-]','',v[7]))
  source[v[2]]=(date,v[5].lower(),total,('-' if v[4] in ('-','—','') else v[4]),
   next((x.text().strip() for x in walk(c[8]) if x.tag=='strong'),None),
   next((x.text().strip() for x in walk(c[3]) if x.tag=='strong'),''))
 except Exception: pass
s=requests.Session();b='https://roxwoodhospitalime.my.id';s.get(b+'/login',timeout=20);s.post(b+'/login',json={'full_name':name,'pin':pin},headers={'X-XSRF-TOKEN':urllib.parse.unquote(s.cookies.get('XSRF-TOKEN','')),'X-Requested-With':'XMLHttpRequest','Accept':'application/json'},timeout=25)
r=s.get(b+'/dashboard/reimbursements',params={'range':'custom','from':args.start,'to':args.end},timeout=30)
class P(HTMLParser):
 def __init__(self):super().__init__();self.on=False;self.data=''
 def handle_starttag(self,t,a):
  if t=='script' and dict(a).get('type')=='application/json':self.on=True
 def handle_endtag(self,t):
  if t=='script':self.on=False
 def handle_data(self,d):
  if self.on:self.data+=d
p=P();p.feed(r.text);rows=json.loads(p.data)['props']['reimbursements'];target={x['code']:(x['date'],x['status'],Decimal(x['total']),('-' if x['creator'] in ('-','—','') else x['creator']),x['paid_by'],
   x['source_type'].capitalize()+' – '+x['source_name']) for x in rows}
common=source.keys() & target.keys()
print('source',len(source),'target',len(target),'matching codes',len(common),'matching all fields',sum(source[k]==target[k] for k in common))
print('field matches',*[sum(source[k][i]==target[k][i] for k in common) for i in range(6)])
