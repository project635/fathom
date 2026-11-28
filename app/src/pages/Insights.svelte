<!-- Every finding in one place, most serious first. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { app } from "../lib/state.svelte";
  import { pageById, type PageId } from "../lib/pages";
  import { counts } from "../lib/insights";
  import PageHead from "../components/PageHead.svelte";
  import InsightNote from "../components/InsightNote.svelte";

  let { s }: { s: Snapshot } = $props();
  const c = $derived(counts(s));
  const sections = [
    { sev: "risk", title: "Problems" },
    { sev: "watch", title: "Worth checking" },
    { sev: "info", title: "Good to know" },
  ] as const;
  const label = (p: string) => {
    try {
      return pageById(p as PageId).label;
    } catch {
      return p;
    }
  };
</script>

<PageHead
  title="Insights"
  sub="What Fathom found when it read this computer: memory, graphics, drives, USB, power, firmware, sensors and the hardware error log."
/>

{#if s.insights.length === 0}
  <p class="empty-state">No problems found.</p>
{/if}

{#each sections as sec}
  {@const list = s.insights.filter((i) => i.severity === sec.sev)}
  {#if list.length}
    <section>
      <h2>{sec.title} <span class="n">{list.length}</span></h2>
      {#each list as i (i.id)}
        <div class="item">
          <InsightNote insight={i} />
          <button class="go" onclick={() => app.go(i.page as PageId)}>Open {label(i.page)}</button>
        </div>
      {/each}
    </section>
  {/if}
{/each}

{#if s.kernel_events == null && s.source === "live"}
  <p class="dim">The hardware error log needs the Fathom service, so those checks were skipped.</p>
{/if}

<p class="recheck">
  <button onclick={() => app.load()}>Check again</button>
  <span class="dim">Reads the hardware again and reruns every check. {c.risk + c.watch + c.info} findings now.</span>
</p>

<style>
  section {
    margin-top: var(--space-5);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
  }
  .n {
    color: var(--text-2);
    font-size: var(--t-md);
  }
  .item {
    display: flex;
    align-items: flex-start;
    gap: var(--space-4);
  }
  .item :global(.note) {
    flex: 1;
  }
  .go {
    flex: none;
    margin-top: var(--space-4);
    background: none;
    border: 0;
    color: var(--accent);
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .dim {
    color: var(--text-2);
  }
  .recheck {
    margin-top: var(--space-6);
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .recheck button {
    padding: 9px 16px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
  }
</style>
