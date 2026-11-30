<!-- Ctrl+K search across pages and every field value. Enter opens the top
     match; arrow keys move through results. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { pagesFor, pageById, type PageId } from "../lib/pages";
  import { searchIndex } from "../lib/fields";

  interface Hit {
    page: PageId;
    title: string;
    detail: string;
  }

  let query = $state("");
  let cursor = $state(0);
  let input: HTMLInputElement | undefined = $state();

  $effect(() => {
    if (app.searchOpen) {
      query = "";
      cursor = 0;
      queueMicrotask(() => input?.focus());
    }
  });

  const hits = $derived.by((): Hit[] => {
    const q = query.trim().toLowerCase();
    if (!q) return pagesFor(app.viewer).map((p) => ({ page: p.id, title: p.label, detail: p.blurb }));
    const pageHits = pagesFor(app.viewer).filter((p) => `${p.label} ${p.blurb}`.toLowerCase().includes(q)).map(
      (p) => ({ page: p.id, title: p.label, detail: p.blurb }),
    );
    const fieldHits = app.snapshot
      ? searchIndex(app.snapshot)
          .filter(({ field }) => `${field.label} ${field.value ?? ""}`.toLowerCase().includes(q))
          .map(({ page, field }) => ({
            page,
            title: `${field.label}: ${field.value ?? "Not reported"}`,
            detail: pageById(page).label,
          }))
      : [];
    return [...fieldHits, ...pageHits].slice(0, 12);
  });

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") app.searchOpen = false;
    else if (e.key === "ArrowDown") { cursor = Math.min(cursor + 1, hits.length - 1); e.preventDefault(); }
    else if (e.key === "ArrowUp") { cursor = Math.max(cursor - 1, 0); e.preventDefault(); }
    else if (e.key === "Enter" && hits[cursor]) app.go(hits[cursor].page);
  }
</script>

{#if app.searchOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" onclick={() => (app.searchOpen = false)}>
    <div class="panel" role="dialog" tabindex="-1" aria-modal="true" aria-label="Search" onclick={(e) => e.stopPropagation()}>
      <input
        bind:this={input}
        bind:value={query}
        oninput={() => (cursor = 0)}
        onkeydown={onKey}
        placeholder="Try “avx”, “bios” or “secure boot”"
        aria-label="Search"
      />
      <ul role="listbox">
        {#each hits as h, i (h.title + h.page)}
          <li role="option" aria-selected={i === cursor}>
            <button onclick={() => app.go(h.page)} onmouseenter={() => (cursor = i)}>
              <span class="t">{h.title}</span>
              <span class="d">{h.detail}</span>
            </button>
          </li>
        {:else}
          <li class="none">Nothing matches “{query}”. Try a part name, a value or a page.</li>
        {/each}
      </ul>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgb(4 14 22 / 0.55);
    display: grid;
    justify-items: center;
    align-items: start;
    padding-top: 12vh;
    z-index: 10;
  }
  .panel {
    width: min(640px, 92vw);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.35);
  }
  input {
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--t-lg);
    padding: var(--space-4) var(--space-5);
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--space-2);
    max-height: 55vh;
    overflow-y: auto;
  }
  button {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: var(--space-2) var(--space-3);
    background: none;
    border: 0;
    border-radius: var(--radius-sm);
    text-align: left;
    cursor: pointer;
  }
  li[aria-selected="true"] button {
    background: var(--surface-2);
    box-shadow: inset 3px 0 var(--accent);
  }
  .t {
    font-weight: 500;
  }
  .d {
    font-size: var(--t-xs);
    color: var(--text-2);
  }
  .none {
    padding: var(--space-4);
    color: var(--text-2);
  }
</style>
