from pathlib import Path
import zipfile
src=Path(__file__).resolve().parent
out=src.parents[1]/'public/mdt-personal'
with zipfile.ZipFile(out/'EMS2-MDT-1.4.zip','w',zipfile.ZIP_DEFLATED) as z:
    for name in ['manifest.json','copy.js','button.js','worker.js']:
        z.write(src/name,name)
(out/'bookmark-1.4.js').write_text((src/'copy.js').read_text()+"""
const code = document.querySelector('#code');
code.value = 'javascript:void(' + encodeURIComponent('('+copyMdt.toString()+')()') + ')';
document.querySelector('#copy').onclick = async () => {
    const status = document.querySelector('#status');
    try { await navigator.clipboard.writeText(code.value); status.textContent='Kode disalin. Tempel di alamat bookmark.'; }
    catch { code.select(); status.textContent='Pilih dan salin kode di bawah secara manual.'; }
};
""")

# Existing download links must deliver the same production client.
for archive in out.glob('EMS2-MDT*.zip'):
    if archive.name != 'EMS2-MDT-1.4.zip':
        archive.write_bytes((out/'EMS2-MDT-1.4.zip').read_bytes())
for bookmark in out.glob('bookmark*.js'):
    if bookmark.name != 'bookmark-1.4.js':
        bookmark.write_bytes((out/'bookmark-1.4.js').read_bytes())
