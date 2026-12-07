import { t, type MessageKey } from '../../i18n';
import type { GrammarLint } from '../../writing/text';

const STATIC_RULES = new Map<string, MessageKey>([
  ['SentenceCapitalization', 'grammar.msgCapitalize'],
  ['Spaces', 'grammar.msgSpaces'],
  ['UnclosedQuotes', 'grammar.msgUnclosedQuotes'],
  ['WrongQuotes', 'grammar.msgWrongQuotes'],
  ['LongSentences', 'grammar.msgLongSentence'],
]);

const WORD_RULES = new Map<string, MessageKey>([
  ['SpellCheck', 'grammar.msgSpelling'],
  ['RepeatedWords', 'grammar.msgRepeated'],
  ['IdCrutchWord', 'grammar.msgIdCrutch'],
  ['IdEchoWord', 'grammar.msgIdEcho'],
]);

function formatAnA(lint: GrammarLint): string | null {
  const first = (lint.suggestions[0] ?? '').toLowerCase();
  if (first === 'a') return t('grammar.msgUseA');
  if (first === 'an') return t('grammar.msgUseAn');
  return null;
}

function formatIdDialogue(lint: GrammarLint): string {
  if (lint.suggestions.length === 0) return t('grammar.msgIdDialogueUnclosed');
  return lint.suggestions[0]?.includes(',') ? t('grammar.msgIdDialogueComma') : t('grammar.msgIdDialogueSpace');
}

export function formatGrammarMessage(lint: GrammarLint, word: string): string {
  const staticKey = STATIC_RULES.get(lint.rule);
  if (staticKey) return t(staticKey);
  const wordKey = WORD_RULES.get(lint.rule);
  if (wordKey && word) return t(wordKey, { word });
  if (lint.rule === 'AnA') return formatAnA(lint) ?? lint.message;
  const fix = lint.suggestions[0];
  if (lint.rule === 'IdKataBaku' && fix) return t('grammar.msgIdKataBaku', { fix });
  if (lint.rule === 'IdDiPrefix' && fix) {
    return fix.includes(' ') ? t('grammar.msgIdDiSplit', { fix }) : t('grammar.msgIdDiJoin', { fix });
  }
  if (lint.rule === 'IdPleonasm' && fix) return t('grammar.msgIdPleonasm', { fix });
  if (lint.rule === 'IdDialoguePunct') return formatIdDialogue(lint);
  if (lint.rule === 'IdRepeatedWord' && word) {
    const firstWord = word.split(/\s+/)[0] || lint.suggestions.at(-1) || word;
    return t('grammar.msgRepeated', { word: firstWord });
  }
  return lint.message;
}
