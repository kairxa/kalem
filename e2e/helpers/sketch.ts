import type { Page } from '@playwright/test';

import type { SketchDoc } from '../../src/lib/ipc/types/SketchDoc';
import { mock } from './ipc';

export interface ViewBoxPoint {
  vx: number;
  vy: number;
  pressure?: number;
}

export async function drawViewBoxStroke(
  page: Page,
  pts: ViewBoxPoint[],
  opts: {
    pointerType?: 'mouse' | 'pen' | 'touch';
    pointerId?: number;
    buttons?: number;
    button?: number;
    upPressure?: number;
    cancel?: boolean;
  } = {},
): Promise<void> {
  const pointerType = opts.pointerType ?? 'mouse';
  const pointerId = opts.pointerId ?? 1;
  const buttons = opts.buttons ?? 1;
  const button = opts.button ?? 0;

  await page.evaluate(
    ({ pts: points, pointerType: pType, pointerId: pId, buttons: btns, button: btn, upPressure, cancel }) => {
      const stage = document.querySelector<HTMLElement>('[data-testid="sketch-stage"]');
      const paper = document.querySelector<HTMLCanvasElement>('[data-testid="sketch-base-canvas"]');
      if (!stage || !paper) throw new Error('Sketch canvas not mounted');
      const rect = paper.getBoundingClientRect();
      const box = paper.parentElement;
      const dataVb = box?.getAttribute('data-vb') ?? '';
      let vbW = 1000;
      let vbH = 1414;
      if (dataVb.includes('x')) {
        const [wStr, hStr] = dataVb.split('x');
        vbW = Number(wStr) || 1000;
        vbH = Number(hStr) || 1414;
      } else {
        const ratio = box ? getComputedStyle(box).aspectRatio : '';
        vbW = ratio.startsWith('2000') ? 2000 : 1000;
        vbH = ratio.includes('1500') ? 1500 : 1414;
      }
      const toClient = (vx: number, vy: number) => ({
        clientX: rect.left + (vx / vbW) * rect.width,
        clientY: rect.top + (vy / vbH) * rect.height,
      });

      const first = toClient(points[0].vx, points[0].vy);
      stage.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: pId,
          pointerType: pType,
          isPrimary: true,
          button: btn,
          buttons: btns,
          pressure: points[0].pressure ?? (pType === 'pen' ? 0.5 : 0.5),
          clientX: first.clientX,
          clientY: first.clientY,
          bubbles: true,
          cancelable: true,
        }),
      );

      for (let i = 1; i < points.length; i++) {
        const pt = toClient(points[i].vx, points[i].vy);
        stage.dispatchEvent(
          new PointerEvent('pointermove', {
            pointerId: pId,
            pointerType: pType,
            isPrimary: true,
            button: btn,
            buttons: btns,
            pressure: points[i].pressure ?? (pType === 'pen' ? 0.6 : 0.5),
            clientX: pt.clientX,
            clientY: pt.clientY,
            bubbles: true,
            cancelable: true,
          }),
        );
      }

      const last = toClient(points[points.length - 1].vx, points[points.length - 1].vy);
      stage.dispatchEvent(
        new PointerEvent(cancel ? 'pointercancel' : 'pointerup', {
          pointerId: pId,
          pointerType: pType,
          isPrimary: true,
          button: btn,
          buttons: 0,
          pressure: upPressure ?? (pType === 'pen' ? 0 : 0.5),
          clientX: last.clientX,
          clientY: last.clientY,
          bubbles: true,
          cancelable: true,
        }),
      );
    },
    {
      pts,
      pointerType,
      pointerId,
      buttons,
      button,
      upPressure: opts.upPressure,
      cancel: opts.cancel ?? false,
    },
  );
}

