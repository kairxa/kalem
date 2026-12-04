export type CriticKind = 'insert' | 'delete' | 'substitute' | 'highlight' | 'comment';

export interface CriticSpan {
  kind: CriticKind;
  from: number;
  to: number;
  innerFrom: number;
  innerTo: number;
  arrow?: number;
}

export interface FootnoteRef {
  label: string;
  from: number;
  to: number;
  defined: boolean;
}

export interface FootnoteDef {
  label: string;
  from: number;
  to: number;
  textFrom: number;
  textTo: number;
}

export interface DialectScan {
  critic: CriticSpan[];
  refs: FootnoteRef[];
  defs: FootnoteDef[];
}
