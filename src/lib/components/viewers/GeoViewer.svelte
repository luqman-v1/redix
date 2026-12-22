<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";

  interface GeoMember {
    member: string;
    longitude: number;
    latitude: number;
    score: number;
  }

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  type GeoPage = { members: GeoMember[]; total: number };

  let members = $state<GeoMember[]>([]);
  let total = $state(0);
  let loadingMore = $state(false);
  let loadId = 0;

  async function load() {
    const id = ++loadId;
    loading = true;
    error = null;
    try {
      const page = await invoke<GeoPage>("get_geo_page", { connectionId, key, start: 0 });
      if (id !== loadId) return;
      members = page.members;
      total = page.total;
    } catch (e) {
      if (id === loadId) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (id === loadId) loading = false;
    }
  }

  async function loadMore() {
    if (loadingMore || members.length >= total) return;
    const id = loadId;
    loadingMore = true;
    try {
      const page = await invoke<GeoPage>("get_geo_page", { connectionId, key, start: members.length });
      if (id !== loadId) return;
      const seen = new Set(members.map((m) => m.member));
      members = [...members, ...page.members.filter((m) => !seen.has(m.member))];
      total = page.total;
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      loadingMore = false;
    }
  }

  $effect(() => {
    if (connectionId && key) {
      load();
    }
  });
</script>

<div class="viewer vw">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="vw-toolbar">
      <span class="vw-count">
        {#if members.length < total}
          {members.length.toLocaleString()} of {total.toLocaleString()} members
        {:else}
          {members.length} {members.length === 1 ? "member" : "members"}
        {/if}
      </span>
    </div>

    {#if members.length === 0}
      <div class="state-msg">No geo members found</div>
    {:else}
      <div class="vw-table-wrap">
        <table class="data-table vw-table">
          <thead>
            <tr>
              <th>Member</th>
              <th class="vw-col-num">Longitude</th>
              <th class="vw-col-num">Latitude</th>
              <th class="vw-col-num">Score</th>
            </tr>
          </thead>
          <tbody>
            {#each members as m (m.member)}
              <tr>
                <td><code>{m.member}</code></td>
                <td class="vw-col-num">{m.longitude.toFixed(6)}</td>
                <td class="vw-col-num">{m.latitude.toFixed(6)}</td>
                <td class="vw-col-num">{m.score.toFixed(2)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    {#if members.length < total}
      <div class="vw-more">
        <button class="btn btn-secondary" onclick={loadMore} disabled={loadingMore}>
          {loadingMore ? "Loading..." : "Load more members"}
        </button>
      </div>
    {/if}
  {/if}
</div>
