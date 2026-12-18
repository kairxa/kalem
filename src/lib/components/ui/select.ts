export interface SelectOption {
  value: string;
  label: string;
  group?: string;
  disabled?: boolean;
  depth?: number;
  note?: string;
  swatch?: string[];
}

export interface SelectProps {
  value: string;
  options: SelectOption[];
  onchange: (value: string) => void;
  testid?: string;
  id?: string;
  labelledby?: string;
  label?: string;
  describedby?: string;
  disabled?: boolean;
  hideTriggerSwatch?: boolean;
  width?: 'full' | 'auto';
  class?: string;
  onkeydown?: (e: KeyboardEvent) => void;
  onfocus?: (e: FocusEvent) => void;
  onblur?: (e: FocusEvent) => void;
}
