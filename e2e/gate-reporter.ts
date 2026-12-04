import { writeFileSync } from 'node:fs';
import { relative } from 'node:path';
import type { FullConfig, Reporter, Suite, TestCase, TestResult } from '@playwright/test/reporter';

export interface GateTest {
  id: string;
  project: string;
  file: string;
  line: number;
  title: string;
  titles: string[];
}

export interface GateReport {
  tests: GateTest[];
  failed: string[];
  finished: string[];
  firstResultMs: number | null;
  errors: number;
}

/** @public */
export default class GateReporter implements Reporter {
  private tests: TestCase[] = [];
  private root = '';
  private errors = 0;
  private firstResultMs: number | null = null;

  onBegin(config: FullConfig, suite: Suite) {
    this.root = config.rootDir;
    this.tests = suite.allTests();
  }

  onTestEnd(_test: TestCase, result: TestResult) {
    if (this.firstResultMs === null && result.status !== 'skipped') {
      this.firstResultMs = Date.now() - Number(process.env.KALEM_E2E_GATE_STARTED);
      console.log(`e2e: first test result after ${this.firstResultMs} ms (${result.status})`);
    }
  }

  onError() {
    this.errors++;
  }

  onEnd() {
    const report: GateReport = {
      tests: this.tests.map((test) => ({
        id: test.id,
        project: test.parent.project()!.name,
        file: relative(this.root, test.location.file),
        line: test.location.line,
        title: test.title,
        titles: test.titlePath().slice(3),
      })),
      failed: this.tests.filter((test) => !test.ok()).map((test) => test.id),
      finished: this.tests.filter((test) => test.results.length || test.expectedStatus === 'skipped').map((test) => test.id),
      firstResultMs: this.firstResultMs,
      errors: this.errors,
    };
    writeFileSync(process.env.KALEM_E2E_GATE_REPORT!, JSON.stringify(report));
  }

  printsToStdio() {
    return true;
  }
}
