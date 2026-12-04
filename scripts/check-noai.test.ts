import { execFileSync } from 'node:child_process';
import { describe, expect, it } from 'vitest';

import { join } from 'node:path';

import { buildMarkers, commandNames, firstLine, holds, markersIn, PROMPT_DIR, promptFiles } from './check-noai';

describe('check-noai', () => {
  it('its --self-test passes: every planted marker is found and nothing is found in a clean build', () => {
    const out = execFileSync('bun', ['scripts/check-noai.ts', '--self-test'], { encoding: 'utf8' });
    expect(out).toContain('self-test: ok');
    expect(out).not.toContain('FAIL');
    expect(out.match(/^ok /gm)!.length).toBeGreaterThanOrEqual(20);
  }, 30_000);

  it('the whole-word rule: a command name inside a longer identifier is no match, between other bytes it is', () => {
    const b = (s: string) => Buffer.from(s);
    expect(holds(b('xai_overviewx'), 'ai_overview')).toBe(false);
    expect(holds(b('ai_overviews'), 'ai_overview')).toBe(false);
    expect(holds(b('_ai_overview'), 'ai_overview')).toBe(false);
    expect(holds(b('\0ai_overview\0'), 'ai_overview')).toBe(true);
    expect(holds(b('call("ai_overview")'), 'ai_overview')).toBe(true);
    expect(holds(b('xai_overviewx and ai_overview'), 'ai_overview')).toBe(true);
    expect(holds(b('data-testid="ai-settings"'), 'data-testid="ai-')).toBe(true);
  });

  it('UTF-16LE: found as wide text, not mistaken inside a longer wide word', () => {
    const wide = (s: string) => Buffer.from(s, 'utf16le');
    expect(holds(wide(' openrouter.ai '), 'openrouter.ai', true)).toBe(true);
    expect(holds(wide('xai_overviewx'), 'ai_overview', true)).toBe(false);
    expect(holds(wide('xopenrouter.ai'), 'openrouter.ai', true)).toBe(false);
  });

  it('in an exe, command names, hosts, MCP names, brands and the prompt are substrings (packed literals); in a dist file the word rule holds', () => {
    const m = buildMarkers();
    const found = (s: string, exe: boolean) => markersIn(Buffer.from(s), m, true, [], exe).map((x) => x.text);
    expect(found('googleapis.comhttps://openrouter.aiAnthropicOpenai', true)).toContain('openrouter.ai');
    expect(found('http://127.0.0.1:11434ai.json', true)).toContain('127.0.0.1:11434');
    expect(found('OpenrouterChatgptOllamaGemini', true)).toContain('Ollama');
    expect(found('https://api.anthropic.comhttps://api.openai.com', true)).toEqual(expect.arrayContaining(['api.anthropic.com', 'api.openai.com']));
    expect(found('ChatGPTs xOllama', false)).toEqual([]);
    expect(found('set_webview_zoomai_overviewallowLinkPreview', true)).toContain('ai_overview');
    expect(found('MZ plain exe: xai_overviewx', true)).toContain('ai_overview');
    expect(found('xai_overviewx ai_overviewer _ai_overview', false)).toEqual([]);
    const atBlockEnd = (s: string) => Buffer.concat([Buffer.from(`\0${s}`), Buffer.from([0x46, 0x31, 0x3a, 0x42, 0x01, 0x00])]);
    expect(markersIn(atBlockEnd('ai_overview'), m, true, [], true).map((x) => x.text)).toContain('ai_overview');
    expect(markersIn(atBlockEnd('ai_overview'), m, true, [], false).map((x) => x.text)).toEqual([]);
  });

  it('the markers are built from the repo: every AI command, the hosts, and the AI strings', () => {
    const m = buildMarkers();
    const groups = new Set(m.map((x) => x.group));
    expect([...groups].sort()).toEqual(['brand', 'commands', 'hosts', 'i18n', 'mcp', 'prompt', 'testid']);
    expect(m.filter((x) => x.group === 'commands').map((x) => x.text)).toEqual(commandNames());
    expect(m.find((x) => x.text === 'api.openai.com')).toBeTruthy();
  });

  it('M9b: every prompt resource (memory and each task) gives its first line as a prompt marker', () => {
    const files = promptFiles();
    expect(files).toContain('memory-prompt.v1.txt');
    const prompts = buildMarkers().filter((x) => x.group === 'prompt').map((x) => x.text);
    expect(prompts).toEqual([...new Set(files.map((f) => firstLine(join(PROMPT_DIR, f))))]);
    for (const p of prompts) expect(p.length).toBeGreaterThan(20);
  });
});
