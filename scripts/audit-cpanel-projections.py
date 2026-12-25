"""Compare an isolated cPanel restore with public PostgreSQL. Only output aggregate counts."""
import subprocess, json, re, sys
from collections import defaultdict

def mysql(q):
    return subprocess.check_output(['sudo','mysql','-BNr',sys.argv[1],'-e',q],text=True).splitlines()

def pg(q):
    return subprocess.check_output(['docker','exec','-i','ems2-rust-postgres','sh','-c','psql -XAtq -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'],input="SET search_path=public; SET default_transaction_read_only=on;\n"+q,text=True).splitlines()

cols=defaultdict(list)
keys={}
for line in mysql("select table_name,column_name,column_key from information_schema.columns where table_schema=database() order by table_name,ordinal_position"):
    t,c,k=line.split('\t')
    assert re.fullmatch(r'\w+',t) and re.fullmatch(r'\w+',c)
    cols[t].append(c)
    if k=='PRI': keys[t]=c
dest=defaultdict(set)
for row in pg("select table_name,column_name from information_schema.columns where table_schema='public'"):
    t,c=row.split('|')
    dest[t].add(c)
for t,fields in cols.items():
    k={'medical_records':'record_code'}.get(t,keys.get(t,'id'))
    if k not in dest[t] or k not in fields:
        print(t,'manual',mysql(f'select count(*) from `{t}`')[0],flush=True)
        continue
    common=[c for c in fields if c in dest[t] and c!=k]
    def rows(get,quote):
        cast='CHAR' if quote=='`' else 'text'
        expr=[f"CASE WHEN nullif(trim(cast({quote}{c}{quote} AS {cast})), '') IS NULL THEN '0' ELSE '1' END" for c in common]
        bits='concat('+','.join(expr)+')' if expr else "'1'"
        return dict(x.split('|',1) for x in get(f"select concat({quote}{k}{quote},'|',{bits}) from {quote}{t}{quote}"))
    src=rows(mysql,'`')
    dst=rows(pg,'"')
    if t=='medical_record_assistants':
        q='select r.record_code,a.assistant_user_id from medical_record_assistants a join medical_records r on r.id=a.medical_record_id'
        src={x.replace('\t','|'):'' for x in mysql(q)}
        dst={x:'' for x in pg(q)}
    lost=defaultdict(int)
    for key in src.keys() & dst.keys():
        if src[key]!=dst[key]:
            for c,a,b in zip(common,src[key],dst[key]):
                if a>b: lost[c]+=1
    print(t,len(src),len(dst),len(src.keys()-dst.keys()),len(dst.keys()-src.keys()),json.dumps(dict(lost)),','.join(sorted(set(fields)-dest[t])),flush=True)
