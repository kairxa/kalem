import { writeFile } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';

const elementKey = 'element-6066-11e4-a52e-4f735466cecf';
const uiTimeout = 8_000;
const retryable = ['element click intercepted', 'element not interactable', 'stale element reference'];

export async function webdriver(base, method, route, body, timeout = 20_000) {
  const response = await fetch(base + route, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(timeout),
  });
  const { value } = await response.json();
  if (!response.ok) throw Object.assign(new Error(`WebDriver ${route.replace(/\/session\/[^/]+/, '/session')}: ${value?.error ?? response.status}`), { code: value?.error });
  return value;
}

async function poll(read, description, timeout = uiTimeout) {
  const deadline = performance.now() + timeout;
  do {
    const result = await read();
    if (result) return result;
    await delay(100);
  } while (performance.now() < deadline);
  throw new Error(`${description} timed out after ${timeout / 1000} s`);
}

function locate({ query, operation }) {
  const roles = { button: 'button', heading: 'h1,h2,h3,h4,h5,h6', radio: 'input[type=radio]' };
  const normalized = (text) => text?.replace(/\s+/g, ' ').trim() ?? '';
  const visible = (node) => Boolean(node?.getClientRects().length) && getComputedStyle(node).visibility === 'visible' &&
    (node.getBoundingClientRect().width > 0 || node.getBoundingClientRect().height > 0);
  const enabled = (node) => Boolean(node) && !node.matches(':disabled') && !node.closest('[aria-disabled="true"]');
  const matches = (text, pattern, exact) => pattern.regex !== undefined
    ? new RegExp(pattern.regex, pattern.flags).test(normalized(text))
    : exact ? normalized(text) === normalized(pattern.text)
      : normalized(text).toLowerCase().includes(normalized(pattern.text).toLowerCase());

  function find(q, root = document) {
    switch (q.kind) {
      case 'css': return [...root.querySelectorAll(q.selector)];
      case 'within': return find(q.left, root).flatMap((node) => find(q.right, node));
      case 'and': {
        const other = new Set(find(q.right, root));
        return find(q.left, root).filter((node) => other.has(node));
      }
      case 'or': return [...new Set([...find(q.left, root), ...find(q.right, root)])]
        .sort((a, b) => a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_PRECEDING ? 1 : -1);
      case 'first': return find(q.left, root).slice(0, 1);
      case 'has': return find(q.left, root).filter((node) => find(q.right, node).length);
      case 'hasText': return find(q.left, root).filter((node) => matches(node.textContent, q.pattern));
      case 'role': {
        const selector = [`[role="${q.role}"]`, roles[q.role]].filter(Boolean).join(',');
        return [...root.querySelectorAll(selector)].filter((node) => {
          if (!visible(node) || node.closest('[aria-hidden="true"]')) return false;
          const labelled = node.getAttribute('aria-labelledby')?.split(/\s+/)
            .map((id) => document.getElementById(id)?.textContent).join(' ');
          const name = labelled || node.getAttribute('aria-label') ||
            [...(node.labels ?? [])].map((label) => label.textContent).join(' ') || node.textContent;
          return matches(name, q.pattern, q.exact);
        });
      }
      case 'text': {
        const matching = [...root.querySelectorAll('*')].filter((node) =>
          !node.closest('style,script,head') && matches(node.textContent, q.pattern, q.exact),
        );
        const parents = new Set(matching.map((node) => node.parentElement));
        return matching.filter((node) => !parents.has(node));
      }
    }
  }

  const nodes = find(query);
  const node = nodes[0];
  switch (operation) {
    case 'count': return nodes.length;
    case 'visible': return visible(node);
    case 'enabled': return enabled(node);
    case 'target': return visible(node) && enabled(node) ? node : null;
    case 'textContent': return node?.textContent ?? null;
    case 'innerText': return node?.innerText ?? null;
    case 'check': {
      if (!visible(node) || !enabled(node)) return false;
      if (!node.checked) (node.labels?.[0] ?? node).click();
      return node.checked;
    }
  }
}

function pattern(value) {
  return value instanceof RegExp ? { regex: value.source, flags: value.flags } : { text: value };
}

function locatorMethods(make) {
  return {
    locator: (selector) => make({ kind: 'css', selector }),
    getByTestId: (name) => make({ kind: 'css', selector: `[data-testid="${name}"]` }),
    getByText: (text, { exact } = {}) => make({ kind: 'text', pattern: pattern(text), exact }),
    getByRole: (role, { name, exact }) => make({ kind: 'role', role, pattern: pattern(name), exact }),
  };
}

class Locator {
  constructor(page, query) {
    this.owner = page;
    this.query = query;
    Object.assign(this, locatorMethods((right) => this.combine('within', right)));
  }

