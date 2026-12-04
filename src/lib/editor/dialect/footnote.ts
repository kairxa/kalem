import type { BlockContext, InlineContext, LeafBlock, LeafBlockParser, MarkdownConfig } from '@lezer/markdown';

const REF = /^\[\^([\p{L}\p{N}_-]+)\]/u;
const DEF = /^\[\^([\p{L}\p{N}_-]+)\]:/u;
const MAX_LABEL = 100;

function parseReference(cx: InlineContext, next: number, pos: number): number {
  if (next !== 91  || cx.char(pos + 1) !== 94 ) return -1;
  const m = REF.exec(cx.slice(pos, Math.min(cx.end, pos + MAX_LABEL + 3)));
  if (!m) return -1;
  const labelTo = pos + 2 + m[1].length;
  return cx.addElement(
    cx.elt('FootnoteReference', pos, labelTo + 1, [cx.elt('FootnoteMark', pos, pos + 2), cx.elt('FootnoteLabel', pos + 2, labelTo), cx.elt('FootnoteMark', labelTo, labelTo + 1)]),
  );
}

class DefinitionParser implements LeafBlockParser {
  nextLine(_cx: BlockContext, _line: unknown, leaf: LeafBlock): boolean {
    if (leaf.parsers.length > 1) {
      leaf.parsers.length = 0;
      leaf.parsers.push(this);
    }
    return false;
  }

  finish(cx: BlockContext, leaf: LeafBlock): boolean {
    const m = DEF.exec(leaf.content);
    if (!m) return false;
    const from = leaf.start;
    const labelTo = from + 2 + m[1].length;
    const markTo = labelTo + 2;
    const textFrom = leaf.content.charCodeAt(markTo - from) === 32 ? markTo + 1 : markTo;
    const text = leaf.content.slice(textFrom - from);
    cx.addLeafElement(
      leaf,
      cx.elt('FootnoteDefinition', from, from + leaf.content.length, [
        cx.elt('FootnoteMark', from, from + 2),
        cx.elt('FootnoteLabel', from + 2, labelTo),
        cx.elt('FootnoteMark', labelTo, markTo),
        ...(text ? cx.parser.parseInline(text, textFrom) : []),
      ]),
    );
    return true;
  }
}

export const Footnotes: MarkdownConfig = {
  defineNodes: [{ name: 'FootnoteDefinition', block: true }, 'FootnoteReference', 'FootnoteMark', 'FootnoteLabel'],
  parseInline: [{ name: 'FootnoteReference', parse: parseReference, before: 'Link' }],
  parseBlock: [
    {
      name: 'FootnoteDefinition',
      before: 'LinkReference',
      leaf: (_cx, leaf) => (DEF.test(leaf.content) ? new DefinitionParser() : null),
    },
  ],
};
