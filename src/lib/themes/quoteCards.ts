import type { MessageKey } from '../i18n';
import type { QuoteCardAspect } from './quoteCardIds';

export type { QuoteCardAspect };
type QuoteCardFrameStyle = 'clean' | 'single-frame' | 'double-frame' | 'matted';
type QuoteCardFont = 'serif' | 'mono';

interface QuoteCardMatteStop {
  readonly x: number;
  readonly y: number;
  readonly r: number;
  readonly color: string;
}

export interface QuoteCardTheme {
  readonly id: string;
  readonly labelKey: MessageKey;
  readonly bg: string;
  readonly ink: string;
  readonly inkSecondary: string;
  readonly colophon: string;
  readonly accent: string;
  readonly rule: string;
  readonly frameStyle: QuoteCardFrameStyle;
  readonly font: QuoteCardFont;
  readonly paperGrain: number;
  readonly matteBase?: string;
  readonly matteStops?: readonly QuoteCardMatteStop[];
}

export const QUOTE_CARD_THEMES: readonly QuoteCardTheme[] = [
  {
    id: 'paper',
    labelKey: 'quoteCard.theme.paper',
    bg: '#F5EFE2',
    ink: '#2B2620',
    inkSecondary: '#574E42',
    colophon: '#665C4E',
    accent: '#9C6A2E',
    rule: '#D8CEBC',
    frameStyle: 'clean',
    font: 'serif',
    paperGrain: 0.022,
  },
  {
    id: 'utsuwa-dark',
    labelKey: 'quoteCard.theme.utsuwaDark',
    bg: '#1F1E1C',
    ink: '#ECE6DC',
    inkSecondary: '#BDB5A9',
    colophon: '#A19A8F',
    accent: '#DDA967',
    rule: '#383531',
    frameStyle: 'clean',
    font: 'serif',
    paperGrain: 0.018,
  },
  {
    id: 'utsuwa-light',
    labelKey: 'quoteCard.theme.utsuwaLight',
    bg: '#F8F6F1',
    ink: '#272420',
    inkSecondary: '#544E46',
    colophon: '#635C53',
    accent: '#99692C',
    rule: '#DDD7CC',
    frameStyle: 'clean',
    font: 'serif',
    paperGrain: 0.016,
  },
  {
    id: 'midnight-ink',
    labelKey: 'quoteCard.theme.midnightInk',
    bg: '#171D2B',
    ink: '#EAE6DC',
    inkSecondary: '#B6BCC9',
    colophon: '#99A2B3',
    accent: '#D6B06E',
    rule: '#2D364B',
    frameStyle: 'single-frame',
    font: 'serif',
    paperGrain: 0.02,
  },
  {
    id: 'forest-cloth',
    labelKey: 'quoteCard.theme.forestCloth',
    bg: '#1B2721',
    ink: '#ECE8DD',
    inkSecondary: '#B5C2B9',
    colophon: '#98A89E',
    accent: '#CFA666',
    rule: '#304238',
    frameStyle: 'single-frame',
    font: 'serif',
    paperGrain: 0.024,
  },
  {
    id: 'oxblood',
    labelKey: 'quoteCard.theme.oxblood',
    bg: '#2D181C',
    ink: '#F1E8DF',
    inkSecondary: '#CBB7B2',
    colophon: '#B39C97',
    accent: '#D9AF6D',
    rule: '#4A2B31',
    frameStyle: 'single-frame',
    font: 'serif',
    paperGrain: 0.022,
  },
  {
    id: 'folio-cream',
    labelKey: 'quoteCard.theme.folioCream',
    bg: '#F2EAD9',
    ink: '#26211B',
    inkSecondary: '#534A3E',
    colophon: '#615749',
    accent: '#8C5E28',
    rule: '#D2C5AC',
    frameStyle: 'double-frame',
    font: 'serif',
    paperGrain: 0.024,
  },
  {
    id: 'slate-mono',
    labelKey: 'quoteCard.theme.slateMono',
    bg: '#E6E9ED',
    ink: '#1E242B',
    inkSecondary: '#454F5B',
    colophon: '#525E6C',
    accent: '#465B73',
    rule: '#C7CFD9',
    frameStyle: 'single-frame',
    font: 'serif',
    paperGrain: 0.016,
  },
  {
    id: 'dusk-wisteria',
    labelKey: 'quoteCard.theme.duskWisteria',
    bg: '#231F2B',
    ink: '#EDEAF2',
    inkSecondary: '#BDB6CA',
    colophon: '#A29AB2',
    accent: '#C5A2DE',
    rule: '#3C354A',
    frameStyle: 'clean',
    font: 'serif',
    paperGrain: 0.018,
  },
  {
    id: 'terracotta',
    labelKey: 'quoteCard.theme.terracotta',
    bg: '#3B221B',
    ink: '#F5ECE2',
    inkSecondary: '#D6BFB1',
    colophon: '#BEA393',
    accent: '#E5AC72',
    rule: '#5B382D',
    frameStyle: 'clean',
    font: 'serif',
    paperGrain: 0.024,
  },
  {
    id: 'typewriter-bond',
    labelKey: 'quoteCard.theme.typewriterBond',
    bg: '#F3F2EE',
    ink: '#222220',
    inkSecondary: '#4E4D49',
    colophon: '#5E5D58',
    accent: '#A94935',
    rule: '#D5D3CA',
    frameStyle: 'clean',
    font: 'mono',
    paperGrain: 0.02,
  },
  {
    id: 'noir-contrast',
    labelKey: 'quoteCard.theme.noirContrast',
    bg: '#0D0D0D',
    ink: '#FAF8F4',
    inkSecondary: '#CFCBC4',
    colophon: '#B0ACA4',
    accent: '#F0EDE6',
    rule: '#3A3A3A',
    frameStyle: 'single-frame',
    font: 'serif',
    paperGrain: 0,
  },
  {
    id: 'lantern-dusk',
    labelKey: 'quoteCard.theme.lanternDusk',
    bg: '#FAF6EE',
    ink: '#26211C',
    inkSecondary: '#544B41',
    colophon: '#63594D',
    accent: '#A0692B',
    rule: '#E0D6C6',
    frameStyle: 'matted',
    font: 'serif',
    paperGrain: 0.014,
    matteBase: '#272026',
    matteStops: [
      { x: 0.18, y: 0.22, r: 0.65, color: '#B87A42' },
      { x: 0.84, y: 0.25, r: 0.6, color: '#6E4C5E' },
      { x: 0.52, y: 0.88, r: 0.68, color: '#394158' },
    ],
  },
  {
    id: 'harbour-mist',
    labelKey: 'quoteCard.theme.harbourMist',
    bg: '#F8F9F7',
    ink: '#1F262A',
    inkSecondary: '#47535A',
    colophon: '#56636B',
    accent: '#3F6A73',
    rule: '#D5DEE0',
    frameStyle: 'matted',
    font: 'serif',
    paperGrain: 0.012,
    matteBase: '#4B636E',
    matteStops: [
      { x: 0.2, y: 0.2, r: 0.68, color: '#9AB8B4' },
      { x: 0.82, y: 0.3, r: 0.62, color: '#6B8CA0' },
      { x: 0.48, y: 0.86, r: 0.64, color: '#C4CBBF' },
    ],
  },
  {
    id: 'sakura-washi',
    labelKey: 'quoteCard.theme.sakuraWashi',
    bg: '#FCF9F6',
    ink: '#2B2225',
    inkSecondary: '#59484D',
    colophon: '#68555B',
    accent: '#9E5668',
    rule: '#E6D8DC',
    frameStyle: 'matted',
    font: 'serif',
    paperGrain: 0.014,
    matteBase: '#D9C0C2',
    matteStops: [
      { x: 0.16, y: 0.22, r: 0.62, color: '#E8B5B8' },
      { x: 0.85, y: 0.28, r: 0.64, color: '#C9B3C9' },
      { x: 0.45, y: 0.85, r: 0.66, color: '#EBD3BA' },
    ],
  },
  {
    id: 'autumn-maple',
    labelKey: 'quoteCard.theme.autumnMaple',
    bg: '#FBF6EE',
    ink: '#2A211B',
    inkSecondary: '#594A3E',
    colophon: '#68574A',
    accent: '#A24B34',
    rule: '#E2D4C4',
    frameStyle: 'matted',
    font: 'serif',
    paperGrain: 0.016,
    matteBase: '#6B4232',
    matteStops: [
      { x: 0.18, y: 0.24, r: 0.65, color: '#C67D46' },
      { x: 0.84, y: 0.22, r: 0.6, color: '#9F4A3B' },
      { x: 0.52, y: 0.86, r: 0.68, color: '#B49354' },
    ],
  },
] as const;

export function findQuoteCardTheme(id: string): QuoteCardTheme {
  return QUOTE_CARD_THEMES.find((item) => item.id === id) ?? QUOTE_CARD_THEMES[0];
}
