<script lang="ts">
  import { api, errorText, type AttributeView, type Instrument, type Kind, type TagSummary } from "../lib/api";
  import { hours, relative } from "../lib/format";
  import { score } from "../lib/fuzzy";
  import { store } from "../lib/store.svelte";

  let search = $state("");
  let instrument = $state<Instrument | null>(null);
  let kindFilter = $state<Kind | "">("");
  let showArchived = $state(false);
  let selectedId = $state<string | null>(null);
  let attributes = $state<AttributeView[]>([]);
  let error = $state("");
  let notice = $state("");
  let newAttr = $state("");
  let mergeQuery = $state("");
  let mergeTarget = $state<string | null>(null);
  let confirmDelete = $state(false);

  const loadAttrs = async () => (attributes = await api.attributes());
  loadAttrs();

  const list = $derived.by(() => {
    let l = store.tags.filter(
      (t) => (showArchived || !t.archived) && (!instrument || !t.instrument || t.instrument === instrument) && (!kindFilter || t.kind === kindFilter),
    );
    const q = search.trim();
    if (q) l = l.map((t) => ({ t, s: score(q, t.name) })).filter((x) => x.s > 0).sort((a, b) => b.s - a.s).map((x) => x.t);
    return l;
  });

  const selected = $derived(store.tags.find((t) => t.id === selectedId) ?? null);
  const valuesFor = (t: TagSummary, attr: string) => t.values.filter((v) => v.attribute === attr).map((v) => v.value).join(", ");

  const mergeOptions = $derived.by(() => {
    if (!selected || !mergeQuery.trim()) return [];
    return store.tags
      .filter((t) => t.id !== selected.id)
      .map((t) => ({ t, s: score(mergeQuery, t.name) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .slice(0, 6)
      .map((x) => x.t);
  });

  async function run(f: () => Promise<unknown>, msg = "") {
    try {
      error = "";
      await f();
      notice = msg;
    } catch (e) {
      error = errorText(e);
    }
  }

  function select(id: string) {
    selectedId = id;
    mergeQuery = "";
    mergeTarget = null;
    confirmDelete = false;
    notice = "";
    error = "";
  }

  const update = (patch: Parameters<typeof api.tagUpdate>[1]) => selected && run(() => api.tagUpdate(selected.id, patch));
  const setValues = (attr: string, raw: string) =>
    selected && run(async () => { await api.tagSetValues(selected.id, attr, raw.split(",").map((s) => s.trim()).filter(Boolean)); await loadAttrs(); });

  async function addAttribute() {
    if (!newAttr.trim()) return;
    await run(async () => { await api.attributeCreate(newAttr.trim()); newAttr = ""; await loadAttrs(); });
  }

  async function newTag() {
    const name = search.trim() || "New tag";
    await run(async () => { const id = await api.tagCreate(name, instrument, "piece"); select(id); });
  }

  async function doMerge() {
    if (!selected || !mergeTarget) return;
    const keep = mergeTarget;
    const name = selected.name;
    await run(async () => { await api.tagMerge(keep, selected.id); select(keep); }, `Merged “${name}” into this tag.`);
  }

  async function del() {
    if (!selected) return;
    const id = selected.id;
    await run(async () => {
      const deleted = await api.tagDelete(id);
      if (deleted) selectedId = null;
      else notice = "This tag is used in sessions, so it was archived instead of deleted.";
    });
  }
</script>

<div class="layout">
  <div class="listcol">
    <div class="row">
      <h1>Tags</h1>
      <span class="spacer"></span>
      <button onclick={newTag}>+ New tag</button>
    </div>
    <div class="row filters">
      <input placeholder="Search" bind:value={search} />
      <select bind:value={instrument}>
        <option value={null}>All instruments</option>
        <option value="guitar">Guitar</option>
        <option value="piano">Piano</option>
      </select>
      <select bind:value={kindFilter}>
        <option value="">All kinds</option>
        <option value="piece">Pieces</option>
        <option value="technique">Techniques</option>
        <option value="concept">Concepts</option>
        <option value="other">Other</option>
      </select>
      <label class="row muted"><input type="checkbox" bind:checked={showArchived} /> Archived</label>
    </div>
    <table>
      <thead><tr><th>Name</th><th>Kind</th><th class="num">Sessions</th><th class="num">Time</th><th>Last</th></tr></thead>
      <tbody>
        {#each list as t (t.id)}
          <tr class="clickable" class:selected={t.id === selectedId} onclick={() => select(t.id)}>
            <td>{t.name}{#if t.archived} <span class="muted">(archived)</span>{/if}{#if t.practice_only} <span class="muted">· app only</span>{/if}</td>
            <td class="muted nowrap">{t.kind}{t.instrument ? ` · ${t.instrument}` : ""}</td>
            <td class="num">{t.sessions}</td>
            <td class="num">{hours(t.seconds)}</td>
            <td class="muted nowrap">{relative(t.last_practiced)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  {#if selected}
    <aside class="card detail">
      <input class="name" value={selected.name} onchange={(e) => update({ name: e.currentTarget.value })} />
      <div class="grid">
        <span class="muted">Kind</span>
        <select value={selected.kind} onchange={(e) => update({ kind: e.currentTarget.value as Kind })}>
          <option value="piece">Piece</option><option value="technique">Technique</option><option value="concept">Concept</option><option value="other">Other</option>
        </select>
        <span class="muted">Instrument</span>
        <select value={selected.instrument ?? ""} onchange={(e) => update({ instrument: e.currentTarget.value as Instrument | "" })}>
          <option value="">Both</option><option value="guitar">Guitar</option><option value="piano">Piano</option>
        </select>
        {#each attributes as a (a.id)}
          <span class="muted">{a.name}</span>
          <div>
            <input list="vals-{a.id}" value={valuesFor(selected, a.name)} placeholder="None" onchange={(e) => setValues(a.name, e.currentTarget.value)} />
            <datalist id="vals-{a.id}">{#each a.values as v}<option value={v}></option>{/each}</datalist>
          </div>
        {/each}
        <span></span>
        <div class="row"><input class="small-in" placeholder="New attribute (e.g. Capo)" bind:value={newAttr} /><button onclick={addAttribute}>Add</button></div>
      </div>
      <p class="muted hint">Separate several values with commas, for example two artists.</p>

      <label class="row"><input type="checkbox" checked={selected.practice_only} onchange={(e) => update({ practice_only: e.currentTarget.checked })} /> App only (don't sync to PersonalSite)</label>

      <div class="block">
        <h3>Merge into another tag</h3>
        <input placeholder="Find the tag to keep" bind:value={mergeQuery} />
        {#each mergeOptions as t (t.id)}
          <label class="row opt"><input type="radio" name="merge" value={t.id} bind:group={mergeTarget} /> {t.name} <span class="muted">· {t.sessions} sessions</span></label>
        {/each}
        {#if mergeTarget}
          <button onclick={doMerge}>Merge “{selected.name}” into “{store.tags.find((t) => t.id === mergeTarget)?.name}”</button>
        {/if}
      </div>

      <div class="row">
        <button onclick={() => update({ archived: !selected.archived })}>{selected.archived ? "Unarchive" : "Archive"}</button>
        {#if confirmDelete}
          <button class="danger" onclick={del}>Delete tag</button><button class="ghost" onclick={() => (confirmDelete = false)}>Keep</button>
        {:else}
          <button class="ghost danger" onclick={() => (confirmDelete = true)}>Delete…</button>
        {/if}
      </div>
      {#if notice}<p class="muted">{notice}</p>{/if}
      {#if error}<p class="error">{error}</p>{/if}
    </aside>
  {/if}
</div>

<style>
  .layout { display: flex; gap: 20px; align-items: flex-start; }
  .listcol { flex: 1; display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  .filters { flex-wrap: wrap; }
  .detail { width: 320px; flex-shrink: 0; position: sticky; top: 0; display: flex; flex-direction: column; gap: 12px; }
  .name { font-size: 17px; font-weight: 600; }
  .grid { display: grid; grid-template-columns: 90px 1fr; gap: 8px; align-items: center; }
  .grid input, .grid select { width: 100%; }
  .small-in { flex: 1; }
  .hint { font-size: 12px; margin: -4px 0 0; }
  .block { display: flex; flex-direction: column; gap: 6px; }
  .opt { font-size: 13px; }
</style>
