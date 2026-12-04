import { markdownLanguage } from '@codemirror/lang-markdown';
import { Language } from '@codemirror/language';
import type { MarkdownParser } from '@lezer/markdown';
import { CriticMarkup } from './critic';
import { Footnotes } from './footnote';

export const proseParser: MarkdownParser = (markdownLanguage.parser as MarkdownParser).configure([CriticMarkup, Footnotes]);

export const proseLanguage = new Language(markdownLanguage.data, proseParser, [], 'markdown');
