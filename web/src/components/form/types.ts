// What a field's control gets from its form (components/form/Form.svelte): the stored value, a way to write a new one
// (which applies `omit`, writes derived fields, re-checks `show_if` and saves), and a hook to show the stored value
// again in place when something else changed it (the next base plan, DESIGN 9.6).

export interface Field {
  key: string;
  kind: string;
  label?: any;
  help?: any;
  tab?: string;
  default?: any;
  omit?: string;
  options?: {value: any; label?: any; ask?: any}[];
  options_from?: string;
  min?: number;
  max?: number;
  step?: number;
  placeholder?: any;
  show_if?: any;
  beside?: string;
  // A tick box: what is asked before it is ticked.
  ask?: any;
  from?: string;
  [key: string]: any;
}

export interface FormApi {
  value(field: Field): any;
  write(field: Field, value: unknown): void;
  // Registers the control's way to show the stored value again; returns its removal.
  sync(key: string, show: () => void): () => void;
  idPrefix: string;
}
