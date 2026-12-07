import { describe, expect, it } from 'vitest';
import { t } from '../../i18n';
import type { GrammarLint } from '../../writing/text';
import { formatGrammarMessage } from './grammarMessage';

function lint(rule: string, suggestions: string[] = [], message = 'fallback'): GrammarLint {
  return { from: 0, to: 4, kind: 'grammar', rule, message, suggestions };
}

describe('formatGrammarMessage', () => {
  it('formats static, word-based, AnA, and Indonesian rule messages identically', () => {
    expect(formatGrammarMessage(lint('Spaces'), '  ')).toBe(t('grammar.msgSpaces'));
    expect(formatGrammarMessage(lint('SpellCheck'), 'teh')).toBe(t('grammar.msgSpelling', { word: 'teh' }));
    expect(formatGrammarMessage(lint('SpellCheck'), '')).toBe('fallback');
    expect(formatGrammarMessage(lint('AnA', ['an']), 'a')).toBe(t('grammar.msgUseAn'));
    expect(formatGrammarMessage(lint('AnA', ['a']), 'an')).toBe(t('grammar.msgUseA'));
    expect(formatGrammarMessage(lint('AnA', ['other']), 'a')).toBe('fallback');
    expect(formatGrammarMessage(lint('IdKataBaku', ['praktik']), 'praktek')).toBe(t('grammar.msgIdKataBaku', { fix: 'praktik' }));
    expect(formatGrammarMessage(lint('IdDiPrefix', ['di rumah']), 'dirumah')).toBe(t('grammar.msgIdDiSplit', { fix: 'di rumah' }));
    expect(formatGrammarMessage(lint('IdDiPrefix', ['dibaca']), 'di baca')).toBe(t('grammar.msgIdDiJoin', { fix: 'dibaca' }));
    expect(formatGrammarMessage(lint('IdPleonasm', ['maju']), 'maju ke depan')).toBe(t('grammar.msgIdPleonasm', { fix: 'maju' }));
    expect(formatGrammarMessage(lint('IdDialoguePunct', []), '"hi')).toBe(t('grammar.msgIdDialogueUnclosed'));
    expect(formatGrammarMessage(lint('IdDialoguePunct', ['"Halo,"']), '"Halo."')).toBe(t('grammar.msgIdDialogueComma'));
    expect(formatGrammarMessage(lint('IdDialoguePunct', ['"Halo" kata']), '"Halo"kata')).toBe(t('grammar.msgIdDialogueSpace'));
    expect(formatGrammarMessage(lint('IdRepeatedWord', ['yang']), 'yang yang')).toBe(t('grammar.msgRepeated', { word: 'yang' }));
    expect(formatGrammarMessage(lint('IdCrutchWord'), 'sebenarnya')).toBe(t('grammar.msgIdCrutch', { word: 'sebenarnya' }));
    expect(formatGrammarMessage(lint('IdEchoWord'), 'malam')).toBe(t('grammar.msgIdEcho', { word: 'malam' }));
    expect(formatGrammarMessage(lint('UnknownRule'), 'x')).toBe('fallback');
  });
});
