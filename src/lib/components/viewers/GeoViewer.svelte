<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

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
  let members = $state<GeoMember[]>([]);

  async function load() {
    loading = true;
    error = null;
    try {
      members = await invoke<GeoMember[]>("get_geo_members", { connectionId, key });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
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
      <span class="vw-count">{members.length} {members.length === 1 ? "member" : "members"}</span>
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
  {/if}
</div>
