import type { Element, InlineContext, MarkdownConfig, MarkdownParser } from '@lezer/markdown';
import type { CriticKind } from './types';

const CRITIC_NODES: Record<CriticKind, string> = {
  insert: 'CriticInsert',
  delete: 'CriticDelete',
  substitute: 'CriticSubstitute',
  highlight: 'CriticHighlight',
  comment: 'CriticComment',
};

export const CRITIC_KIND: Record<string, CriticKind> = Object.fromEntries(Object.entries(CRITIC_NODES).map(([k, v]) => [v, k as CriticKind]));

interface Form {
  kind: CriticKind;
  open: string;
  close: string;
}

const FORMS: Form[] = [
  { kind: 'insert', open: '++', close: '++}' },
  { kind: 'delete', open: '--', close: '--}' },
  { kind: 'substitute', open: '~~', close: '~~}' },
  { kind: 'highlight', open: '==', close: '==}' },
  { kind: 'comment', open: '>>', close: '<<}' },
];

function formAt(cx: InlineContext, pos: number): Form | null {
  const a = cx.char(pos + 1);
  const b = cx.char(pos + 2);
  if (a !== b) return null;
  const pair = String.fromCharCode(a, b);
  return FORMS.find((f) => f.open === pair) ?? null;
}

const innerParsers = new WeakMap<MarkdownParser, MarkdownParser>();
function innerParser(parser: MarkdownParser): MarkdownParser {
  let inner = innerParsers.get(parser);
  if (!inner) innerParsers.set(parser, (inner = parser.configure({ remove: ['CriticMarkup'] })));
  return inner;
}

function parseCritic(cx: InlineContext, next: number, pos: number): number {
  if (next !== 123 ) return -1;
  const form = formAt(cx, pos);
  if (!form) return -1;
  const start = pos + 3;
  const at = cx.text.indexOf(form.close, start - cx.offset);
  if (at < 0) return -1;
  const closeFrom = at + cx.offset;
  const end = closeFrom + 3;
  let arrow = -1;
  if (form.kind === 'substitute') {
    const a = cx.text.indexOf('~>', start - cx.offset);
    if (a < 0 || a + cx.offset + 2 > closeFrom) return -1;
    arrow = a + cx.offset;
  }
  const inline = (from: number, to: number): Element[] => (from < to ? innerParser(cx.parser).parseInline(cx.slice(from, to), from) : []);
  const children: Element[] = [cx.elt('CriticMark', pos, start)];
  if (form.kind === 'substitute') {
    children.push(
      cx.elt('CriticOld', start, arrow, inline(start, arrow)),
      cx.elt('CriticArrow', arrow, arrow + 2),
      cx.elt('CriticNew', arrow + 2, closeFrom, inline(arrow + 2, closeFrom)),
    );
  } else if (form.kind !== 'comment') {
    children.push(...inline(start, closeFrom));
  }
  children.push(cx.elt('CriticMark', closeFrom, end));
  return cx.addElement(cx.elt(CRITIC_NODES[form.kind], pos, end, children));
}

export const CriticMarkup: MarkdownConfig = {
  defineNodes: [...Object.values(CRITIC_NODES), 'CriticMark', 'CriticOld', 'CriticArrow', 'CriticNew'],
  parseInline: [{ name: 'CriticMarkup', parse: parseCritic, before: 'Emphasis' }],
};
