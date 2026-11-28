<!-- A titled field page (board, memory): title, one line of context, fields. -->
<script lang="ts">
  import type { Field } from "../lib/fields";
  import type { Insight } from "../types/generated/Insight";
  import FieldList from "../components/FieldList.svelte";
  import InsightNote from "../components/InsightNote.svelte";

  let { title, sub, fields, insights = [] }: { title: string; sub: string; fields: Field[]; insights?: Insight[] } = $props();
</script>

<h1>{title}</h1>
<p class="sub">{sub}</p>
{#each insights as i (i.id)}<InsightNote insight={i} />{/each}
<FieldList {fields} />

<style>
  h1 {
    font-family: var(--font-display);
    font-size: var(--t-2xl);
  }
  .sub {
    margin: var(--space-1) 0 var(--space-5);
    color: var(--text-2);
    font-size: var(--t-lg);
    max-width: 70ch;
  }
</style>