  combine(kind, right) { return new Locator(this.owner, { kind, left: this.query, right }); }
  page() { return this.owner; }
  and(other) { return this.combine('and', other.query); }
  or(other) { return this.combine('or', other.query); }
  first() { return this.combine('first'); }
  filter({ has, hasText }) {
    if (has) return this.combine('has', has.query);
    return new Locator(this.owner, { kind: 'hasText', left: this.query, pattern: pattern(hasText) });
  }
  resolve(operation) {
    return this.owner.evaluate(locate, { query: this.query, operation });
  }
  describe(operation) {
    return `${this.owner.label}: ${operation} ${JSON.stringify(this.query)}`;
  }
  async action(operation, timeout, perform) {
    let last = 'no visible, enabled target';
    try {
      await poll(async () => {
        const node = await this.resolve('target');
        if (!node) return false;
        try {
          await perform(node);
          return true;
        } catch (error) {
          if (!retryable.includes(error.code)) throw error;
          last = error.code;
          return false;
        }
      }, this.describe(operation), timeout);
    } catch (error) {
      throw new Error(`${error.message} (last action: ${last})`, { cause: error });
    }
  }
  async waitFor({ state = 'visible', timeout } = {}) {
    await poll(async () => (await this.isVisible()) === (state === 'visible'), this.describe(state), timeout);
  }
  isVisible() { return this.resolve('visible'); }
  isEnabled() { return this.resolve('enabled'); }
  count() { return this.resolve('count'); }
  innerText() { return poll(() => this.resolve('innerText'), this.describe('innerText')); }
  textContent() { return poll(() => this.resolve('textContent'), this.describe('textContent')); }
  check() { return poll(() => this.resolve('check'), this.describe('check')); }
  click({ timeout } = {}) {
    return this.action('click', timeout, (node) => this.owner.command('POST', `/element/${node[elementKey]}/click`, {}));
  }
  hover() {
    return this.action('hover', uiTimeout, (node) => this.owner.actions('pointer', [
      { type: 'pointerMove', origin: node, x: 0, y: 0, duration: 0 },
    ]));
  }
  fill(text) {
    return this.action('fill', uiTimeout, async (node) => {
      await this.owner.execute(`
        const [input, value] = arguments;
        input.focus();
        input.value = value;
        input.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText' }));
      `, [node, text]);
    });
  }
  press(key) {
    const keys = { Enter: '\uE007', Control: '\uE009', End: '\uE010' };
    return this.action('press', uiTimeout, async (node) => {
      await this.owner.execute('arguments[0].focus()', [node]);
      const values = key.split('+').map((part) => keys[part]);
      await this.owner.actions('key', [
        ...values.map((value) => ({ type: 'keyDown', value })),
        ...values.reverse().map((value) => ({ type: 'keyUp', value })),
      ]);
    });
  }
}

export class WebDriverPage {
  constructor(endpoint, session, label = 'WebDriver') {
    this.endpoint = endpoint + '/session/' + encodeURIComponent(session);
    this.label = label;
    this.closed = false;
    Object.assign(this, locatorMethods((query) => new Locator(this, query)));
    this.keyboard = {
      insertText: async (text) => {
        const inserted = await this.execute('return document.execCommand("insertText", false, arguments[0])', [text]);
        if (!inserted) throw new Error('WebKit could not type into the editor');
      },
    };
  }

  command(method, route, body, timeout) { return webdriver(this.endpoint, method, route, body, timeout); }
  execute(script, args) { return this.command('POST', '/execute/sync', { script, args }); }
  async evaluate(fn, arg) {
    const reply = await this.command('POST', '/execute/async', {
      script: `
        const done = arguments[arguments.length - 1];
        Promise.resolve().then(() => (${fn})(arguments[0])).then(
          (value) => done({ value }),
          (error) => done({ error: String(error?.message ?? error) }),
        );`,
      args: [arg],
    });
    if (reply.error !== undefined) throw new Error(reply.error);
    return reply.value;
  }
  waitForFunction(fn, arg, { timeout } = {}) { return poll(() => this.evaluate(fn, arg), 'page function', timeout); }
  actions(type, actions) { return this.command('POST', '/actions', { actions: [{ id: type, type, actions }] }); }
  isClosed() { return this.closed; }
  async close() {
    this.closed = true;
    await this.command('DELETE', '', undefined, 4_000);
  }

  async screenshot(path, masks) {
    try {
      await this.evaluate((names) => {
        const restore = [];
        window.__stagingUnmask = () => restore.forEach((undo) => undo());
        const nodes = names.flatMap((name) => [...document.querySelectorAll(`[data-testid="${name}"]`)]);
        for (const node of nodes) {
          const { x, y, width, height } = node.getBoundingClientRect();
          const opacity = node.style.getPropertyValue('opacity');
          const priority = node.style.getPropertyPriority('opacity');
          const layer = document.createElement('div');
          layer.style.cssText = `position:fixed;left:${x}px;top:${y}px;width:${width}px;height:${height}px;
            z-index:2147483647;background:#ff00ff;pointer-events:none`;
          restore.push(() => {
            node.style.setProperty('opacity', opacity, priority);
            layer.remove();
          });
          node.style.setProperty('opacity', '0', 'important');
          document.body.append(layer);
        }
      }, masks);
      const png = await this.command('GET', '/screenshot', undefined, 4_000);
      await writeFile(path, Buffer.from(png, 'base64'));
    } finally {
      await this.evaluate(() => {
        window.__stagingUnmask?.();
        delete window.__stagingUnmask;
      });
    }
  }
}
