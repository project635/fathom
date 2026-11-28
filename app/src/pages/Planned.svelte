<!-- Placeholder for pages that a later phase delivers. -->
<script lang="ts">
  import type { Page } from "../lib/pages";
  let { page }: { page: Page } = $props();
</script>

<div class="planned">
  <h1>{page.label}</h1>
  <p>{page.blurb}</p>
  <p class="when">This page is built in Phase {page.phase}.</p>
</div>

<style>
  .planned {
    max-width: 60ch;
    padding-top: var(--space-6);
  }
  h1 {
    font-family: var(--font-display);
    font-size: var(--t-2xl);
  }
  p {
    font-size: var(--t-lg);
  }
  .when {
    color: var(--text-2);
    font-size: var(--t-md);
    border-left: 3px solid var(--accent);
    padding-left: var(--space-3);
  }
</style>
