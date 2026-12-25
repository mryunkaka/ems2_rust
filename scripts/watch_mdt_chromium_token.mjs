import { execFileSync } from 'node:child_process';
import { chmod, readFile, readdir, rename, stat, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

const home = os.homedir();
const levelDbPath = path.join(
  home,
  'snap/chromium/common/chromium/Default/Local Storage/leveldb',
);
const envPath = path.resolve('/mnt/project/ems2-rust/.env');
const intervalMs = 2000;
let scanStats = { operations: 0, mdtTokenOperations: 0 };

function readVarint(buffer, cursor) {
  let value = 0;
  let shift = 0;

  for (;;) {
    if (cursor.offset >= buffer.length || shift > 28) {
      throw new Error('Invalid LevelDB varint');
    }
    const byte = buffer[cursor.offset++];
    value |= (byte & 0x7f) << shift;
    if ((byte & 0x80) === 0) return value;
    shift += 7;
  }
}

function readBatch(batch) {
  if (batch.length < 12) return [];

  let sequence = batch.readBigUInt64LE(0);
  const count = batch.readUInt32LE(8);
  const cursor = { offset: 12 };
  const operations = [];

  for (let index = 0; index < count; index += 1) {
    const tag = batch[cursor.offset++];
    const keyLength = readVarint(batch, cursor);
    const key = batch.subarray(cursor.offset, cursor.offset + keyLength);
    cursor.offset += keyLength;

    if (tag === 1) {
      const valueLength = readVarint(batch, cursor);
      const value = batch.subarray(cursor.offset, cursor.offset + valueLength);
      cursor.offset += valueLength;
      operations.push({ sequence, key: key.toString(), value });
    } else if (tag === 0) {
      operations.push({ sequence, key: key.toString(), value: null });
    } else {
      return operations;
    }
    sequence += 1n;
  }

  return operations;
}

function readLog(buffer) {
  const operations = [];
  const blockSize = 32 * 1024;
  let fragments = [];

  for (let blockStart = 0; blockStart < buffer.length; blockStart += blockSize) {
    const blockEnd = Math.min(blockStart + blockSize, buffer.length);
    let offset = blockStart;

    while (offset + 7 <= blockEnd) {
      const length = buffer.readUInt16LE(offset + 4);
      const type = buffer[offset + 6];
      if (length === 0 && type === 0) break;
      if (length > blockEnd - offset - 7) break;

      const fragment = buffer.subarray(offset + 7, offset + 7 + length);
      if (type === 1) {
        operations.push(...readBatch(fragment));
        fragments = [];
      } else if (type === 2) {
        fragments = [fragment];
      } else if (type === 3 && fragments.length) {
        fragments.push(fragment);
      } else if (type === 4 && fragments.length) {
        fragments.push(fragment);
        operations.push(...readBatch(Buffer.concat(fragments)));
        fragments = [];
      } else {
        fragments = [];
      }

      offset += 7 + length;
    }
  }

  return operations;
}

async function latestMdtToken() {
  const entries = await readdir(levelDbPath, { withFileTypes: true });
  const logFiles = entries.filter(entry => entry.isFile() && entry.name.endsWith('.log'));
  let latest = null;
  scanStats = { operations: 0, mdtTokenOperations: 0 };

  for (const entry of logFiles) {
    const operations = readLog(await readFile(path.join(levelDbPath, entry.name)));
    for (const operation of operations) {
      scanStats.operations += 1;
      if (
        !operation.key.includes('https://mdt.imeroleplay.com') ||
        !operation.key.endsWith('\0\x01mdt_token')
      ) continue;
      scanStats.mdtTokenOperations += 1;

      if (!latest || operation.sequence > latest.sequence) latest = operation;
    }
  }

  if (!latest) return null;
  if (latest.value === null) return '';

  const encoded = latest.value;
  const token = encoded[0] === 1 ? encoded.subarray(1).toString('utf8') : '';
  return /^[a-f0-9]{64}$/i.test(token) ? token : null;
}

async function updateBackendToken(token) {
  const current = await readFile(envPath, 'utf8');
  const lines = current.split(/\r?\n/);
  const index = lines.findIndex(line => line.startsWith('MDT_API_TOKEN='));
  if (index < 0) throw new Error('MDT_API_TOKEN is missing from .env');

  const currentToken = lines[index].slice('MDT_API_TOKEN='.length).trim();
  if (currentToken === token) return false;

  const fileStat = await stat(envPath);
  lines[index] = `MDT_API_TOKEN=${token}`;
  const temporaryPath = `${envPath}.mdt-token.tmp`;
  await writeFile(temporaryPath, lines.join('\n'), { mode: fileStat.mode & 0o777 });
  await chmod(temporaryPath, fileStat.mode & 0o777);
  await rename(temporaryPath, envPath);
  return true;
}

async function checkForTokenChange() {
  const token = await latestMdtToken();
  if (token === null) return;

  const changed = await updateBackendToken(token);
  if (!changed) return;

  console.info('MDT browser session changed; restarting the EMS backend with the updated credential.');
  execFileSync('systemctl', ['--user', 'restart', 'ems2-rust.service'], { stdio: 'ignore' });
}

async function main() {
  if (process.argv.includes('--status')) {
    const token = await latestMdtToken();
    const current = (await readFile(envPath, 'utf8')).match(/^MDT_API_TOKEN=(.*)$/m)?.[1]?.trim();
    console.info(`Scanned ${scanStats.operations} LevelDB operations and ${scanStats.mdtTokenOperations} MDT token updates.`);
    console.info(
      token === null
        ? 'No MDT token found in the Chromium LevelDB log.'
        : token === current
          ? 'Chromium token is present and matches the backend configuration.'
          : 'Chromium token is present and differs from the backend configuration.',
    );
    return;
  }

  if (process.argv.includes('--once')) {
    await checkForTokenChange();
    console.info('MDT Chromium token check completed.');
    return;
  }

  for (;;) {
    try {
      await checkForTokenChange();
    } catch (error) {
      console.error(`MDT Chromium token watcher: ${error.message}`);
    }
    await new Promise(resolve => setTimeout(resolve, intervalMs));
  }
}

main().catch(error => {
  console.error(`MDT Chromium token watcher stopped: ${error.message}`);
  process.exitCode = 1;
});
