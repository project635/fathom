<!-- One device or group on a page: a heading row (title, optional status on
     the right) above its content. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let {
    title,
    meta,
    status,
    tone = "neutral",
    children,
  }: {
    title: string;
    meta?: string | null;
    status?: string | null;
    tone?: "good" | "watch" | "risk" | "neutral";
    children: Snippet;
  } = $props();
</script>

<section>
  <header>
    <div>
      <h2>{title}</h2>
      {#if meta}<p class="meta">{meta}</p>{/if}
    </div>
    {#if status}<span class="status {tone}">{status}</span>{/if}
  </header>
  {@render children()}
</section>

<style>
  section {
    margin-top: var(--space-6);
    padding-top: var(--space-4);
    border-top: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-2);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
  }
  .meta {
    margin: 2px 0 0;
    color: var(--text-2);
  }
  .status {
    flex: none;
    font-weight: 600;
    font-size: var(--t-sm);
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
  }
  .status.good {
    color: var(--good);
    border-color: var(--good);
  }
  .status.watch {
    color: var(--warn);
    border-color: var(--warn);
  }
  .status.risk {
    color: var(--bad);
    border-color: var(--bad);
  }
</style>
