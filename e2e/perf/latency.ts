import { expect } from '@playwright/test';

export type LatencyBudget = {
	p50Max: number;
	p50Inclusive?: boolean;
	frameMs?: number;
	frameRateMax?: number;
	jankMs: number;
	jankRateMax: number;
};

export const KEYS_BUDGET: LatencyBudget = { p50Max: 16, frameMs: 16.7, frameRateMax: 0.1, jankMs: 33, jankRateMax: 0.01 };

export const SCROLL_BUDGET: LatencyBudget = { p50Max: 17, p50Inclusive: true, jankMs: 33, jankRateMax: 0.02 };

export const LARGE_BUDGET: LatencyBudget = { p50Max: 50, jankMs: 100, jankRateMax: 0.02 };

function median(values: readonly number[]): number {
	if (!values.length) return 0;
	const s = [...values].sort((a, b) => a - b);
	return s[Math.floor(s.length / 2)] ?? 0;
}

function pct(values: readonly number[], q: number): number {
	if (!values.length) return 0;
	const s = [...values].sort((a, b) => a - b);
	return s[Math.min(s.length - 1, Math.ceil((q / 100) * s.length) - 1)] ?? 0;
}

export type LatencyVerdict = {
	p50: number;
	p95: number;
	p99: number;
	max: number;
	keys: number;
	overFrame?: number;
	frameRate?: number;
	frameAllowance?: number;
	janky: number;
	rate: number;
	allowance: number;
	summary: string;
};

function allowed(rateMax: number, n: number): number {
	return Math.max(1, Math.ceil(rateMax * n));
}

function overPart(name: string, ms: number, over: number, n: number, allowance: number): string {
	return `${name} (> ${ms} ms): ${over}/${n} (${((n ? over / n : 0) * 100).toFixed(2)} %, allowed ${allowance})`;
}

export function judgeLatency(
	label: string,
	runs: readonly (readonly number[])[],
	budget: LatencyBudget,
	note = '',
): LatencyVerdict {
	const samples = runs.flat();
	const keys = samples.length;
	const janky = samples.filter((ms) => ms > budget.jankMs).length;
	const rate = keys ? janky / keys : 0;
	const allowance = allowed(budget.jankRateMax, keys);
	const p50 = median(runs.map((r) => median(r)));
	const parts: string[] = [];
	let frame: Pick<LatencyVerdict, 'overFrame' | 'frameRate' | 'frameAllowance'> = {};
	if (budget.frameMs !== undefined) {
		const overFrame = samples.filter((ms) => ms > budget.frameMs!).length;
		frame = { overFrame, frameRate: keys ? overFrame / keys : 0, frameAllowance: allowed(budget.frameRateMax ?? 0, keys) };
		parts.push(overPart('over a frame', budget.frameMs, overFrame, keys, frame.frameAllowance!));
	}
	parts.push(overPart('slow', budget.jankMs, janky, keys, allowance));
	const max = keys ? Math.max(...samples) : 0;
	const summary =
		`${label}: ${runs.length > 1 ? `median of ${runs.length} over ${keys} samples` : `${keys} samples`}` +
		`${note ? ` ${note}` : ''}: p50 ${p50.toFixed(2)} ms; ${parts.join('; ')}; ` +
		`p95 ${pct(samples, 95).toFixed(2)} ms, p99 ${pct(samples, 99).toFixed(2)} ms, max ${max.toFixed(2)} ms`;
	return { p50, p95: pct(samples, 95), p99: pct(samples, 99), max, keys, ...frame, janky, rate, allowance, summary };
}

export function expectLatency(verdict: LatencyVerdict, budget: LatencyBudget, noun: string): void {
	const s = verdict.summary;
	if (budget.p50Inclusive) {
		expect(verdict.p50, `${s}\n  a typical ${noun} must take ≤ ${budget.p50Max} ms`).toBeLessThanOrEqual(budget.p50Max);
	} else {
		expect(verdict.p50, `${s}\n  a typical ${noun} must take < ${budget.p50Max} ms`).toBeLessThan(budget.p50Max);
	}
	if (budget.frameMs !== undefined) {
		expect(verdict.overFrame, `${s}\n  at most ${verdict.frameAllowance} ${noun}s may take over one frame (${budget.frameMs} ms)`).toBeLessThanOrEqual(
			verdict.frameAllowance!,
		);
	}
	expect(verdict.janky, `${s}\n  at most ${verdict.allowance} ${noun}s may take over ${budget.jankMs} ms`).toBeLessThanOrEqual(verdict.allowance);
}
