#!/usr/bin/env python3
"""Exercise per-unit snapshot synchronization against a disposable PostgreSQL container."""
import json, os, pathlib, secrets, subprocess, tempfile, uuid
name='ems2-snapshot-qa-'+uuid.uuid4().hex[:8]
password=secrets.token_hex(20)
env={**os.environ,'POSTGRES_PASSWORD':password}
def cmd(args, **kw):
    return subprocess.run(args,check=True,text=True,**kw)
def query(sql):
    return cmd(['docker','exec','-i',name,'psql','-U','qa','-d','qa','-Atq','-v','ON_ERROR_STOP=1'],input=sql,capture_output=True).stdout.strip()
try:
    cmd(['docker','run','--rm','-d','--name',name,'-e','POSTGRES_PASSWORD','-e','POSTGRES_USER=qa','-e','POSTGRES_DB=qa','postgres:18-alpine'],env=env,stdout=subprocess.DEVNULL)
    import time
    for _ in range(60):
        if subprocess.run(['docker','exec',name,'pg_isready','-U','qa','-d','qa'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0: break
        time.sleep(1)
    query('CREATE TABLE medical_record_source_snapshots(unit_code text, source_id integer, record_code text, source_created_at timestamp, data jsonb, captured_at timestamptz default now(), PRIMARY KEY(unit_code,source_id));')
    with tempfile.TemporaryDirectory() as tmp:
        root=pathlib.Path(tmp)
        fake=root/'php'
        fake.write_text("""#!/usr/bin/env python3
import json,os
u=os.environ['EMS2_UNIT_CODE']
records=[{'id':1,'provider':None,'created_at':'2026-01-01 10:00:00','patient':['QA '+u,'P1','2000-01-01','Male',None,None,None],'cells':['date','MR-1','QA '+u,'job','P1','gender','doctor','assistant','creator','Minor'],'team':[],'documents':{'ktp':None,'images':[]},'fields':{'medical_result_html':'QA report '+(os.environ.get('QA_REV','') if u=='alta' else '')}}]
if u=='roxwood':
    records.append({**records[0], 'id':2, 'provider':'medical_center', 'cells':['date','MR-MC','QA center','job','P2','gender','doctor','assistant','creator','Minor'], 'fields':{'medical_result_html':'Center '+os.environ.get('QA_REV','initial')}})
print(json.dumps(records))
""")
        fake.chmod(0o755)
        runenv={**os.environ,'PATH':str(root)+':'+os.environ['PATH'],'EMS2_SOURCE_ROOT':str(root)}
        base=['python3','scripts/sync-ems2-standard-record-snapshots.py','--container',name,'--storage-root',str(root/'storage')]
        cmd(base+['--apply'],env=runenv,stdout=subprocess.DEVNULL)
        assert query('SELECT string_agg(unit_code,\',\' ORDER BY unit_code) FROM (SELECT DISTINCT unit_code FROM medical_record_source_snapshots) u;')=='alta,roxwood'
        assert query("SELECT count(*) FROM medical_record_source_snapshots WHERE source_id=1 AND data->'cells'->>2='QA alta' AND unit_code='alta';")=='1'
        cmd(base+['--apply'],env={**runenv,'QA_REV':'updated'},stdout=subprocess.DEVNULL)
        assert query('SELECT count(*) FROM medical_record_source_snapshots;')=='3'
        assert query("SELECT data->>'source_provider' FROM medical_record_source_snapshots WHERE unit_code='roxwood' AND source_id=2;")=='medical_center'
        assert query("SELECT data->>'report_html' FROM medical_record_source_snapshots WHERE unit_code='roxwood' AND source_id=2;")=='Center initial'
        assert query("SELECT data->>'report_html' FROM medical_record_source_snapshots WHERE unit_code='alta';")=='QA report updated'
        assert query("SELECT data->>'report_html' FROM medical_record_source_snapshots WHERE unit_code='roxwood' AND source_id=1;")=='QA report ' .strip()
        print('PASS: unit isolation, same source ID across units, repeat import')
finally:
    subprocess.run(['docker','stop',name],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
