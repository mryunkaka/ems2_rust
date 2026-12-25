import sqlite3
from pathlib import Path
from subprocess import run

checkpoint = Path.home()/'.local/state/ems2-mdt-backfill/checkpoint.db'
db = sqlite3.connect(f'file:{checkpoint}?mode=ro', uri=True)
counts = dict(db.execute('SELECT state,count(*) FROM jobs GROUP BY state'))
print('Layanan:',run(['systemctl','--user','is-active','ems2-mdt-backfill'],capture_output=True,text=True).stdout.strip())
print('Total:',sum(counts.values()))
for key,label in [('checked','Sudah diperiksa'),('inactive','Di luar antrean'),('saved','Profil tersedia'),('active','Sedang diproses'),('pending','Menunggu'),('review','Belum berhasil setelah dua kali')]:
    print(label,counts.get(key,0),sep=': ')
