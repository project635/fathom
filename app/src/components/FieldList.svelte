<!-- Label/value grid. Easy mode adds a plain-English hint under each value;
     Pro mode hides hints and reveals the extra rows. -->
<script lang="ts">
  import type { Field } from "../lib/fields";
  import { app } from "../lib/state.svelte";

  let { fields }: { fields: Field[] } = $props();
  const shown = $derived(
    fields.filter((f) => (app.mode === "pro" || !f.pro) && !(f.optional && !f.value)),
  );
</script>

<dl class="fields">
  {#each shown as f (f.label)}
    <div class="row">
      <dt>{f.label}</dt>
      <dd>
        {#if f.value}
          <span class="value">{f.value}</span>
        {:else}
          <span class="missing">Not reported</span>
        {/if}
        {#if app.mode === "easy" && f.hint}
          <span class="hint">{f.hint}</span>
        {/if}
      </dd>
    </div>
  {/each}
</dl>

<style>
  .fields {
    margin: 0;
    display: grid;
    grid-template-columns: minmax(150px, 13rem) 1fr;
  }
  .row {
    display: contents;
  }
  dt,
  dd {
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  dt {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  dd {
    margin: 0;
    padding-left: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .value {
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .missing {
    color: var(--text-2);
    font-style: italic;
  }
  .hint {
    color: var(--text-2);
    font-size: var(--t-xs);
    max-width: 62ch;
  }
  @media (max-width: 640px) {
    .fields {
      grid-template-columns: 1fr;
    }
    dt {
      border-bottom: 0;
      padding-bottom: 0;
    }
    dd {
      padding-left: 0;
    }
  }
</style>
