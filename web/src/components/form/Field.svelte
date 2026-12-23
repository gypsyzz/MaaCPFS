<script lang="ts">
  // One field's row of a form: its control by kind (DESIGN 6.1), and the fields that stand `beside` it.
  import type {Snippet} from "svelte";
  import {L} from "../../lib/i18n.svelte";
  import {nextId} from "../../lib/ids";
  import BoolField from "./BoolField.svelte";
  import DropsField from "./DropsField.svelte";
  import DurationField from "./DurationField.svelte";
  import EnumField from "./EnumField.svelte";
  import FieldLabel from "./FieldLabel.svelte";
  import FlagsField from "./FlagsField.svelte";
  import MultiField from "./MultiField.svelte";
  import NumberField from "./NumberField.svelte";
  import OperListField from "./OperListField.svelte";
  import OperPlansField from "./OperPlansField.svelte";
  import OrderedMultiField from "./OrderedMultiField.svelte";
  import PlanFileField from "./PlanFileField.svelte";
  import ReadonlyField from "./ReadonlyField.svelte";
  import SlotsField from "./SlotsField.svelte";
  import StagesField from "./StagesField.svelte";
  import StringField from "./StringField.svelte";
  import TextField from "./TextField.svelte";
  import type {Field, FormApi} from "./types";

  let {field, form, hidden = false, beside = false, hasBeside = false, children = undefined}: {field: Field; form: FormApi; hidden?: boolean; beside?: boolean; hasBeside?: boolean; children?: Snippet} = $props();
  // svelte-ignore state_referenced_locally
  const id = nextId(form.idPrefix);
  const label = $derived(L(field.label, field.key));
</script>

<div class={["field", `field-${field.flags ? "multi" : field.kind}`, beside && "field-beside", hasBeside && "has-beside"]} data-key={field.key} {hidden}>
  {#if field.kind === "bool"}
    <BoolField {field} {form} {id} {label} />
  {:else if field.kind === "enum"}
    <EnumField {field} {form} {id} {label} />
  {:else if field.kind === "duration"}
    <DurationField {field} {form} {id} {label} />
  {:else if field.kind === "int" && field.flags}
    <FlagsField {field} {form} {id} {label} />
  {:else if field.kind === "int" || field.kind === "float"}
    <NumberField {field} {form} {id} {label} />
  {:else if field.kind === "string" && field.options_from === "infrast_plans"}
    <PlanFileField {field} {form} {id} {label} />
  {:else if field.kind === "string"}
    <StringField {field} {form} {id} {label} />
  {:else if field.kind === "list" && field.options_from === "stages"}
    <StagesField {field} {form} {id} {label} />
  {:else if field.kind === "list" && field.slots}
    <SlotsField {field} {form} {id} {label} />
  {:else if field.kind === "text" || field.kind === "list" || field.kind === "int_list"}
    <TextField {field} {form} {id} {label} />
  {:else if field.kind === "multi"}
    <MultiField {field} {form} {id} {label} />
  {:else if field.kind === "ordered_multi"}
    <OrderedMultiField {field} {form} {id} {label} />
  {:else if field.kind === "oper_plans"}
    <OperPlansField {field} {form} {id} {label} />
  {:else if field.kind === "oper_skills" || field.kind === "oper_support"}
    <OperListField {field} {form} {id} {label} />
  {:else if field.kind === "drops"}
    <DropsField {field} {form} {id} {label} />
  {:else if field.kind === "readonly"}
    <ReadonlyField {field} {form} {label} />
  {:else}
    <FieldLabel {id} {field} {label} />
    <p class="help">{`${field.kind}?`}</p>
  {/if}
  {@render children?.()}
</div>
