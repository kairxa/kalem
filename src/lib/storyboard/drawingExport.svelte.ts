import type { SketchKind } from '../ipc/types/SketchKind';

export type DrawingExportScope = 'chapter' | 'page';

interface DrawingDialogTarget {
  scope: DrawingExportScope;
  blockIndex: number | null;
}

export interface DrawingShareTarget {
  docId: string;
  blockIndex: number;
  folioHeading: string;
  kind: SketchKind;
  hasUnderlay: boolean;
  externalRough?: boolean;
}

class DrawingExportStore {
  dialogTarget = $state.raw<DrawingDialogTarget | null>(null);
  shareTarget = $state.raw<DrawingShareTarget | null>(null);

  openDialog(scope: DrawingExportScope, blockIndex: number | null): void {
    this.shareTarget = null;
    this.dialogTarget = { scope, blockIndex };
  }

  openShare(target: DrawingShareTarget): void {
    this.dialogTarget = null;
    this.shareTarget = target;
  }

  closeDialog(): void {
    this.dialogTarget = null;
  }

  closeShare(): void {
    this.shareTarget = null;
  }

  reset(): void {
    this.dialogTarget = null;
    this.shareTarget = null;
  }
}

export const drawingExport = new DrawingExportStore();