export async function zoomAndPanSketch(page: Page, targetZoom: number, panDx: number, panDy: number): Promise<void> {
  await page.evaluate(
    ({ targetZoom: tz, panDx: dx, panDy: dy }) => {
      const stage = document.querySelector<HTMLElement>('[data-testid="sketch-stage"]');
      if (!stage) throw new Error('Sketch stage not mounted');
      const steps = Math.max(1, Math.round(Math.log(tz) / Math.log(1.12)));
      for (let i = 0; i < steps; i++) {
        stage.dispatchEvent(
          new WheelEvent('wheel', {
            deltaY: -100,
            ctrlKey: true,
            bubbles: true,
            cancelable: true,
          }),
        );
      }
      const r = stage.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      stage.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 99,
          pointerType: 'mouse',
          button: 1,
          buttons: 4,
          clientX: cx,
          clientY: cy,
          bubbles: true,
        }),
      );
      stage.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 99,
          pointerType: 'mouse',
          button: 1,
          buttons: 4,
          clientX: cx + dx,
          clientY: cy + dy,
          bubbles: true,
        }),
      );
      stage.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 99,
          pointerType: 'mouse',
          button: 1,
          buttons: 0,
          clientX: cx + dx,
          clientY: cy + dy,
          bubbles: true,
        }),
      );
    },
    { targetZoom, panDx, panDy },
  );
  await page.waitForTimeout(160);
}

export async function readPaperAspectParity(
  page: Page,
): Promise<{ rectWidth: number; rectHeight: number; rectRatio: number; vbRatio: number; diff: number }> {
  return page.evaluate(() => {
    const paper = document.querySelector<HTMLCanvasElement>('[data-testid="sketch-base-canvas"]');
    const box = paper?.parentElement;
    if (!paper || !box) throw new Error('Sketch canvas not mounted');
    const rect = paper.getBoundingClientRect();
    const [wStr, hStr] = (box.getAttribute('data-vb') ?? '1000x1414').split('x');
    const vbW = Number(wStr) || 1000;
    const vbH = Number(hStr) || 1414;
    const rectRatio = rect.width / rect.height;
    const vbRatio = vbW / vbH;
    return {
      rectWidth: rect.width,
      rectHeight: rect.height,
      rectRatio,
      vbRatio,
      diff: Math.abs(rectRatio - vbRatio),
    };
  });
}

export async function findSketchRelPaths(page: Page, docTitle: string): Promise<string[]> {
  const body = (await mock.body(page, docTitle)) ?? '';
  const matches = [...body.matchAll(/_assets\/roughs\/sk-[0-9a-f]{12}\.ksketch\.json/g)];
  return [...new Set(matches.map((m) => m[0]))];
}

export async function readMockSketch(page: Page, relPath: string): Promise<SketchDoc | null> {
  return page.evaluate((p) => window.__kalemMock!.backend.getSketch(p), relPath);
}

export async function attachSyntheticRough(page: Page, docTitle: string, blockIndex: number, b64: string): Promise<void> {
  const body = (await mock.body(page, docTitle)) ?? '';
  await page.evaluate(
    async ({ title, idx, data, curBody }) => {
      const id = window.__kalemMock!.backend.findId(title);
      if (!id) throw new Error(`Doc not found: ${title}`);
      const attached = await window.__kalemMock!.app.ipc.storyboardAttachRough(id, {
        kind: 'bytes',
        name: 'crosshair.png',
        data_b64: data,
      });
      const matches = [...curBody.matchAll(/^## /gm)];
      const m = matches[idx];
      if (!m || m.index === undefined) throw new Error(`Block ${idx} not found`);
      const lineEnd = curBody.indexOf('\n', m.index);
      const insertAt = lineEnd >= 0 ? lineEnd + 1 : curBody.length;
      const prefix = lineEnd >= 0 ? '' : '\n';
      const nextBody = `${curBody.slice(0, insertAt)}${prefix}![rough](${attached.rel_path})\n${curBody.slice(insertAt)}`;
      window.__kalemMock!.backend.externalEdit(id, nextBody);
    },
    { title: docTitle, idx: blockIndex, data: b64, curBody: body },
  );
}
