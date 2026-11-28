<!-- Page title and one line of context. -->
<script lang="ts">
  let { title, sub }: { title: string; sub?: string } = $props();
</script>

<h1>{title}</h1>
{#if sub}<p class="sub">{sub}</p>{/if}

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
