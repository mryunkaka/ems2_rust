#!/usr/bin/env python3
import json, os, re, subprocess, sys, urllib.request
unit=sys.argv[1] if len(sys.argv)>1 else 'ems2-rust.service'
try:
    logs=subprocess.check_output(['journalctl','--user','-u',unit,'-n','100','--no-pager','-o','cat'],text=True,stderr=subprocess.DEVNULL,timeout=10)[-12000:]
except Exception as exc:
    logs=f'Unable to collect journal ({type(exc).__name__})'
logs=re.sub(r'(?i)(authorization\s*[:=]\s*bearer\s+|api[_-]?key\s*[:=]\s*)\S+',r'\1[REDACTED]',logs)
out='/mnt/project/ems2-rust/storage/logs/ai-diagnosis.log'
os.makedirs(os.path.dirname(out),exist_ok=True)
with open(out,'a') as f: f.write(f'\n--- {unit} ---\n{logs}\n')
base=os.getenv('AI_BASE_URL','').rstrip('/'); key=os.getenv('AI_API_KEY','')
if not base or not key: sys.exit(0)
payload={'model':os.getenv('AI_MODEL','cx/gpt-6-luna'),'reasoning_effort':'xhigh','messages':[
 {'role':'system','content':'Diagnose this service failure and suggest safe recovery steps. This output is advisory only. Never request secrets or recommend deleting data or arbitrary code execution.'},
 {'role':'user','content':f'Service: {unit}\nRecent logs (bounded and credential-redacted):\n{logs}'}]}
req=urllib.request.Request(base+'/chat/completions',data=json.dumps(payload).encode(),headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'},method='POST')
try:
 with urllib.request.urlopen(req,timeout=30) as resp: answer=json.load(resp).get('choices',[{}])[0].get('message',{}).get('content','No diagnosis returned')
except Exception as exc: answer=f'AI request failed ({type(exc).__name__}): {exc}'
with open(out,'a') as f: f.write('AI diagnosis (advisory):\n'+str(answer)[:12000]+'\n')
