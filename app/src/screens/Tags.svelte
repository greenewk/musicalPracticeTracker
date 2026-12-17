<script lang="ts">
  import { api, errorText, type AttributeView, type Instrument, type Kind, type TagSummary } from "../lib/api";
  import { hours, relative } from "../lib/format";
  import { rank } from "../lib/fuzzy";
  import { store } from "../lib/store.svelte";
  import { kindSuggestions } from "../lib/kinds";
  import ClipList from "../components/ClipList.svelte";
  import type { ClipView } from "../lib/api";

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
  // Recordings of the selected tag, newest first.
  let clips = $state<ClipView[]>([]);
  $effect(() => {
    const id = selectedId;
    clips = [];
    if (id) api.clipsList(id).then((c) => { if (selectedId === id) clips = c; }).catch(() => {});
  });

  // Imported titles are all pieces; offer to fix the obvious techniques/concepts.
  let dismissedKinds = $state(localStorage.getItem("kindCleanupDismissed") === "1");
  let showKinds = $state(false);
  const suggestions = $derived(kindSuggestions(store.tags));
  let kindPicks = $state<Record<string, boolean>>({});
  async function applyKinds() {
    const picked = suggestions.filter((x) => kindPicks[x.tag.id] ?? true);
    await run(async () => {
      for (const x of picked) await api.tagUpdate(x.tag.id, { kind: x.kind });
    }, `Updated ${picked.length} tag${picked.length === 1 ? "" : "s"}.`);
    showKinds = false;
  }
  function dismissKinds() {
    localStorage.setItem("kindCleanupDismissed", "1");
    dismissedKinds = true;
  }

  const loadAttrs = async () => (attributes = await api.attributes());
  loadAttrs();

  const list = $derived.by(() => {
    let l = store.tags.filter(
      (t) => (showArchived || !t.archived) && (!instrument || !t.instrument || t.instrument === instrument) && (!kindFilter || t.kind === kindFilter),
    );
    const q = search.trim();
    if (q) l = rank(q, l, (t) => t.name);
    return l;
  });

  const selected = $derived(store.tags.find((t) => t.id === selectedId) ?? null);
  const valuesFor = (t: TagSummary, attr: string) => t.values.filter((v) => v.attribute === attr).map((v) => v.value).join(", ");

  const mergeOptions = $derived.by(() => {
    if (!selected || !mergeQuery.trim()) return [];
    return rank(mergeQuery, store.tags.filter((t) => t.id !== selected.id), (t) => t.name).slice(0, 6);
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
      else notice = "This tag is used in sessions or a focus, so it was archived instead of deleted.";
    });
  }
</script>

