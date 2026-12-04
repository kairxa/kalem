import { expect, test } from '../fixtures';
import { ipcMark, waitForIpc } from '../helpers/ipc';

test.beforeEach(async ({ page }) => {
  await page.goto('/');
});

test('guard records an injected console.error', async ({ page, guard }) => {
  await page.evaluate(() => console.error('injected by meta-test'));
  await expect.poll(() => guard.issues.map((i) => i.type)).toContain('console.error');
  expect(guard.summary()).toContain('injected by meta-test');
  guard.clear();
});

test('an injected console.error fails the test', async ({ page }) => {
  test.fail(true, 'expected: the console guard must fail this test');
  await page.evaluate(() => console.error('injected by meta-test'));
  await page.waitForTimeout(50);
});

test('an uncaught exception fails the test', async ({ page }) => {
  test.fail(true, 'expected: pageerror');
  await page.evaluate(() => setTimeout(() => { throw new Error('uncaught by meta-test'); }));
  await page.waitForTimeout(100);
});

test('an unhandled rejection fails the test', async ({ page, guard }) => {
  test.fail(true, 'expected: unhandled rejection');
  await page.evaluate(() => void Promise.reject(new Error('rejected by meta-test')));
  await expect.poll(() => guard.issues.length).toBeGreaterThan(0);
});

test('a failed request fails the test', async ({ page, guard }) => {
  test.fail(true, 'expected: requestfailed');
  await page.evaluate(() => fetch('http://127.0.0.1:9/nothing-here').catch(() => {}));
  await expect.poll(() => guard.issues.some((i) => i.type === 'requestfailed')).toBe(true);
});

test('a rejected command the app handles still fails the test', async ({ page }) => {
  test.fail(true, 'expected: ipc-error (ui.report only warns and toasts)');
  await expect(page.getByTestId('welcome')).toBeVisible();
  await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    window.__kalemMock!.failNext('recent_projects', 'io', 'handled by meta-test');
    await ipc.recentProjects().catch(() => {});
  });
});

test('waitForIpc ignores a rejected call unless allowError is set', async ({ page, guard }) => {
  guard.allow(/handled by meta-test/);
  await expect(page.getByTestId('welcome')).toBeVisible();
  const mark = await ipcMark(page);
  await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    window.__kalemMock!.failNext('recent_projects', 'io', 'handled by meta-test');
    await ipc.recentProjects().catch(() => {});
  });
  await expect(waitForIpc(page, 'recent_projects', { since: mark, timeout: 500 })).rejects.toThrow();
  const e = await waitForIpc(page, 'recent_projects', { since: mark, allowError: true });
  expect(e.error).toBeTruthy();
});

test('guard.allow() lets a test accept a known error', async ({ page, guard }) => {
  guard.allow(/expected noise/);
  await page.evaluate(() => console.error('expected noise from a failing command'));
  await page.waitForTimeout(50);
  expect(guard.issues).toEqual([]);
});

test('the IPC log is readable from the page', async ({ page }) => {
  await expect(page.getByTestId('welcome')).toBeVisible();
  const n = await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    await ipc.recentProjects();
    return window.__kalemIpcLog!.filter((e) => e.cmd === 'recent_projects').length;
  });
  expect(n).toBeGreaterThan(0);
});
