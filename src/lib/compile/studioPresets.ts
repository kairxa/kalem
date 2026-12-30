import type { InteriorPreset, PageSize, PdfInterior } from '../ipc';

interface StudioPresetDef {
  id: Exclude<InteriorPreset, 'custom'>;
  interior: PdfInterior;
}

export const STUDIO_PRESETS: readonly StudioPresetDef[] = [
  {
    id: 'classic',
    interior: {
      preset: 'classic',
      font_size_tenths: 105,
      leading_pct: 145,
      mirrored_margins: true,
      inside_mm: 20,
      outside_mm: 15,
      top_mm: 18,
      bottom_mm: 20,
      chapter_align: 'center',
      chapter_start: 'recto',
      header_style: 'book_and_chapter',
      page_number_pos: 'bottom_outer',
      large_initial: true,
      scene_break: 'asterism',
      widow_orphan: true,
    },
  },
  {
    id: 'modern',
    interior: {
      preset: 'modern',
      font_size_tenths: 105,
      leading_pct: 150,
      mirrored_margins: true,
      inside_mm: 19,
      outside_mm: 16,
      top_mm: 18,
      bottom_mm: 20,
      chapter_align: 'left',
      chapter_start: 'any',
      header_style: 'title_only',
      page_number_pos: 'top_outer',
      large_initial: false,
      scene_break: 'rule',
      widow_orphan: true,
    },
  },
  {
    id: 'trade',
    interior: {
      preset: 'trade',
      font_size_tenths: 110,
      leading_pct: 142,
      mirrored_margins: true,
      inside_mm: 22,
      outside_mm: 16,
      top_mm: 19,
      bottom_mm: 21,
      chapter_align: 'center',
      chapter_start: 'recto',
      header_style: 'author_and_title',
      page_number_pos: 'bottom_outer',
      large_initial: false,
      scene_break: 'stars',
      widow_orphan: true,
    },
  },
  {
    id: 'serial',
    interior: {
      preset: 'serial',
      font_size_tenths: 105,
      leading_pct: 145,
      mirrored_margins: false,
      inside_mm: 16,
      outside_mm: 16,
      top_mm: 18,
      bottom_mm: 20,
      chapter_align: 'left',
      chapter_start: 'any',
      header_style: 'title_only',
      page_number_pos: 'bottom_center',
      large_initial: false,
      scene_break: 'stars',
      widow_orphan: true,
    },
  },
  {
    id: 'essay',
    interior: {
      preset: 'essay',
      font_size_tenths: 110,
      leading_pct: 155,
      mirrored_margins: true,
      inside_mm: 22,
      outside_mm: 18,
      top_mm: 20,
      bottom_mm: 22,
      chapter_align: 'left',
      chapter_start: 'any',
      header_style: 'book_and_chapter',
      page_number_pos: 'bottom_center',
      large_initial: false,
      scene_break: 'fleuron',
      widow_orphan: true,
    },
  },
];

export function defaultStudioInterior(): PdfInterior {
  return structuredClone(STUDIO_PRESETS[0].interior);
}

export function interiorForPreset(id: Exclude<InteriorPreset, 'custom'>): PdfInterior {
  const found = STUDIO_PRESETS.find((p) => p.id === id) ?? STUDIO_PRESETS[0];
  return structuredClone(found.interior);
}

export const PDF_PAGE_SIZES: readonly PageSize[] = [
  'a5',
  'trade',
  'kdp_5x8',
  'kdp_525x8',
  'kdp_55x85',
  'id_13x19',
  'id_14x20',
  'a4',
  'letter',
];
