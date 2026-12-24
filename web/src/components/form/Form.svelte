<script lang="ts">
  // Generic form over the field format of DESIGN 6.1. It writes only the keys its fields name (through
  // schema.writeField, which applies `omit`) and never touches other keys of the params object. `show_if` is checked
  // again after every change. Labels follow the page's language. A field with `from` has no control: it is written with
  // its source. A form is built for one params object; the views build a new one (a keyed block) when that changes.
  import {L, type Label} from "../../lib/i18n.svelte";
  import {fieldMap, fieldValue, fieldVisible, writeDerived, writeField} from "../../lib/schema";
  import Field from "./Field.svelte";
  import InfoLine from "./InfoLine.svelte";
  import type {Field as FieldSpec, FormApi} from "./types";

  let {
    fields,
    allFields = undefined,
    getParams,
    onChange,
    idPrefix = "f",
    help = null,
    info = null,
  }: {
    fields: FieldSpec[];
    allFields?: FieldSpec[];
    getParams: () => Record<string, any>;
    onChange: (field: FieldSpec) => void;
    idPrefix?: string;
    help?: Label;
    info?: string | null;
  } = $props();

  // svelte-ignore state_referenced_locally
  const byKey = fieldMap(allFields || fields);
  let tick = $state(0);
  const syncs = new Map<string, () => void>();

  const api: FormApi = {
    value: (field) => fieldValue(field, getParams()),
    write(field, value) {
      const params = getParams();
      writeField(params, field, value);
      writeDerived(params, byKey, field);
      tick += 1;
      onChange(field);
    },
    sync(key, show) {
      syncs.set(key, show);
      return () => syncs.delete(key);
    },
    // svelte-ignore state_referenced_locally
    idPrefix,
  };

  // Show the stored value of `key` again after something else changed it (the next base plan, DESIGN 9.6), without
  // building the form again, so another field being typed in keeps its text and focus. Number and duration fields and the
  // plans of 干员培养 only; false otherwise.
  export function refreshField(key: string): boolean {
    const show = syncs.get(key);
    if (!show) return false;
    show();
    tick += 1;
    return true;
  }

  function visible(field: FieldSpec, _tick: number): boolean {
    return fieldVisible(field, getParams(), byKey);
  }

  // `beside`: a number in the row of the tick box it belongs to (a bool field before it), its help and error under that row.
  // svelte-ignore state_referenced_locally
  const layout = (() => {
    const rows: {field: FieldSpec; besides: FieldSpec[]}[] = [];
    const all: {field: FieldSpec; besides: FieldSpec[]}[] = [];
    for (const field of fields) {
      if (field.from) continue; // derived from another field (`from`), written with it, never shown
      const box = field.beside ? all.find((other) => other.field.key === field.beside && other.field.kind === "bool") : null;
      const row = {field, besides: []};
      all.push(row);
      if (box) box.besides.push(field);
      else rows.push(row);
    }
    return rows;
  })();

  const intro = $derived(L(help));
</script>

<div class="form">
  {#if info}<InfoLine name={info} />{/if}
  {#if intro}<p class="help form-help">{intro}</p>{/if}
  {#each layout as row (row.field.key)}
    <Field field={row.field} form={api} hidden={!visible(row.field, tick)} hasBeside={row.besides.length > 0}>
      {#each row.besides as beside (beside.key)}
        <Field field={beside} form={api} hidden={!visible(beside, tick)} beside />
      {/each}
    </Field>
  {/each}
</div>
