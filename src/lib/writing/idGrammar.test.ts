import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { compileIdRules, lintIndonesianParagraph, type IdGrammarRules } from './idGrammar';
import { looksIndonesian } from './text';

const rulesJson = JSON.parse(
  readFileSync(resolve(process.cwd(), 'tools/packs/id-grammar-rules.json'), 'utf8'),
) as IdGrammarRules;
const rules = compileIdRules(rulesJson);

function lint(
  text: string,
  preset: 'fiction' | 'standard' = 'fiction',
  customWords: string[] = [],
  ignoredRules: string[] = [],
  nextParagraphOpensQuote = false,
) {
  return lintIndonesianParagraph(text, 0, rules, {
    preset,
    customWords: new Set(customWords.map((w) => w.toLowerCase())),
    ignoredRules: new Set(ignoredRules),
    nextParagraphOpensQuote,
  });
}

describe('Indonesian Tier 1 EYD V & Prose Checker', () => {
  it('catches di- preposition vs passive verb errors without false positives on valid words', () => {
    const bad = lint('Ia duduk dirumah sambil melihat roti yang di makan kucingnya.');
    const diLints = bad.filter((l) => l.rule === 'IdDiPrefix');
    expect(diLints.map((l) => l.suggestions[0])).toEqual(['di rumah', 'dimakan']);

    const clean = lint(
      'Ia duduk di rumah sambil menatap dinding dingin di pihak lain, lalu memikirkan dinas dan diskusi di ulang tahunnya.',
    );
    expect(clean.filter((l) => l.rule === 'IdDiPrefix')).toEqual([]);

    const poss = lint('Buku itu tertinggal dikamarnya saat halaman dibalik di Jakarta.');
    expect(poss.filter((l) => l.rule === 'IdDiPrefix').map((l) => l.suggestions[0])).toEqual(['di kamarnya']);
    const passiveAndNouns = lint(
      'Ia ditelepon ibunya setelah dipenjara lima tahun, lalu tidur di tumpukan jerami dan bekerja di organisasi itu.',
    );
    expect(passiveAndNouns.filter((l) => l.rule === 'IdDiPrefix')).toEqual([]);
    expect(bad.filter((l) => l.rule === 'IdDiPrefix').every((l) => l.kind === 'spelling')).toBe(true);
  });
  it('catches kata baku in narration and mutes it inside dialogue', () => {
    const narr = lint('Ia menimbang resiko praktek itu sambil menarik nafas panjang dan mencoba merubah rencana.');
    const baku = narr.filter((l) => l.rule === 'IdKataBaku');
    expect(baku.map((l) => l.suggestions[0])).toEqual(['risiko', 'praktik', 'napas', 'mengubah']);

    const apos = lint("Ia memanjatkan do'a dan meminta ma'af dengan tulus.");
    expect(apos.filter((l) => l.rule === 'IdKataBaku').map((l) => l.suggestions[0])).toEqual(['doa', 'maaf']);

    const dial = lint('"Aku nggak peduli soal resiko atau praktek itu, sekedar nafas saja susah!" ujarnya.');
    expect(dial.filter((l) => l.rule === 'IdKataBaku')).toEqual([]);

    const homographs = lint('Karna melihat rubah bersembunyi dekat kain sutra pada masa senja.');
    expect(homographs.filter((l) => l.rule === 'IdKataBaku')).toEqual([]);
  });

  it('respects customWords (Codex names) and ignoredRules', () => {
    const withCustom = lint('Ia menimbang resiko besar.', 'fiction', ['resiko']);
    expect(withCustom.filter((l) => l.rule === 'IdKataBaku')).toEqual([]);

    const ignored = lint('Ia menimbang resiko besar.', 'fiction', [], ['IdKataBaku']);
    expect(ignored).toEqual([]);
  });

  it('catches pleonasms while protecting lexicalized reduplications', () => {
    const bad = lint(
      'Para bapak-bapak berkumpul agar supaya acara berjalan, demi untuk melihat pemandangan yang sangat indah sekali.',
    );
    const pleo = bad.filter((l) => l.rule === 'IdPleonasm');
    expect(pleo.map((l) => l.suggestions[0])).toEqual(['Para bapak', 'agar', 'demi', 'sangat indah']);

    const sup = lint('Ini adalah karya paling terbaik tahun ini.');
    expect(sup.filter((l) => l.rule === 'IdPleonasm')[0]?.suggestions).toEqual(['terbaik']);

    const dirWithObj = lint('Ia naik ke atas panggung lalu masuk ke dalam kamar dengan tenang.');
    expect(dirWithObj.filter((l) => l.rule === 'IdPleonasm')).toEqual([]);
    const dirBare = lint('Ia naik ke atas, lalu masuk ke dalam.');
    expect(dirBare.filter((l) => l.rule === 'IdPleonasm').map((l) => l.suggestions[0])).toEqual(['naik', 'masuk']);

    const clean = lint('Banyak kupu-kupu terbang di taman, sementara semua undang-undang tetap berlaku.');
    expect(clean.filter((l) => l.rule === 'IdPleonasm')).toEqual([]);
  });

  it('catches EYD V dialogue punctuation issues without flagging clean dialogue or action beats', () => {
    const periodTag = lint('"Aku pulang." katanya pelan.');
    expect(periodTag.filter((l) => l.rule === 'IdDialoguePunct')[0]?.suggestions).toEqual([',"']);

    const missingComma = lint('"Aku pulang" ujarnya.');
    expect(missingComma.filter((l) => l.rule === 'IdDialoguePunct')[0]?.suggestions).toEqual(['g,"']);

    const straySpace = lint('" Aku pulang," katanya.');
    expect(straySpace.filter((l) => l.rule === 'IdDialoguePunct')[0]?.suggestions).toEqual(['"']);

    const unclosed = lint('"Aku belum selesai bicara.');
    expect(unclosed.filter((l) => l.rule === 'IdDialoguePunct')).toHaveLength(1);

    const clean = lint('"Aku pulang," katanya. "Tunggu sebentar..." bisiknya. "Siap!" senyumnya merekah.');
    expect(clean.filter((l) => l.rule === 'IdDialoguePunct')).toEqual([]);

    const inch = lint('Layarnya 5" saja, lalu ia berkata, "Ini praktek biasa," ujarnya.');
    expect(inch.filter((l) => l.rule === 'IdDialoguePunct')).toEqual([]);
    expect(inch.filter((l) => l.rule === 'IdKataBaku')).toEqual([]);

    const cont = lint('"Aku tidak peduli soal resiko itu.', 'fiction', [], [], true);
    expect(cont.filter((l) => l.rule === 'IdDialoguePunct')).toEqual([]);
    expect(cont.filter((l) => l.rule === 'IdKataBaku')).toEqual([]);
  });

  it('flags space-separated duplicate words with kata-ulang hyphenation first and deletion for function words', () => {
    const dup = lint('Anak anak berjalan pelan-pelan menyusuri lorong lorong itu dengan hati-hati.');
    const rep = dup.filter((l) => l.rule === 'IdRepeatedWord');
    expect(rep).toHaveLength(2);
    expect(rep[0].suggestions).toEqual(['Anak-anak', 'Anak']);
    expect(rep[1].suggestions).toEqual(['lorong-lorong', 'lorong']);

    const funcDup = lint('Cerita yang yang panjang itu berakhir.');
    expect(funcDup.filter((l) => l.rule === 'IdRepeatedWord')[0]?.suggestions).toEqual(['yang']);
  });

  it('recognizes short Indonesian dialogue lines, avoids English -nya name collisions, and stays linear-time', () => {
    expect(looksIndonesian('"Aku pulang," katanya.')).toBe(true);
    expect(looksIndonesian('"Tunggu sebentar di sini," bisiknya pelan.')).toBe(true);
    expect(looksIndonesian('Tanya smiled at Sonya.')).toBe(false);
    expect(looksIndonesian('Mari and Sana left.')).toBe(false);

    expect(lint('Ia memanjatkan do’a di beranda.').filter((l) => l.rule === 'IdKataBaku').map((l) => l.suggestions[0])).toEqual(['doa']);

    const huge = '"a" '.repeat(25_000);
    const t0 = performance.now();
    lint(huge, 'standard');
    expect(performance.now() - t0).toBeLessThan(2000);
  });

  it('handles crutch words gently in fiction preset and strictly in standard preset', () => {
    const single = lint('Tiba-tiba hujan turun deras di halaman.');
    expect(single.filter((l) => l.rule === 'IdCrutchWord')).toEqual([]);

    const singleStd = lint('Tiba-tiba hujan turun deras di halaman.', 'standard');
    expect(singleStd.filter((l) => l.rule === 'IdCrutchWord')).toHaveLength(1);

    const repeated = lint('Tiba-tiba pintu terbuka. Tiba-tiba lampu padam.');
    expect(repeated.filter((l) => l.rule === 'IdCrutchWord')).toHaveLength(1);
  });

  it('detects close-proximity echo words in standard preset without tripping on kata ulang or dialogue', () => {
    const echo = lint(
      'Lentera redup menyinari lorong batu, dan lentera tua itu bergetar tertiup angin.',
      'standard',
    );
    expect(echo.filter((l) => l.rule === 'IdEchoWord')).toHaveLength(1);

    const redup = lint('Ia melangkah pelan-pelan dengan napas pelan di beranda.', 'standard');
    expect(redup.filter((l) => l.rule === 'IdEchoWord')).toEqual([]);

    const inDial = lint('"Lentera ini panas," katanya sambil memegang lentera.', 'standard');
    expect(inDial.filter((l) => l.rule === 'IdEchoWord')).toEqual([]);
  });
});
