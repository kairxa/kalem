import { markdownLanguage } from '@codemirror/lang-markdown';
import { Language } from '@codemirror/language';
import type { MarkdownParser } from '@lezer/markdown';
import { CriticMarkup } from './critic';
import { Footnotes } from './footnote';
import { Furigana } from './furigana';

export const proseParser: MarkdownParser = (markdownLanguage.parser as MarkdownParser).configure([CriticMarkup, Furigana, Footnotes]);

export const proseLanguage = new Language(markdownLanguage.data, proseParser, [], 'markdown');
