import { MOCKUP_BODY } from './mock-mockup-prose';

function replaceOnce(text: string, from: string, to: string): string {
  const at = text.indexOf(from);
  if (at < 0 || text.indexOf(from, at + 1) >= 0) throw new Error(`annotated seed: "${from}" must occur exactly once`);
  return text.slice(0, at) + to + text.slice(at + from.length);
}

export const ANNOTATED_COMMENT = 'Decide the colour; echo it in ch. 4?';
export const ANNOTATED_FOOTNOTE = 'Check against the 1989 ferry timetable in Research.';

export const ANNOTATED_BODY: string = [
  ['Paper lanterns, hundreds of them,', 'Paper lanterns, {~~hundreds~>dozens~~} of them,'],
  ['shrine steps in loose constellations', 'shrine steps in {--loose --}constellations'],
  ['stopped running in eighty-nine,”', 'stopped running in eighty-nine[^1],”'],
  ['a lot of things.”', 'a lot of things{++, most of them wrong++}.”'],
  [
    'burning a colour that was not quite orange and not quite',
    `burning {==a colour that was not quite orange==}{>>${ANNOTATED_COMMENT}<<} and not quite`,
  ],
  ['funeral, caught.\n', `funeral, caught.\n\n[^1]: ${ANNOTATED_FOOTNOTE}\n`],
].reduce((body, [a, b]) => replaceOnce(body, a, b), MOCKUP_BODY);

export function paragraph(n: number, body: string = ANNOTATED_BODY): string {
  return body.split('\n\n')[n - 1];
}

export const ANNOTATED_LONG_TITLE = 'Long Night (annotated)';
export const ANNOTATED_LONG_COUNTS = { comments: 100, footnotes: 40, suggestions: 100 } as const;

export function annotateLong(base: string): string {
  const paras = base.trimEnd().split('\n\n');
  const n = paras.length;
  if (n < 100) throw new Error('annotateLong needs at least 100 paragraphs');
  const words = paras.map((p) => p.split(' '));
  const at = (k: number, of: number) => Math.min(n - 1, Math.floor((k * n) / of));
  for (let c = 0; c < 100; c++) {
    const w = words[at(c, 100)];
    w[3] = `{==${w[3]}==}{>>note ${c + 1}<<}`;
  }
  for (let f = 0; f < 40; f++) {
    const w = words[Math.min(n - 1, at(f, 40) + 1)];
    w[12] = `${w[12]}[^${f + 1}]`;
  }
  for (let s = 0; s < 100; s++) {
    const w = words[Math.min(n - 1, at(s, 100) + 2) % n];
    const kind = s % 3;
    w[20] = kind === 0 ? `{++${w[20]}++}` : kind === 1 ? `{--${w[20]}--}` : `{~~${w[20]}~>${w[20]}s~~}`;
  }
  const defs = Array.from({ length: 40 }, (_, f) => `[^${f + 1}]: Footnote ${f + 1} text.`);
  return words.map((w) => w.join(' ')).join('\n\n') + '\n\n' + defs.join('\n\n') + '\n';
}

export const TAGGED_NOTES = ['@ai: The ferry “stopped running in eighty-nine” later in this scene.', '@ai: Sumi’s lantern is paper in the Codex.'] as const;
export const TAGGED_FOLLOWERS = ['@ai: “close” comes back two lines later.', '@ai: Matches the narration’s “as if” above.'] as const;
export const TAGGED_SUGGESTIONS = [
  { old: 'close enough', new: 'near enough' },
  { old: 'like it owed him money', new: 'as if it owed him money' },
] as const;
export const TAGGED_APPLY_TITLE = 'Check continuity';

export const TAGGED_BODY: string = [
  ['The ferry was late,', `{==The ferry was late==}{>>${TAGGED_NOTES[0]}<<},`],
  ['her grandmother’s brass lantern', `her grandmother’s {==brass lantern==}{>>${TAGGED_NOTES[1]}<<}`],
  [TAGGED_SUGGESTIONS[0].old, `{~~${TAGGED_SUGGESTIONS[0].old}~>${TAGGED_SUGGESTIONS[0].new}~~}{>>${TAGGED_FOLLOWERS[0]}<<}`],
  [TAGGED_SUGGESTIONS[1].old, `{~~${TAGGED_SUGGESTIONS[1].old}~>${TAGGED_SUGGESTIONS[1].new}~~}{>>${TAGGED_FOLLOWERS[1]}<<}`],
].reduce((body, [a, b]) => replaceOnce(body, a, b), ANNOTATED_BODY);

export const TAGGED_OLDER: string = replaceOnce(ANNOTATED_BODY, ' Its wick, which had not been lit since the funeral, caught.', '');
