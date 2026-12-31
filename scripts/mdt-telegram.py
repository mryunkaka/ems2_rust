"""Forward only known MDT events to the operator's paired private Telegram chat."""
import json
import subprocess
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

CONFIG = Path.home() / '.config/ptjar-replies/telegram.json'
STATE = Path.home() / '.local/state/ems2-mdt-backfill/telegram-last'
EVENTS = {
    'MDT keluar.': 'Sesi MDT berakhir. Selesaikan verifikasi dan login Steam di Firefox VPS.',
    'EMS_MDT_REAUTH_REQUIRED': 'Akses API MDT ditolak. Periksa sesi dan otorisasi MDT.',
    'Buka Profiles MDT': 'Antrean belum selesai setelah tiga percobaan. Periksa login dan halaman Profiles MDT.',
    'Periksa ekstensi EMS2': 'Antrean tidak diambil Firefox. Periksa dashboard EMS2 dan ekstensi MDT.',
}
UNITS = ['ems2-mdt-character', 'ems2-mdt-backfill', 'ems2-rust', 'ems2-alta',
         'ems2-roxwood-standby', 'ems2-alta-standby']


def send(message):
    token, chat = json.loads(CONFIG.read_text())
    if not str(chat).isdigit():
        raise ValueError('Private chat required')
    body = urllib.parse.urlencode({
        'chat_id': chat, 'text': 'EMS2 Roxwood\n' + message + '\nRemote melalui AnyDesk atau VNC di Tailscale.',
        'protect_content': 'true', 'disable_web_page_preview': 'true',
    }).encode()
    with urllib.request.urlopen('https://api.telegram.org/bot' + token + '/sendMessage',
                                data=body, timeout=12) as response:
        result = json.load(response)
    if not result.get('ok') or result['result']['chat']['type'] != 'private':
        raise RuntimeError('Telegram did not confirm private delivery')
    print('Telegram menerima pesan MDT.', flush=True)


def watch():
    args = ['journalctl', '--user', '--follow', '--since=-2min', '--no-tail', '--output=cat']
    for unit in UNITS:
        args.extend(['-u', unit + '.service'])
    last = json.loads(STATE.read_text()) if STATE.exists() else {}
    with subprocess.Popen(args, stdout=subprocess.PIPE, text=True) as journal:
        for line in journal.stdout:
            key = next((k for k in EVENTS if line.startswith(k)), None)
            if not key or time.time() - last.get(key, 0) < 1800:
                continue
            for delay in [0, 15, 60]:
                time.sleep(delay)
                try:
                    send(EVENTS[key])
                except (OSError, ValueError, RuntimeError, KeyError):
                    print('Pengiriman Telegram gagal.', flush=True)
                    continue
                last[key] = time.time()
                tmp = STATE.with_suffix('.tmp')
                tmp.write_text(json.dumps(last))
                tmp.replace(STATE)
                break
    raise SystemExit(1)


if __name__ == '__main__':
    if sys.argv[1:] == ['--test']:
        send('Uji notifikasi berhasil. Pemantauan sesi MDT dan antrean aktif.')
    else:
        watch()