<div class="layout" class:withdetail={!!selected}>
  <div class="listcol">
    <div class="page-head">
      <h1>Tags</h1>
      <span class="spacer"></span>
      <button onclick={newTag}>+ New tag</button>
    </div>

    {#if suggestions.length && !dismissedKinds}
      <div class="banner kinds">
        {#if !showKinds}
          <span><strong>{suggestions.length} tags</strong> look like techniques or concepts but were imported as pieces, for example {[...new Set(suggestions.map((x) => x.tag.name))].slice(0, 3).join(", ")}.</span>
          <span class="spacer"></span>
          <button onclick={() => (showKinds = true)}>Review</button>
          <button class="ghost" onclick={dismissKinds}>Not now</button>
        {:else}
          <div class="kindlist">
            <p class="muted small">Techniques and concepts don't take a share of a part's time from the piece they're played with. Untick any that are really pieces.</p>
            <div class="kindgrid">
              {#each suggestions as x (x.tag.id)}
                <label class="check">
                  <input type="checkbox" checked={kindPicks[x.tag.id] ?? true} onchange={(e) => (kindPicks[x.tag.id] = e.currentTarget.checked)} />
                  <span class="dot {x.tag.instrument ?? "both"}"></span><span class="nm">{x.tag.name}</span><span class="kind-badge">{x.kind}</span>
                </label>
              {/each}
            </div>
            <div class="row"><button class="primary" onclick={applyKinds}>Update {suggestions.filter((x) => kindPicks[x.tag.id] ?? true).length} tags</button><button class="ghost" onclick={() => (showKinds = false)}>Cancel</button></div>
          </div>
        {/if}
      </div>
    {/if}

    <div class="row filters">
      <input class="search" placeholder="Search tags" bind:value={search} />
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
      <label class="check"><input type="checkbox" bind:checked={showArchived} /> Archived</label>
    </div>
    <table class="tags">
      <colgroup><col /><col class="c-artist" /><col class="c-key" /><col class="c-time" /><col class="c-sess wide" /><col class="c-last wide" /></colgroup>
      <thead><tr><th>Name</th><th>Artist</th><th>Key</th><th class="num">Time</th><th class="num wide">Sessions</th><th class="wide">Last played</th></tr></thead>
      <tbody>
        {#each list as t (t.id)}
          <tr class="clickable" class:selected={t.id === selectedId} onclick={() => select(t.id)}>
            <td><div class="name">
              <span class="dot {t.instrument ?? "both"}" title={t.instrument ?? "Both instruments"}></span>
              <span class="nm" class:archived={t.archived}>{t.name}</span>
              {#if t.kind !== "piece"}<span class="kind-badge">{t.kind}</span>{/if}
              {#if t.practice_only}<span class="kind-badge" title="Stays in this app, not synced to PersonalSite">app only</span>{/if}
              {#if t.archived}<span class="faint small">archived</span>{/if}
            </div></td>
            <td class="meta">{valuesFor(t, "Artist")}</td>
            <td class="meta short">{valuesFor(t, "Key")}</td>
            <td class="num">{hours(t.seconds)}</td>
            <td class="num wide muted">{t.sessions}</td>
            <td class="muted nowrap wide">{relative(t.last_practiced)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  {#if selected}
    <aside class="detail">
      <div class="row">
        <input class="name-in" value={selected.name} aria-label="Tag name" onchange={(e) => update({ name: e.currentTarget.value })} />
        <button class="ghost close" aria-label="Close" onclick={() => (selectedId = null)}>×</button>
      </div>
      <p class="faint small tnum">{hours(selected.seconds)} · {selected.sessions} sessions · last {relative(selected.last_practiced)}</p>
      <div class="grid">
        <span class="lbl">Kind</span>
        <select value={selected.kind} onchange={(e) => update({ kind: e.currentTarget.value as Kind })}>
          <option value="piece">Piece</option><option value="technique">Technique</option><option value="concept">Concept</option><option value="other">Other</option>
        </select>
        <span class="lbl">Instrument</span>
        <select value={selected.instrument ?? ""} onchange={(e) => update({ instrument: e.currentTarget.value as Instrument | "" })}>
          <option value="">Both</option><option value="guitar">Guitar</option><option value="piano">Piano</option>
        </select>
      </div>

      <hr class="divider" />
      <h3>Details</h3>
      <div class="grid">
        {#each attributes as a (a.id)}
          <span class="lbl">{a.name}</span>
          <div>
            <input list="vals-{a.id}" value={valuesFor(selected, a.name)} placeholder="Add {a.name.toLowerCase()}" onchange={(e) => setValues(a.name, e.currentTarget.value)} />
            <datalist id="vals-{a.id}">{#each a.values as v}<option value={v}></option>{/each}</datalist>
          </div>
        {/each}
      </div>
      <p class="faint small">Separate several values with commas, for example two artists.</p>
      <div class="row"><input class="small-in" placeholder="New detail, e.g. Capo" bind:value={newAttr} /><button onclick={addAttribute} disabled={!newAttr.trim()}>Add</button></div>

      {#if clips.length}
        <div class="block">
          <h3>Recordings</h3>
          <ClipList {clips} showDate />
        </div>
      {/if}

      <hr class="divider" />
      <label class="check"><input type="checkbox" checked={selected.practice_only} onchange={(e) => update({ practice_only: e.currentTarget.checked })} /> App only (don't sync to PersonalSite)</label>

      <div class="block">
        <h3>Merge into another tag</h3>
        <input placeholder="Find the tag to keep" bind:value={mergeQuery} />
        {#each mergeOptions as t (t.id)}
          <label class="check opt"><input type="radio" name="merge" value={t.id} bind:group={mergeTarget} /> {t.name} <span class="faint">· {t.sessions} sessions</span></label>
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
      {#if notice}<p class="muted small">{notice}</p>{/if}
      {#if error}<p class="error">{error}</p>{/if}
    </aside>
  {:else if notice}
    <p class="muted small floating">{notice}</p>
  {/if}
</div>

<style>
  .layout { display: flex; gap: 24px; align-items: flex-start; max-width: var(--page-w); }
  .layout.withdetail { max-width: calc(var(--page-w) + 340px); }
  .listcol { flex: 1; display: flex; flex-direction: column; gap: 16px; min-width: 0; }
  .filters { flex-wrap: wrap; gap: 8px; }
  .search { width: 220px; }
  .name { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nm.archived { color: var(--faint); }
  table.tags { table-layout: fixed; }
  .c-artist { width: 150px; }
  .c-key { width: 56px; }
  .c-time { width: 72px; }
  .c-sess { width: 84px; }
  .c-last { width: 112px; }
  .meta { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .withdetail .wide { display: none; }
  .detail { width: 320px; flex-shrink: 0; position: sticky; top: 40px; display: flex; flex-direction: column; gap: 12px;
    background: var(--surface); border: 1px solid var(--line); border-radius: 12px; padding: 16px; max-height: calc(100vh - 60px); overflow-y: auto; }
  .name-in { flex: 1; font-size: 17px; font-weight: 650; background: transparent; border-color: transparent; padding: 0 6px; margin-left: -6px; }
  .name-in:hover { border-color: var(--line); }
  .close { width: 28px; padding: 0; font-size: 18px; }
  .grid { display: grid; grid-template-columns: 84px 1fr; gap: 8px; align-items: center; }
  .grid input, .grid select { width: 100%; }
  .lbl { color: var(--muted); font-size: 13px; }
  .small-in { flex: 1; }
  .block { display: flex; flex-direction: column; gap: 8px; }
  .opt { font-size: 13px; color: var(--text); }
  .kinds { align-items: flex-start; }
  .kindlist { display: flex; flex-direction: column; gap: 12px; width: 100%; }
  .kindgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px 16px; }
  .kindgrid .check { color: var(--text); min-width: 0; }
  .floating { position: fixed; bottom: 16px; right: 24px; }
</style>
