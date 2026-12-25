#!/usr/bin/env python3
"""Check the forensic staff page at phone, tablet and desktop widths in an isolated database."""
import os
import secrets
import socket
import subprocess
import tempfile
import time
import urllib.request
import uuid


def main():
    name = "ems2-qa-browser-" + uuid.uuid4().hex[:10]
    env = {
        **os.environ,
        "POSTGRES_PASSWORD": secrets.token_hex(20),
        "PLAYWRIGHT_CORE_PATH": os.environ.get("PLAYWRIGHT_CORE_PATH", "/tmp/ems2-browser-qa/node_modules/playwright-core"),
        "CHROMIUM_PATH": os.environ.get("CHROMIUM_PATH", "/snap/bin/chromium"),
    }
    server = None
    with tempfile.TemporaryFile(mode="w+") as log:
        try:
            subprocess.run(
                ["docker", "run", "--rm", "-d", "--name", name, "--tmpfs", "/var/lib/postgresql:rw,size=1g",
                 "-e", "POSTGRES_PASSWORD", "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_DB=qa",
                 "-p", "127.0.0.1::5432", "postgres:18-alpine"],
                env=env, check=True, stdout=subprocess.DEVNULL,
            )
            for _ in range(60):
                if subprocess.run(["docker", "exec", name, "pg_isready", "-h", "127.0.0.1", "-U", "qa", "-d", "qa"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                    break
                time.sleep(1)
            else:
                raise RuntimeError("PostgreSQL QA unavailable")
            port = subprocess.check_output(["docker", "port", name, "5432/tcp"], text=True).strip().rsplit(":", 1)[1]
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                http_port = sock.getsockname()[1]
            env.update(DATABASE_URL=f"postgres://qa:{env['POSTGRES_PASSWORD']}@127.0.0.1:{port}/qa",
                       DB_CONNECTION="postgres", APP_URL=f"http://127.0.0.1:{http_port}",
                       SERVER_HOST="127.0.0.1", SERVER_PORT=str(http_port), APP_ENV="testing", APP_DEBUG="false")
            subprocess.run(["target/release/ems2-rust", "migrate", "--force"], env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
            sql = """CREATE EXTENSION pgcrypto;
                INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja)
                VALUES ('QA Director',crypt('1234',gen_salt('bf')),1,1,'Director','roxwood','general_practitioner','Executive','1998-04-28','qa/contract.png');
                INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_masuk,tanggal_naik_co_asst,file_ktp,file_kta,file_skb,sertifikat_class_paramedic,sertifikat_class_co_asst)
                VALUES ('QA Medic',crypt('1234',gen_salt('bf')),1,1,'Staff','roxwood','co_asst','2020-01-01','2024-03-03','qa','qa','qa','qa','qa');"""
            subprocess.run(["docker", "exec", "-i", name, "psql", "-U", "qa", "-d", "qa", "-v", "ON_ERROR_STOP=1"],
                           input=sql, text=True, stdout=log, stderr=subprocess.STDOUT, check=True)
            server = subprocess.Popen(["target/release/ems2-rust"], env=env, stdout=log, stderr=subprocess.STDOUT)
            for _ in range(60):
                try:
                    urllib.request.urlopen(env["APP_URL"] + "/login", timeout=2).close()
                    break
                except OSError:
                    time.sleep(1)
            else:
                raise RuntimeError("QA server unavailable")
            script = """
                const {chromium}=require(process.env.PLAYWRIGHT_CORE_PATH);
                const assert=require('node:assert/strict');
                (async()=>{
                    const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH,args:['--no-sandbox']});
                    try {
                        const context=await browser.newContext();
                        const page=await context.newPage(); let errors=0;
                        page.on('pageerror',()=>errors++);
                        await page.goto(process.env.APP_URL+'/login');
                        await page.locator('#auth-login-name').fill('QA Director');
                        await page.locator('#auth-login-pin').fill('1234');
                        await page.getByRole('button',{name:/sign in|masuk/i}).click();
                        await page.waitForURL('**/dashboard**');
                        for (const width of [390,768,1440]) {
                            await page.setViewportSize({width,height:850});
                            await page.goto(process.env.APP_URL+'/dashboard/forensic-medics');
                            await page.getByRole('heading',{name:'Forensic Medical Staff'}).waitFor();
                            const headers=await page.getByRole('columnheader').allTextContents();
                            assert.equal(headers.length,12);
                            assert.ok(headers.includes('Certificate Status'));
                            assert.ok(await page.getByText('5 syarat terpenuhi').isVisible());
                            assert.equal(errors,0);
                            console.log('Viewport '+width+' passed');
                        }
                        await context.close();
                    } finally { await browser.close(); }
                })().catch(e=>{console.error(e.message);process.exitCode=1});
            """
            subprocess.run(["node"], input=script, env=env, text=True, check=True)
        except Exception:
            log.seek(0)
            print("".join(log.readlines()[-12:]))
            raise
        finally:
            if server:
                server.terminate()
                server.wait(timeout=25)
            subprocess.run(["docker", "stop", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    main()
