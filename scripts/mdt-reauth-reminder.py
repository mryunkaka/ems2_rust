"""Open the MDT sign-in page for the desktop operator after an API authorization failure."""
import subprocess
import time

MARKER = "EMS_MDT_REAUTH_REQUIRED"
COOLDOWN = 900


def remind():
    windows = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--name", "iMe MDT.*Mozilla Firefox"],
        capture_output=True, text=True, timeout=5,
    ).stdout.splitlines()
    if windows:
        subprocess.run(["xdotool", "windowactivate", windows[-1]], timeout=5, check=True)
    else:
        subprocess.run([
            "systemd-run", "--user", "--collect", "--quiet", "--setenv=DISPLAY=:0",
            "/snap/bin/firefox", "--new-window", "https://mdt.imeroleplay.com/",
        ], check=True, timeout=10)
    subprocess.run([
        "gdbus", "call", "--session", "--dest", "org.freedesktop.Notifications",
        "--object-path", "/org/freedesktop/Notifications", "--method",
        "org.freedesktop.Notifications.Notify", "EMS2", "0", "firefox",
        "Akses MDT ditolak", "Periksa login MDT dan otorisasi API Rekap Farmasi.", "[]", "{}", "12000",
    ], timeout=5, stdout=subprocess.DEVNULL)


def main():
    command = [
        "journalctl", "--user", "--follow", "--lines=0", "--output=cat",
        "_SYSTEMD_USER_UNIT=ems2-rust.service", "_SYSTEMD_USER_UNIT=ems2-alta.service",
        "MESSAGE=" + MARKER,
    ]
    next_prompt = 0
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as journal:
        for line in journal.stdout:
            if line.strip() != MARKER or time.monotonic() < next_prompt:
                continue
            next_prompt = time.monotonic() + COOLDOWN
            try:
                remind()
            except (OSError, subprocess.SubprocessError):
                print("Pengingat MDT tidak dapat dibuka.", flush=True)
    raise SystemExit(1)


if __name__ == "__main__":
    main()
