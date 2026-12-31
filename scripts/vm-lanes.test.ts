import { spawn, spawnSync } from 'node:child_process';
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

const VM_SRC_DIR = join(homedir(), '.config/kalem/vm');
const HAS_VM_SCRIPTS =
  existsSync(join(VM_SRC_DIR, 'vm-session.sh')) &&
  existsSync(join(VM_SRC_DIR, 'vm-build.sh')) &&
  existsSync(join(VM_SRC_DIR, 'vm-e2e.sh'));

const SCRATCH = '/tmp/kalem-scratch/vm-lanes';
const createdRoots: string[] = [];

afterEach(() => {
  while (createdRoots.length > 0) {
    const dir = createdRoots.pop()!;
    rmSync(dir, { recursive: true, force: true });
  }
});

function writeExe(path: string, content: string) {
  writeFileSync(path, content, { mode: 0o755 });
  chmodSync(path, 0o755);
}

function pidAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

async function waitFor(pred: () => boolean, timeoutMs = 8000, stepMs = 40): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (pred()) return true;
    await new Promise((r) => setTimeout(r, stepMs));
  }
  return pred();
}

function runAsync(
  cmd: string,
  args: string[],
  env: NodeJS.ProcessEnv,
): Promise<{ status: number | null; stdout: string; stderr: string }> {
  return new Promise((resolve) => {
    const child = spawn(cmd, args, { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (d) => {
      stdout += String(d);
    });
    child.stderr.on('data', (d) => {
      stderr += String(d);
    });
    child.on('close', (code) => resolve({ status: code, stdout, stderr }));
  });
}

function makeVmFixture() {
  mkdirSync(SCRATCH, { recursive: true });
  const root = mkdtempSync(join(SCRATCH, 'case-'));
  createdRoots.push(root);
  const vmDir = join(root, 'vm');
  const binDir = join(root, 'bin');
  const stateDir = join(root, 'state');
  const remoteHome = join(root, 'remote-home');
  const repoDir = join(root, 'repo');

  mkdirSync(vmDir, { recursive: true });
  mkdirSync(binDir, { recursive: true });
  mkdirSync(stateDir, { recursive: true });
  mkdirSync(join(remoteHome, '.cargo'), { recursive: true });
  mkdirSync(join(remoteHome, '.bun/bin'), { recursive: true });
  mkdirSync(join(remoteHome, 'kalem-vm-builds/workspace'), { recursive: true });
  mkdirSync(join(repoDir, 'scripts'), { recursive: true });

  writeFileSync(join(remoteHome, '.cargo/env'), 'export PATH="$PATH"\n');
  writeFileSync(join(vmDir, '.vm-known-hosts.test-vm'), 'test-vm ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITEST\n');
  writeFileSync(join(vmDir, 'fake-key'), 'fake-key\n', { mode: 0o600 });
  writeExe(join(vmDir, 'vm-fonts.sh'), '#!/usr/bin/env bash\nexit 0\n');

  if (HAS_VM_SCRIPTS) {
    copyFileSync(join(VM_SRC_DIR, 'vm-session.sh'), join(vmDir, 'vm-session.sh'));
    copyFileSync(join(VM_SRC_DIR, 'vm-build.sh'), join(vmDir, 'vm-build.sh'));
    copyFileSync(join(VM_SRC_DIR, 'vm-e2e.sh'), join(vmDir, 'vm-e2e.sh'));
    chmodSync(join(vmDir, 'vm-build.sh'), 0o755);
    chmodSync(join(vmDir, 'vm-e2e.sh'), 0o755);
  }

  writeFileSync(join(stateDir, 'vm-status'), 'TERMINATED\n');
  writeFileSync(join(stateDir, 'start-count'), '0\n');
  writeFileSync(join(stateDir, 'stop-count'), '0\n');
  writeFileSync(join(stateDir, 'events.log'), '');

  writeExe(
    join(vmDir, 'vm.sh'),
    `#!/usr/bin/env bash
set -euo pipefail
S=${JSON.stringify(stateDir)}
inc() {
  local f="$S/$1" n=0
  [ -f "$f" ] && n=$(cat "$f")
  printf '%s\\n' "$((n + 1))" >"$f"
}
case "\${1:-}" in
  start)
    printf 'start-enter\\n' >>"$S/events.log"
    if [ -f "$S/start-delay" ]; then sleep "$(cat "$S/start-delay")"; fi
    inc start-count
    printf 'start\\n' >>"$S/events.log"
    printf 'RUNNING\\n' >"$S/vm-status"
    echo "127.0.0.1"
    ;;
  stop)
    inc stop-count
    printf 'stop\\n' >>"$S/events.log"
    if [ -f "$S/stop-fail-count" ]; then
      rem=$(cat "$S/stop-fail-count")
      if [ "$rem" -gt 0 ]; then
        printf '%s\\n' "$((rem - 1))" >"$S/stop-fail-count"
        printf 'stop-failed\\n' >>"$S/events.log"
        exit 1
      fi
    fi
    printf 'TERMINATED\\n' >"$S/vm-status"
    echo stopped
    ;;
  status)
    cat "$S/vm-status"
    ;;
  ip)
    echo "127.0.0.1"
    ;;
  *)
    exit 2
    ;;
esac
`,
  );

  writeExe(
    join(binDir, 'gcloud'),
    `#!/usr/bin/env bash
set -euo pipefail
S=${JSON.stringify(stateDir)}
if [[ "$*" == *"instances list"* ]]; then
  echo "us-central1-a"
  exit 0
fi
if [[ "$*" == *"status,networkInterfaces"* ]]; then
  st=$(cat "$S/vm-status")
  echo "\${st}|127.0.0.1"
  exit 0
fi
echo "12345|2026-12-31T00:00:00Z|e2-highcpu-32|kalem-grid-e2"
`,
  );

  writeExe(
    join(binDir, 'ssh'),
    `#!/usr/bin/env bash
set -euo pipefail
S=${JSON.stringify(stateDir)}
RHOME=${JSON.stringify(remoteHome)}
while [ "$#" -gt 0 ]; do
  case "$1" in
    -i|-o) shift 2 ;;
    *) break ;;
  esac
done
target=\${1:-}
shift || true
cmd="\${*}"
if [ -f "$S/ssh-fail-all" ]; then
  exit 255
fi
if [ "$cmd" = "true" ]; then
  exit 0
fi
if [ -f "$S/ssh-drop-sentinel" ] && [[ "$cmd" == *"setsid --wait bash -s"* ]]; then
  cat >/dev/null
  printf 'FP:vm_os=ubuntu-24.04\\nFP:rustc=rustc 1.99.1\\nFP:cargo_xwin=cargo-xwin 0.23.1\\nFP:clang=clang 18\\nFP:makensis=v3.09\\nFP:bun=1.3.14\\n'
  exit 0
fi
HOME="$RHOME" bash -c "$cmd"
`,
  );

  writeExe(
    join(binDir, 'rsync'),
    `#!/usr/bin/env bash
set -euo pipefail
S=${JSON.stringify(stateDir)}
RHOME=${JSON.stringify(remoteHome)}
if [ -f "$S/check-dead-pid" ]; then
  chk=$(cat "$S/check-dead-pid")
  if kill -0 "$chk" 2>/dev/null; then
    printf 'orphan-alive-at-rsync\\n' >>"$S/events.log"
    exit 99
  fi
  printf 'orphan-dead-before-rsync\\n' >>"$S/events.log"
fi
src="" dst=""
for a in "$@"; do
  case "$a" in
    -*) ;;
    ssh*) ;;
    *)
      if [ -z "$src" ]; then src=$a; else dst=$a; fi
      ;;
  esac
done
if [[ "$dst" == *"kalem-grid-vm@"* ]]; then
  rel=\${dst#*~/}
  mkdir -p "$RHOME/$rel"
  cp -a "$src"/. "$RHOME/$rel"/ 2>/dev/null || true
fi
exit 0
`,
  );

  writeExe(join(binDir, 'scp'), '#!/usr/bin/env bash\nexit 0\n');
  writeExe(join(binDir, 'rustc'), '#!/usr/bin/env bash\necho "rustc 1.99.1 (test)"\n');
  writeExe(join(binDir, 'cargo'), '#!/usr/bin/env bash\necho "cargo-xwin-xwin 0.23.1"\n');
  writeExe(join(binDir, 'clang'), '#!/usr/bin/env bash\necho "Ubuntu clang version 18.1.3"\n');
  writeExe(join(binDir, 'makensis'), '#!/usr/bin/env bash\necho "v3.09-4"\n');
  writeExe(join(binDir, 'bun'), '#!/usr/bin/env bash\necho "1.3.14"\n');

  writeExe(
    join(repoDir, 'scripts/clippy-matrix.sh'),
    `#!/usr/bin/env bash
set -euo pipefail
S=${JSON.stringify(stateDir)}
if [ -f "$S/step-hold" ]; then
  touch "$S/step-started"
  while [ -f "$S/step-hold" ]; do sleep 0.05; done
fi
if [ -f "$S/step-exit-code" ]; then
  exit "$(cat "$S/step-exit-code")"
fi
exit 0
`,
  );

  spawnSync('git', ['init', '-q'], { cwd: repoDir });
  spawnSync('git', ['config', 'user.email', 'test@kalem.test'], { cwd: repoDir });
  spawnSync('git', ['config', 'user.name', 'test'], { cwd: repoDir });
  spawnSync('git', ['add', '-A'], { cwd: repoDir });
  spawnSync('git', ['-c', 'commit.gpgsign=false', 'commit', '-qm', 'init'], { cwd: repoDir });

  const env: NodeJS.ProcessEnv = {
    ...process.env,
    PATH: `${binDir}:${process.env.PATH ?? ''}`,
    KALEM_VM: 'test-vm',
    KALEM_GCLOUD_BIN: join(binDir, 'gcloud'),
    KALEM_VM_SSH_KEY: join(vmDir, 'fake-key'),
    KALEM_VM_WATCHDOG_POLL_SECS: '0.15',
    KALEM_VM_STOP_RETRY_SECS: '0.1',
    KALEM_VM_SSH_RETRY_SECS: '0.05',
  };

  return {
    root,
    vmDir,
    binDir,
    stateDir,
    remoteHome,
    repoDir,
    env,
    sessionFile: join(vmDir, '.vm-session.test-vm'),
    gridsLock: join(vmDir, '.vm-grids.lock'),
    sessionLock: join(vmDir, '.vm-session.lock'),
    readInt: (name: string) => Number(readFileSync(join(stateDir, name), 'utf8').trim()),
    readStatus: () => readFileSync(join(stateDir, 'vm-status'), 'utf8').trim(),
    events: () => readFileSync(join(stateDir, 'events.log'), 'utf8').trim().split('\n').filter(Boolean),
  };
}

describe('VM 2-way lane lifecycle and gate barrier fault matrix', { timeout: 30_000 }, () => {
  describe.runIf(HAS_VM_SCRIPTS)('vm-session / vm-build / vm-e2e lifecycle', () => {
    it('1. simultaneous vm-build and vm-e2e acquisitions share one VM start', async () => {
      const f = makeVmFixture();
      const sessionId = `20261231T000000Z-${process.pid}`;
      const script = `
        set -euo pipefail
        here=${JSON.stringify(f.vmDir)}
        VM=test-vm
        G=${JSON.stringify(join(f.binDir, 'gcloud'))}
        P=test
        KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
        LOCK_FILE="$here/.vm-grids.lock"
        source "$here/vm-session.sh"
        lane=$1
        exec 8>"$LOCK_FILE"; flock -s 8
        exec 9>"$here/.vm-lane-\${lane}.lock"; flock -x 9
        out=$(mktemp)
        vm_session_acquire ${JSON.stringify(sessionId)} "$lane" "$out"
        cat "$out"
        rm -f "$out"
        sleep 0.3
        vm_session_release_and_maybe_stop 0
      `;
      const [a, b] = await Promise.all([
        runAsync('bash', ['-c', script, '_', 'build'], f.env),
        runAsync('bash', ['-c', script, '_', 'e2e'], f.env),
      ]);
      expect(a.status).toBe(0);
      expect(b.status).toBe(0);
      expect(a.stdout.trim()).toBe('127.0.0.1');
      expect(b.stdout.trim()).toBe('127.0.0.1');
      expect(f.readInt('start-count')).toBe(1);
      expect(f.readStatus()).toBe('RUNNING');
      spawnSync(join(f.vmDir, 'vm-build.sh'), ['end-session', '--session', sessionId], { env: f.env });
      expect(f.readStatus()).toBe('TERMINATED');
    });

    it('2 & 3. end-session while a lane holds shared lock defers stop to last lane and is idempotent', async () => {
      const f = makeVmFixture();
      const sessionId = `20261231T000001Z-${process.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      writeFileSync(holdFile, '1');

      const laneScript = `
        set -euo pipefail
        here=${JSON.stringify(f.vmDir)}
        VM=test-vm
        G=${JSON.stringify(join(f.binDir, 'gcloud'))}
        P=test
        KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
        LOCK_FILE="$here/.vm-grids.lock"
        source "$here/vm-session.sh"
        exec 8>"$LOCK_FILE"; flock -s 8
        exec 9>"$here/.vm-lane-build.lock"; flock -x 9
        vm_session_acquire ${JSON.stringify(sessionId)} build /dev/null
        touch ${JSON.stringify(readyFile)}
        while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
        vm_session_release_and_maybe_stop 0
      `;
      const lane = runAsync('bash', ['-c', laneScript], f.env);
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);
      expect(f.readStatus()).toBe('RUNNING');

      const end1 = spawnSync(join(f.vmDir, 'vm-build.sh'), ['end-session', '--session', sessionId], { env: f.env });
      const end2 = spawnSync(join(f.vmDir, 'vm-e2e.sh'), ['end-session', '--session', sessionId], { env: f.env });
      expect(end1.status).toBe(0);
      expect(end2.status).toBe(0);
      expect(f.readStatus()).toBe('RUNNING');
      expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=1');

      rmSync(holdFile);
      expect((await lane).status).toBe(0);
      expect(f.readStatus()).toBe('TERMINATED');
      expect(f.readInt('stop-count')).toBe(1);
      expect(existsSync(f.sessionFile)).toBe(false);

      const end3 = spawnSync(join(f.vmDir, 'vm-build.sh'), ['end-session', '--session', sessionId], { env: f.env });
      expect(end3.status).toBe(0);
      expect(f.readInt('stop-count')).toBe(1);
    });

    it('4. exclusive maintenance caller waits for shared lanes and cannot stop VM mid-lane', async () => {
      const f = makeVmFixture();
      const sessionId = `20261231T000002Z-${process.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      const maintDone = join(f.stateDir, 'maint-done');
      writeFileSync(holdFile, '1');

      const laneScript = `
        set -euo pipefail
        here=${JSON.stringify(f.vmDir)}
        VM=test-vm
        G=${JSON.stringify(join(f.binDir, 'gcloud'))}
        P=test
        KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
        LOCK_FILE="$here/.vm-grids.lock"
        source "$here/vm-session.sh"
        exec 8>"$LOCK_FILE"; flock -s 8
        exec 9>"$here/.vm-lane-build.lock"; flock -x 9
        vm_session_acquire ${JSON.stringify(sessionId)} build /dev/null
        touch ${JSON.stringify(readyFile)}
        while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
        vm_session_release_and_maybe_stop 0
      `;
      const maintScript = `
        set -euo pipefail
        exec 9>${JSON.stringify(f.gridsLock)}
        flock 9
        KALEM_VM=test-vm ${JSON.stringify(join(f.vmDir, 'vm.sh'))} stop >/dev/null
        touch ${JSON.stringify(maintDone)}
      `;
      const lane = runAsync('bash', ['-c', laneScript], f.env);
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);

      const maint = runAsync('bash', ['-c', maintScript], f.env);
      await new Promise((r) => setTimeout(r, 250));
      expect(existsSync(maintDone)).toBe(false);
      expect(f.readStatus()).toBe('RUNNING');

      rmSync(holdFile);
      expect((await lane).status).toBe(0);
      expect((await maint).status).toBe(0);
      expect(existsSync(maintDone)).toBe(true);
      expect(f.readStatus()).toBe('TERMINATED');
    });

    it('5. gate SIGKILL triggers watchdog stop once active lanes exit without deadlocking .vm-session.lock', async () => {
      const f = makeVmFixture();
      const fakeGate = spawn('sleep', ['60'], { stdio: 'ignore' });
      const sessionId = `20261231T000003Z-${fakeGate.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      writeFileSync(holdFile, '1');

      const laneScript = `
        set -euo pipefail
        here=${JSON.stringify(f.vmDir)}
        VM=test-vm
        G=${JSON.stringify(join(f.binDir, 'gcloud'))}
        P=test
        KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
        LOCK_FILE="$here/.vm-grids.lock"
        source "$here/vm-session.sh"
        exec 8>"$LOCK_FILE"; flock -s 8
        exec 9>"$here/.vm-lane-e2e.lock"; flock -x 9
        vm_session_acquire ${JSON.stringify(sessionId)} e2e /dev/null
        touch ${JSON.stringify(readyFile)}
        while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
        vm_session_release_and_maybe_stop 0
      `;
      const lane = runAsync('bash', ['-c', laneScript], f.env);
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);

      fakeGate.kill('SIGKILL');
      await new Promise((r) => fakeGate.once('exit', r));
      expect(await waitFor(() => existsSync(f.sessionFile) && readFileSync(f.sessionFile, 'utf8').includes('stop_requested=1'))).toBe(true);
      expect(f.readStatus()).toBe('RUNNING');

      rmSync(holdFile);
      expect((await lane).status).toBe(0);
      expect(await waitFor(() => f.readStatus() === 'TERMINATED' && !existsSync(f.sessionFile))).toBe(true);
    });

    it('6. stale or recycled PID (mismatched gate_start) does not keep VM alive', async () => {
      const f = makeVmFixture();
      const aliveProcess = spawn('sleep', ['60'], { stdio: 'ignore' });
      try {
        const sessionId = `20261231T000004Z-${aliveProcess.pid}`;
        writeFileSync(join(f.stateDir, 'vm-status'), 'RUNNING\n');
        const spawnScript = `
          set -euo pipefail
          here=${JSON.stringify(f.vmDir)}
          VM=test-vm
          G=${JSON.stringify(join(f.binDir, 'gcloud'))}
          P=test
          KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
          LOCK_FILE="$here/.vm-grids.lock"
          source "$here/vm-session.sh"
          boot=$(vm_boot_id)
          vm_session_write ${JSON.stringify(sessionId)} 127.0.0.1 gen-recycle 0 ${aliveProcess.pid} 999999999 "$boot"
          vm_session_spawn_watchdog ${JSON.stringify(sessionId)} gen-recycle ${aliveProcess.pid} 999999999 "$boot"
        `;
        const r = spawnSync('bash', ['-c', spawnScript], { env: f.env });
        expect(r.status).toBe(0);
        expect(await waitFor(() => f.readStatus() === 'TERMINATED' && !existsSync(f.sessionFile))).toBe(true);
      } finally {
        aliveProcess.kill('SIGKILL');
      }
    });

    it('7. failed vm.sh stop retains session file with stop_requested=1 and retries until TERMINATED', async () => {
      const f = makeVmFixture();
      const fakeGate = spawn('sleep', ['60'], { stdio: 'ignore' });
      const sessionId = `20261231T000005Z-${fakeGate.pid}`;
      writeFileSync(join(f.stateDir, 'stop-fail-count'), '2\n');
      try {
        const acq = spawnSync(
          'bash',
          [
            '-c',
            `set -euo pipefail
            here=${JSON.stringify(f.vmDir)}
            VM=test-vm G=${JSON.stringify(join(f.binDir, 'gcloud'))} P=test KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
            LOCK_FILE="$here/.vm-grids.lock"
            source "$here/vm-session.sh"
            exec 8>"$LOCK_FILE"; flock -s 8
            exec 9>"$here/.vm-lane-build.lock"; flock -x 9
            vm_session_acquire ${JSON.stringify(sessionId)} build /dev/null
            vm_session_release_and_maybe_stop 0`,
          ],
          { env: f.env },
        );
        expect(acq.status).toBe(0);

        spawnSync(join(f.vmDir, 'vm-build.sh'), ['end-session', '--session', sessionId], { env: f.env });
        expect(f.readStatus()).toBe('RUNNING');
        expect(existsSync(f.sessionFile)).toBe(true);
        expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=1');

        expect(await waitFor(() => f.readStatus() === 'TERMINATED' && !existsSync(f.sessionFile))).toBe(true);
        expect(f.readInt('stop-count')).toBeGreaterThanOrEqual(3);
      } finally {
        fakeGate.kill('SIGKILL');
      }
    });

    it('8. transient SSH hiccup on one lane does NOT stop VM under another active lane', async () => {
      const f = makeVmFixture();
      const sessionId = `20261231T000006Z-${process.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      writeFileSync(holdFile, '1');

      const laneA = runAsync(
        'bash',
        [
          '-c',
          `set -euo pipefail
          here=${JSON.stringify(f.vmDir)}
          VM=test-vm G=${JSON.stringify(join(f.binDir, 'gcloud'))} P=test KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
          LOCK_FILE="$here/.vm-grids.lock"
          source "$here/vm-session.sh"
          exec 8>"$LOCK_FILE"; flock -s 8
          exec 9>"$here/.vm-lane-e2e.lock"; flock -x 9
          vm_session_acquire ${JSON.stringify(sessionId)} e2e /dev/null
          touch ${JSON.stringify(readyFile)}
          while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
          vm_session_release_and_maybe_stop 0`,
        ],
        f.env,
      );
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);

      writeFileSync(join(f.stateDir, 'ssh-fail-all'), '1\n');
      const laneB = spawnSync(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir, '--session', sessionId],
        { env: f.env, encoding: 'utf8' },
      );
      expect(laneB.status).toBe(75);
      expect(f.readStatus()).toBe('RUNNING');
      expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=0');

      rmSync(join(f.stateDir, 'ssh-fail-all'));
      rmSync(holdFile);
      expect((await laneA).status).toBe(0);
      expect(f.readStatus()).toBe('RUNNING');
      spawnSync(join(f.vmDir, 'vm-build.sh'), ['end-session', '--session', sessionId], { env: f.env });
      expect(f.readStatus()).toBe('TERMINATED');
    });

    it('9. verified tagged orphan PGID is killed strictly before rsync mutation and held lock quarantines', () => {
      const f = makeVmFixture();
      const orphanOut = spawnSync(
        'bash',
        ['-c', 'KALEM_VM_LANE_MARKER="kalem-lane-build:old-tok" setsid sleep 60 </dev/null >/dev/null 2>&1 & echo $!'],
        { encoding: 'utf8' },
      );
      const pid = Number(orphanOut.stdout.trim());
      expect(pid).toBeGreaterThan(1);
      try {
        const stat = readFileSync(`/proc/${pid}/stat`, 'utf8');
        const startTicks = stat.slice(stat.lastIndexOf(') ') + 2).trim().split(/\s+/)[19];
        const bootId = readFileSync('/proc/sys/kernel/random/boot_id', 'utf8').trim();
        writeFileSync(
          join(f.remoteHome, 'kalem-vm-builds/.active-pgid.build'),
          `${pid} ${startTicks} ${bootId} old-tok\n`,
        );
        writeFileSync(join(f.stateDir, 'check-dead-pid'), `${pid}\n`);

        const fpOut = join(f.root, 'fp.txt');
        const res = spawnSync(
          join(f.vmDir, 'vm-build.sh'),
          ['run', '--step', 'cargo-clippy', '--repo', f.repoDir, '--fp-out', fpOut],
          { env: f.env, encoding: 'utf8' },
        );
        expect(res.status).toBe(0);
        expect(f.events()).toContain('orphan-dead-before-rsync');
        expect(readFileSync(fpOut, 'utf8')).toContain('rustc=rustc 1.99.1');
        expect(pidAlive(pid)).toBe(false);

        rmSync(join(f.stateDir, 'check-dead-pid'));
        const holder = spawn('bash', [
          '-c',
          `exec 7>${JSON.stringify(join(f.remoteHome, 'kalem-vm-builds/.lane-build.lock'))}; flock 7; sleep 30`,
        ], { stdio: 'ignore' });
        try {
          const busyRes = spawnSync(
            join(f.vmDir, 'vm-build.sh'),
            ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
            { env: f.env, encoding: 'utf8' },
          );
          expect(busyRes.status).toBe(75);
          expect(busyRes.stderr).toContain('quarantining');
        } finally {
          holder.kill('SIGKILL');
        }
      } finally {
        try {
          process.kill(-pid, 'SIGKILL');
        } catch {}
      }
    });

    it('10. recycled or wrong-lane PGID fails each independent identity check (boot_id, start_ticks, lane marker) without killing', () => {
      const f = makeVmFixture();
      const innocentOut = spawnSync(
        'bash',
        ['-c', 'KALEM_VM_LANE_MARKER="kalem-lane-build:tok-a" setsid sleep 60 </dev/null >/dev/null 2>&1 & echo $!'],
        { encoding: 'utf8' },
      );
      const pid = Number(innocentOut.stdout.trim());
      expect(pid).toBeGreaterThan(1);
      try {
        const stat = readFileSync(`/proc/${pid}/stat`, 'utf8');
        const startTicks = stat.slice(stat.lastIndexOf(') ') + 2).trim().split(/\s+/)[19];
        const bootId = readFileSync('/proc/sys/kernel/random/boot_id', 'utf8').trim();
        const pgidFile = join(f.remoteHome, 'kalem-vm-builds/.active-pgid.build');

        for (const badLine of [
          `${pid} ${startTicks} wrong-boot-id tok-a\n`,
          `${pid} 999999999 ${bootId} tok-a\n`,
          `${pid} ${startTicks} ${bootId} wrong-tok\n`,
        ]) {
          writeFileSync(pgidFile, badLine);
          const res = spawnSync(
            join(f.vmDir, 'vm-build.sh'),
            ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
            { env: f.env, encoding: 'utf8' },
          );
          expect(res.status).toBe(75);
          expect(res.stderr).toContain('uncertain PGID ownership');
          expect(pidAlive(pid)).toBe(true);
        }
      } finally {
        try {
          process.kill(-pid, 'SIGKILL');
        } catch {}
      }
    });

    it('11. concurrent session replacement cannot clear stop_requested=1 while another lane holds .vm-grids.lock', async () => {
      const f = makeVmFixture();
      const s1 = `20261231T000010Z-${process.pid}`;
      const s2 = `20261231T000011Z-${process.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      writeFileSync(holdFile, '1');

      const lane1 = runAsync(
        'bash',
        [
          '-c',
          `set -euo pipefail
          here=${JSON.stringify(f.vmDir)}
          VM=test-vm G=${JSON.stringify(join(f.binDir, 'gcloud'))} P=test KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
          LOCK_FILE="$here/.vm-grids.lock"
          source "$here/vm-session.sh"
          exec 8>"$LOCK_FILE"; flock -s 8
          exec 9>"$here/.vm-lane-e2e.lock"; flock -x 9
          vm_session_acquire ${JSON.stringify(s1)} e2e /dev/null
          touch ${JSON.stringify(readyFile)}
          while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
          vm_session_release_and_maybe_stop 0`,
        ],
        f.env,
      );
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);

      spawnSync(join(f.vmDir, 'vm-e2e.sh'), ['end-session', '--session', s1], { env: f.env });
      expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=1');

      const intruder = spawnSync(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir, '--session', s2],
        { env: f.env, encoding: 'utf8' },
      );
      expect(intruder.status).toBe(75);
      expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=1');
      expect(readFileSync(f.sessionFile, 'utf8')).toContain(`session=${s1}`);
      expect(f.readStatus()).toBe('RUNNING');

      rmSync(holdFile);
      expect((await lane1).status).toBe(0);
      expect(f.readStatus()).toBe('TERMINATED');
    });

    it('12. genuine remote failure with completion sentinel and zero oom_kill fails closed without fallback (exit 101)', () => {
      const f = makeVmFixture();
      writeFileSync(join(f.stateDir, 'step-exit-code'), '101\n');
      const fpOut = join(f.root, 'fp-fail.txt');
      const res = spawnSync(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir, '--fp-out', fpOut],
        { env: f.env, encoding: 'utf8' },
      );
      expect(res.status).toBe(101);
      expect(res.stdout).toContain('VM_BUILD_FAIL=');
      expect(res.stdout).toContain('oom_delta=0');
    });

    it('14. missing completion sentinel on exit 0 refuses fake PASS with exit 75', () => {
      const f = makeVmFixture();
      writeFileSync(join(f.stateDir, 'ssh-drop-sentinel'), '1\n');
      const res = spawnSync(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
        { env: f.env, encoding: 'utf8' },
      );
      expect(res.status).toBe(75);
      expect(res.stderr).toContain('without completion sentinel; refusing fake PASS');
    });

    it('16. SIGTERM during delayed VM boot exits quickly without self-deadlock and stops VM', async () => {
      const f = makeVmFixture();
      writeFileSync(join(f.stateDir, 'start-delay'), '0.8\n');
      const child = spawn(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
        { env: f.env, stdio: 'ignore' },
      );
      expect(await waitFor(() => f.events().includes('start-enter'))).toBe(true);
      const t0 = Date.now();
      child.kill('SIGTERM');
      const code = await new Promise<number | null>((r) => child.once('close', r));
      const elapsedMs = Date.now() - t0;
      expect(code).toBe(143);
      expect(elapsedMs).toBeLessThan(4000);
      expect(await waitFor(() => f.readStatus() === 'TERMINATED' && !existsSync(f.sessionFile))).toBe(true);
    });

    it('17. SIGKILL during delayed VM boot waits for in-flight start to settle and then stops VM', async () => {
      const f = makeVmFixture();
      writeFileSync(join(f.stateDir, 'start-delay'), '0.8\n');
      const child = spawn(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
        { env: f.env, stdio: 'ignore' },
      );
      expect(await waitFor(() => f.events().includes('start-enter'))).toBe(true);
      child.kill('SIGKILL');
      await new Promise((r) => child.once('close', r));
      expect(await waitFor(() => f.events().includes('start'))).toBe(true);
      expect(await waitFor(() => f.readStatus() === 'TERMINATED' && !existsSync(f.sessionFile))).toBe(true);
    });

    it('18. rejected standalone lane cannot poison an active gate session with stop_requested=1', async () => {
      const f = makeVmFixture();
      const s1 = `20261231T000018Z-${process.pid}`;
      const holdFile = join(f.stateDir, 'lane-hold');
      const readyFile = join(f.stateDir, 'lane-ready');
      writeFileSync(holdFile, '1');

      const lane1 = runAsync(
        'bash',
        [
          '-c',
          `set -euo pipefail
          here=${JSON.stringify(f.vmDir)}
          VM=test-vm G=${JSON.stringify(join(f.binDir, 'gcloud'))} P=test KEY=${JSON.stringify(join(f.vmDir, 'fake-key'))}
          LOCK_FILE="$here/.vm-grids.lock"
          source "$here/vm-session.sh"
          exec 8>"$LOCK_FILE"; flock -s 8
          exec 9>"$here/.vm-lane-e2e.lock"; flock -x 9
          vm_session_acquire ${JSON.stringify(s1)} e2e /dev/null
          touch ${JSON.stringify(readyFile)}
          while [ -f ${JSON.stringify(holdFile)} ]; do sleep 0.05; done
          vm_session_release_and_maybe_stop 0`,
        ],
        f.env,
      );
      expect(await waitFor(() => existsSync(readyFile))).toBe(true);

      const standalone = spawnSync(
        join(f.vmDir, 'vm-build.sh'),
        ['run', '--step', 'cargo-clippy', '--repo', f.repoDir],
        { env: f.env, encoding: 'utf8' },
      );
      expect(standalone.status).toBe(75);
      expect(readFileSync(f.sessionFile, 'utf8')).toContain('stop_requested=0');
      expect(f.readStatus()).toBe('RUNNING');

      rmSync(holdFile);
      expect((await lane1).status).toBe(0);
      expect(f.readStatus()).toBe('RUNNING');
      spawnSync(join(f.vmDir, 'vm-e2e.sh'), ['end-session', '--session', s1], { env: f.env });
      expect(f.readStatus()).toBe('TERMINATED');
    });
  });

  describe('gate.sh snapshot barrier and tree_changed cancellation (cases 13 & 15)', () => {
    function makeGateBarrierScript() {
      const gateSrc = readFileSync('scripts/gate.sh', 'utf8');
      const startIdx = gateSrc.indexOf('e2e_bg_start() {');
      const endIdx = gateSrc.indexOf('\ne2e_bg_start\n', startIdx);
      const joinIdx = gateSrc.indexOf('e2e_bg_join() {');
      const joinEndIdx = gateSrc.indexOf('\nkeep_playwright_e2e_artifacts() {', joinIdx);
      const killIdx = gateSrc.indexOf('_kill_tree() {');
      const killEndIdx = gateSrc.indexOf('\ncleanup_gate() {', killIdx);
      const clearIdx = gateSrc.indexOf('remote_e2e_clear_partial() {');
      const clearEndIdx = gateSrc.indexOf('\n# remote_e2e_run_only', clearIdx);
      expect(startIdx).toBeGreaterThan(0);
      expect(endIdx).toBeGreaterThan(startIdx);
      expect(joinIdx).toBeGreaterThan(0);
      expect(joinEndIdx).toBeGreaterThan(joinIdx);
      return [
        gateSrc.slice(clearIdx, clearEndIdx),
        gateSrc.slice(killIdx, killEndIdx),
        gateSrc.slice(startIdx, endIdx),
        gateSrc.slice(joinIdx, joinEndIdx),
      ].join('\n');
    }

    it('13. snapshot timeout, wrong nonce, or missing snapshot-nonce capability defers cleanly and terminates child', () => {
      mkdirSync(SCRATCH, { recursive: true });
      const dir = mkdtempSync(join(SCRATCH, 'gate13-'));
      createdRoots.push(dir);
      const runner = join(dir, 'fake-e2e.sh');
      const legacyRunner = join(dir, 'legacy-e2e.sh');
      const logs = join(dir, 'logs');
      const childPidFile = join(dir, 'child.pid');
      mkdirSync(logs, { recursive: true });
      writeExe(
        runner,
        `#!/usr/bin/env bash
case "\${1:-}" in
  capabilities) printf 'playwright-e2e\\nsession\\nsnapshot-nonce\\n' ;;
  run)
    printf '%s\\n' "$$" >${JSON.stringify(childPidFile)}
    ready=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --snapshot-ready) ready=$2; shift 2 ;;
        *) shift ;;
      esac
    done
    printf 'wrong-nonce\\n' >"$ready"
    sleep 30
    ;;
esac
`,
      );
      writeExe(
        legacyRunner,
        '#!/usr/bin/env bash\ncase "${1:-}" in capabilities) printf "playwright-e2e\\nsession\\n" ;; run) exit 99 ;; esac\n',
      );
      const funcs = makeGateBarrierScript();
      const makeHarness = (runPath: string) => `#!/usr/bin/env bash
set -uo pipefail
fast=0 release=0 tree_changed=0 quick_red=0 full=0 verbose=0
mode=commit run=test-run-13 env0=env0 e2e_tree_hash=th burn_base="" historical=0
logs=${JSON.stringify(logs)} state=${JSON.stringify(dir)}
REMOTE_BUILD_STATE=ok
declare -A ran=() REMOTE_BUILD_ID=(["cargo clippy"]=cargo-clippy ["cargo clippy (Windows)"]=cargo-clippy-windows ["cargo test (engine)"]=cargo-test-engine ["cargo test"]=cargo-test ["cargo test --features ai"]=cargo-test-ai)
e2e_bg_pid="" e2e_bg_runner="" e2e_bg_log="" e2e_bg_t0=0 e2e_bg_reason="" e2e_bg_scope=()
can_reuse() { return 1; }
remote_build_supports() { return 0; }
remote_e2e_conf() { echo "${dir}/conf"; }
remote_e2e_runner() { echo ${JSON.stringify(runPath)}; }
remote_e2e_file_id() { echo "fid1"; }
remote_e2e_supports() { "$1" capabilities | grep -qxF -- "$2"; }
rerun_inputs_why() { echo "test"; }
inputs_of() { echo "e2e"; }
tree_manifest() { echo "m"; }
${funcs}
KALEM_E2E_SNAP_WAIT_TICKS=6 e2e_bg_start
printf 'PID=%s\\n' "\${e2e_bg_pid:-}"
printf 'RAN=%s\\n' "\${ran[playwright e2e]:-unset}"
printf 'READY_EXISTS=%s\\n' "$([ -e "$logs/.e2e-snapshot-ready" ] && echo yes || echo no)"
`;
      const res = spawnSync('bash', ['-c', makeHarness(runner)], { encoding: 'utf8' });
      expect(res.status).toBe(0);
      expect(res.stdout).toContain('snapshot barrier failed or timed out');
      expect(res.stdout).toContain('PID=\n');
      expect(res.stdout).toContain('RAN=unset\n');
      expect(res.stdout).toContain('READY_EXISTS=no\n');
      const childPid = Number(readFileSync(childPidFile, 'utf8').trim());
      expect(pidAlive(childPid)).toBe(false);

      const legacyRes = spawnSync('bash', ['-c', makeHarness(legacyRunner)], { encoding: 'utf8' });
      expect(legacyRes.status).toBe(0);
      expect(legacyRes.stdout).toContain('PID=\n');
      expect(legacyRes.stdout).toContain('RAN=unset\n');
    });

    it('15. tree_changed=1 recursively terminates background E2E and cleans partial state without recording PASS', () => {
      mkdirSync(SCRATCH, { recursive: true });
      const dir = mkdtempSync(join(SCRATCH, 'gate15-'));
      createdRoots.push(dir);
      const logs = join(dir, 'logs');
      const grandPidFile = join(dir, 'grand.pid');
      mkdirSync(logs, { recursive: true });
      writeFileSync(join(logs, 'e2e-shadow.json'), '{"partial":true}\n');
      writeFileSync(join(logs, 'remote-e2e-fingerprint.txt'), 'fp=1\n');

      const funcs = makeGateBarrierScript();
      const harness = `#!/usr/bin/env bash
set -uo pipefail
tree_changed=1 verbose=0
logs=${JSON.stringify(logs)}
declare -A ran=(["playwright e2e"]=1)
skipped=""
skip() { skipped="$1|$2"; }
${funcs}
(
  sleep 30 &
  printf '%s\\n' "$!" >${JSON.stringify(grandPidFile)}
  wait
) &
e2e_bg_pid=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s ${JSON.stringify(grandPidFile)} ] && break; sleep 0.05; done
e2e_bg_join
printf 'PID=%s\\n' "\${e2e_bg_pid:-}"
printf 'RAN=%s\\n' "\${ran[playwright e2e]:-unset}"
printf 'SKIP=%s\\n' "$skipped"
printf 'SHADOW_EXISTS=%s\\n' "$([ -e "$logs/e2e-shadow.json" ] && echo yes || echo no)"
printf 'FP_EXISTS=%s\\n' "$([ -e "$logs/remote-e2e-fingerprint.txt" ] && echo yes || echo no)"
`;
      const res = spawnSync('bash', ['-c', harness], { encoding: 'utf8' });
      expect(res.status).toBe(0);
      expect(res.stdout).toContain('PID=\n');
      expect(res.stdout).toContain('RAN=unset\n');
      expect(res.stdout).toContain('SKIP=playwright e2e|the tree changed earlier in this run\n');
      expect(res.stdout).toContain('SHADOW_EXISTS=no\n');
      expect(res.stdout).toContain('FP_EXISTS=no\n');
      const grandPid = Number(readFileSync(grandPidFile, 'utf8').trim());
      expect(pidAlive(grandPid)).toBe(false);
    });
  });
});
