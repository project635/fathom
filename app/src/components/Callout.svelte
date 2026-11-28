<!-- A finding worth acting on. `risk` uses the error color, `watch` the
     warning color; the left rule carries the meaning, the text explains it. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { level = "watch", children }: { level?: "watch" | "risk"; children: Snippet } = $props();
</script>

<div class="callout {level}" role="note">
  <span class="tag">{level === "risk" ? "Problem" : "Worth checking"}</span>
  <p>{@render children()}</p>
</div>

<style>
  .callout {
    margin: var(--space-3) 0;
    padding: var(--space-3) var(--space-4);
    border-left: 4px solid var(--warn);
    background: var(--surface);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    max-width: 80ch;
  }
  .callout.risk {
    border-left-color: var(--bad);
  }
  .tag {
    display: block;
    font-weight: 600;
    font-size: var(--t-sm);
    color: var(--warn);
  }
  .risk .tag {
    color: var(--bad);
  }
  p {
    margin: 2px 0 0;
  }
</style>
