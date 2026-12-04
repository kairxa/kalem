import { readdirSync, readFileSync, statfsSync } from 'node:fs';

import { expect, test } from '../fixtures';

function workerChrome(): { pid: number; cmdline: string }[] {
  const children = new Map<number, number[]>();
  const pids: number[] = [];
  for (const name of readdirSync('/proc')) {
    if (!/^\d+$/.test(name)) continue;
    try {
      const rest = readFileSync(`/proc/${name}/stat`, 'utf8');
      const ppid = Number(rest.slice(rest.lastIndexOf(')') + 1).trim().split(/\s+/)[1]);
      const pid = Number(name);
      pids.push(pid);
      const sibs = children.get(ppid) ?? [];
      sibs.push(pid);
      children.set(ppid, sibs);
    } catch {
    }
  }
  const descendants = new Set<number>();
  const queue = [...(children.get(process.pid) ?? [])];
  while (queue.length) {
    const pid = queue.pop()!;
    if (descendants.has(pid)) continue;
    descendants.add(pid);
    queue.push(...(children.get(pid) ?? []));
  }
  const out: { pid: number; cmdline: string }[] = [];
  for (const pid of descendants) {
    try {
      const cmdline = readFileSync(`/proc/${pid}/cmdline`, 'utf8').replaceAll('\0', ' ');
      if (cmdline.includes('chrome')) out.push({ pid, cmdline });
    } catch {
    }
  }
  return out;
}

test("this worker's Chrome keeps its shared memory in RAM, not in files under /tmp", async ({ page }) => {
  test.skip(process.platform !== 'linux', 'needs /proc and /dev/shm');
  await page.goto('about:blank');
  let bytes = 0;
  try {
    const shm = statfsSync('/dev/shm');
    bytes = shm.bsize * shm.blocks;
  } catch {
  }
  expect(
    bytes,
    `/dev/shm holds ${(bytes / 2 ** 30).toFixed(2)} GB, under 1 GB: --disable-dev-shm-usage must stay on here`,
  ).toBeGreaterThanOrEqual(2 ** 30);
  const chromes = workerChrome();
  expect(chromes.length, `no Chrome under worker pid ${process.pid}`).toBeGreaterThan(0);
  const renderers = chromes.filter((c) => c.cmdline.includes('--type=renderer'));
  expect(renderers.length, `no Chrome renderer under worker pid ${process.pid}`).toBeGreaterThan(0);
  let tmp = 0;
  let ram = 0;
  let rendererRam = false;
  const sample: string[] = [];
  const isRenderer = new Set(renderers.map((r) => r.pid));
  for (const { pid } of chromes) {
    let maps: string;
    try {
      maps = readFileSync(`/proc/${pid}/maps`, 'utf8');
    } catch {
      continue;
    }
    if (isRenderer.has(pid) && maps.includes('/dev/shm/')) rendererRam = true;
    for (const line of maps.split('\n')) {
      if (line.includes('/tmp/.org.chromium.Chromium.')) {
        tmp++;
        if (sample.length < 3) sample.push(`pid ${pid}: ${line.trim()}`);
      } else if (line.includes('/dev/shm/')) {
        ram++;
      }
    }
  }
  expect(tmp, `Chrome's shared memory is in files under /tmp (remove --disable-dev-shm-usage):\n${sample.join('\n')}`).toBe(0);
  expect(rendererRam, `no /dev/shm/ mapping in any of ${renderers.length} renderer(s) (${ram} /dev/shm/ mappings in all)`).toBe(true);
});
