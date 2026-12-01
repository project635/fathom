<!-- Left navigation. Planned pages stay visible (so the map of the tool is
     honest) but are marked with the phase that delivers them. -->
<script lang="ts">
  import { pagesFor } from "../lib/pages";
  import { app } from "../lib/state.svelte";
  import { counts } from "../lib/insights";

  const c = $derived(app.snapshot ? counts(app.snapshot) : null);

  const groups = ["Overview", "Hardware", "Tests", "Reports", "Tools"] as const;
</script>

<nav class="rail" aria-label="Sections">
  <div class="brand">
    <svg viewBox="0 0 32 32" width="26" height="26" aria-hidden="true">
      <!-- A sounding: lead line descending through contour rings. -->
      <circle cx="16" cy="16" r="13" fill="none" stroke="currentColor" stroke-width="1.5" opacity=".45" />
      <circle cx="16" cy="16" r="8" fill="none" stroke="currentColor" stroke-width="1.5" opacity=".7" />
      <path d="M16 3v19" stroke="var(--accent)" stroke-width="2.2" stroke-linecap="round" />
      <circle cx="16" cy="24" r="3" fill="var(--accent)" />
    </svg>
    <span>Fathom</span>
  </div>

  {#each groups.filter((g) => pagesFor(app.viewer).some((p) => p.group === g)) as g}
    <div class="group">
      {#if g !== "Overview"}<h2>{g}</h2>{/if}
      <ul>
        {#each pagesFor(app.viewer).filter((p) => p.group === g) as p (p.id)}
          <li>
            <button
              class:active={app.page === p.id}
              aria-current={app.page === p.id ? "page" : undefined}
              onclick={() => app.go(p.id)}
            >
              <span>{p.label}</span>
              {#if p.phase}<span class="phase" title="Arrives in build phase {p.phase}">P{p.phase}</span>{/if}
              {#if p.id === "insights" && c && c.risk + c.watch > 0}
                <span class="count" class:risk={c.risk > 0} title="{c.risk} problems, {c.watch} worth checking">{c.risk + c.watch}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {/each}

  {#if app.info}
    <p class="ver">Version {app.info.version}</p>
  {/if}
</nav>

<style>
  .rail {
    width: var(--rail-w);
    flex: none;
    border-right: 1px solid var(--line);
    padding: var(--space-4) var(--space-3);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2) var(--space-2);
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text);
  }
  h2 {
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--text-2);
    padding: 0 var(--space-2) var(--space-1);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2);
    padding: 7px var(--space-2);
    background: none;
    border: 0;
    border-left: 3px solid transparent;
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    text-align: left;
    font-size: var(--t-sm);
    cursor: pointer;
  }
  button:hover {
    background: var(--surface);
  }
  button.active {
    background: var(--surface);
    border-left-color: var(--accent);
    font-weight: 600;
  }
  .phase {
    font-size: 0.7rem;
    color: var(--text-2);
    border: 1px solid var(--line);
    border-radius: 3px;
    padding: 0 4px;
  }
  .count {
    min-width: 1.6em;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--warn);
    color: #1b1300;
    font-size: 0.75rem;
    font-weight: 700;
    text-align: center;
  }
  .count.risk {
    background: var(--bad);
    color: #fff;
  }
  .ver {
    margin: auto 0 0;
    padding: 0 var(--space-2);
    font-size: var(--t-xs);
    color: var(--text-2);
  }
</style>
