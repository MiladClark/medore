<script lang="ts">
  // "Open link": paste the link of a movie or an episode, of a folder of
  // episodes on a download site, or of subtitles. Enter plays; several links
  // play one after another in natural order.
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { api } from "../lib/api";
  import { P } from "../lib/player.svelte";
  import { t } from "../lib/i18n.svelte";
  import { ui, toast, closeLinkDialog } from "../lib/ui.svelte";

  let text = $state(ui.link?.text ?? "");
  let busy = $state<null | "replace" | "append">(null);
  let error = $state("");
  let area: HTMLTextAreaElement;
  const playing = $derived(!P.idle && !!P.path);

  const messages: Record<string, string> = {
    "no-links": "No link found. Links start with http:// or https://.",
    "nothing-found": "There is nothing to play at this link.",
    "no-video": "Play a video first, then add the subtitle link to it.",
    "subtitle-failed": "The subtitle could not be downloaded. Check the link.",
  };

  async function go(mode: "replace" | "append") {
    if (busy) return;
    if (!text.trim()) {
      error = t(messages["no-links"]);
      area?.focus();
      return;
    }
    busy = mode;
    error = "";
    try {
      const r = await api.openLinks(text, mode);
      closeLinkDialog();
      if (r.media === 0) toast(t("Subtitle added"), { icon: "captions" });
      else if (mode === "append") toast(t("Added to queue"), { icon: "list-plus" });
    } catch (e) {
      error = t(messages[String(e)] ?? "This link could not be opened.");
      area?.focus();
    } finally {
      busy = null;
    }
  }

  function close() {
    if (!busy) closeLinkDialog();
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") close();
    else if (e.key === "Enter" && !e.shiftKey && (e.target as HTMLElement).tagName === "TEXTAREA") go("replace");
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  onMount(() => {
    area?.focus();
    area?.select();
  });
</script>

<div class="scrim" role="presentation" onclick={close}>
  <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="ol-title" tabindex="-1" onclick={(e) => e.stopPropagation()} ondblclick={(e) => e.stopPropagation()} onkeydown={keydown}>
    <header>
      <div class="ic"><Icon name="link" size={20} /></div>
      <div class="title" id="ol-title">{t("Open link")}</div>
      <button class="icon-btn" title={t("Close")} disabled={!!busy} onclick={close}><Icon name="x" size={18} /></button>
    </header>
    <p class="muted help">{t("Paste the link of a movie or an episode, or of a folder of episodes on a download site. Subtitle links can go with them. For several links, put each on its own line.")}</p>
    <textarea
      bind:this={area}
      bind:value={text}
      class="field area"
      class:bad={!!error}
      dir="ltr"
      rows="4"
      spellcheck="false"
      autocomplete="off"
      placeholder="https://"
      aria-label={t("Links")}
      aria-invalid={!!error}
      aria-describedby={error ? "ol-error" : undefined}
      readonly={!!busy}
      oninput={() => (error = "")}
    ></textarea>
    {#if error}<div class="error" id="ol-error" role="alert"><Icon name="triangle-alert" size={15} />{error}</div>{/if}
    <footer>
      {#if busy}
        <span class="muted working"><Icon name="loader-circle" size={15} class="spin" />{t("Opening…")}</span>
      {:else}
        <span class="hint">{t("Enter plays · Shift+Enter starts a new line")}</span>
      {/if}
      <div class="grow"></div>
      <button class="btn ghost" disabled={!!busy} onclick={close}>{t("Cancel")}</button>
      {#if playing}
        <button class="btn secondary" disabled={!!busy} onclick={() => go("append")}><Icon name="list-plus" size={16} />{t("Add to queue")}</button>
      {/if}
      <button class="btn primary" disabled={!!busy} onclick={() => go("replace")}><Icon name="play" size={15} fill />{t("Play")}</button>
    </footer>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 800;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
    animation: fade var(--t) var(--ease);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(580px, 92vw);
    max-height: 86vh;
    overflow-y: auto;
    padding: 18px 22px 20px;
    border-radius: var(--r-xl);
    background: var(--glass-strong);
    backdrop-filter: blur(28px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-pop);
    animation: pop var(--t) var(--ease);
  }
  @keyframes pop {
    from {
      transform: scale(0.97);
      opacity: 0;
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .ic {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }
  .title {
    flex: 1;
    font-size: 18px;
    font-weight: 600;
  }
  .help {
    margin: 0;
    font-size: 13px;
    line-height: 1.55;
  }
  .area {
    height: auto;
    min-height: 96px;
    padding: 10px 12px;
    resize: vertical;
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.5;
    white-space: pre;
    overflow-x: auto;
    color: var(--text-primary);
  }
  .area.bad {
    border-color: var(--danger);
  }
  .error {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--danger);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 2px;
  }
  .grow {
    flex: 1;
  }
  .hint {
    font-size: 12px;
    color: var(--text-disabled);
  }
  .working {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .working :global(.spin) {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
