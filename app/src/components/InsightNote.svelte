<!-- One finding from the insights engine, shown inline on a device page. -->
<script lang="ts">
  import type { Insight } from "../types/generated/Insight";
  let { insight }: { insight: Insight } = $props();
  const tag = { risk: "Problem", watch: "Worth checking", info: "Good to know" } as const;
</script>

<div class="note {insight.severity}" role="note">
  <span class="tag">{tag[insight.severity]}</span>
  <p class="title">{insight.title}</p>
  <p>{insight.detail}</p>
  {#if insight.action}<p class="action">{insight.action}</p>{/if}
</div>

<style>
  .note {
    margin: var(--space-3) 0;
    padding: var(--space-3) var(--space-4);
    border-left: 4px solid var(--warn);
    background: var(--surface);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    max-width: 80ch;
  }
  .note.risk {
    border-left-color: var(--bad);
  }
  .note.info {
    border-left-color: var(--line);
  }
  .tag {
    font-weight: 600;
    font-size: var(--t-sm);
    color: var(--warn);
  }
  .risk .tag {
    color: var(--bad);
  }
  .info .tag {
    color: var(--text-2);
  }
  p {
    margin: 2px 0 0;
  }
  .title {
    font-weight: 600;
  }
  .action {
    color: var(--text-2);
  }
</style>
