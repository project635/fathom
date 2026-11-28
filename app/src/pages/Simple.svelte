<!-- A titled field page (board, memory): title, one line of context, fields. -->
<script lang="ts">
  import type { Field } from "../lib/fields";
  import FieldList from "../components/FieldList.svelte";

  let { title, sub, fields }: { title: string; sub: string; fields: Field[] } = $props();
</script>

<h1>{title}</h1>
<p class="sub">{sub}</p>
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
