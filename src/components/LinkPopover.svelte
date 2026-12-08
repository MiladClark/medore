<script lang="ts">
  import { onMount, tick } from "svelte";
  import Icon from "./Icon.svelte";
  import { api, isUrl, normalizeMediaUrl } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { toast } from "../lib/ui.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let inputEl: HTMLInputElement;
  let value = $state("");
  let error = $state("");
  let busy = $state(false);
  let autoFilled = $state(false);

  const normalized = $derived(normalizeMediaUrl(value));

  onMount(async () => {
    await tick();
    inputEl?.focus();
    // If the clipboard already holds a link, prefill and select it so Enter plays immediately.
    try {
      const clip = (await navigator.clipboard?.readText())?.trim();
      if (clip && !value && isUrl(clip) && normalizeMediaUrl(clip)) {
        value = clip;
        autoFilled = true;
        await tick();
        inputEl?.focus();
        inputEl?.select();
      }
    } catch {
      // Clipboard read may be unavailable without an explicit paste gesture.
    }
  });

  async function pasteFromClipboard() {
    try {
      const clip = (await navigator.clipboard?.readText())?.trim();
      if (clip) {
        value = clip;
        error = "";
        autoFilled = false;
        await tick();
        inputEl?.focus();
        inputEl?.setSelectionRange(value.length, value.length);
      }
    } catch {
      inputEl?.focus();
    }
  }

  function clear() {
    value = "";
    error = "";
    autoFilled = false;
    inputEl?.focus();
  }

  async function submit(mode: "replace" | "append" = "replace") {
    if (busy) return;
    const url = normalizeMediaUrl(value);
    if (!url) {
      error = t("Enter a valid link (e.g. https://…)");
      inputEl?.focus();
      return;
    }
    error = "";
    busy = true;
    try {
      await api.open([url], { mode });
      if (mode === "append") {
        toast(t("Added to queue"), { icon: "list-plus" });
      }
      onclose();
    } catch {
      error = t("Could not open this link");
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      submit(e.shiftKey ? "append" : "replace");
    }
  }

  function onPointerDown(e: PointerEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest(".link-popover, .link-trigger")) return;
    onclose();
  }
</script>

<svelte:window onpointerdown={onPointerDown} />

<div class="link-popover" role="dialog" aria-label={t("Open link")}>
  <div class="head">
    <div class="title">
      <Icon name="link" size={15} />
      <span>{t("Open link")}</span>
    </div>
    <button class="close" type="button" title={t("Close")} onclick={onclose}>
      <Icon name="x" size={15} />
    </button>
  </div>

  <div class="input-box" class:invalid={!!error}>
    <input
      bind:this={inputEl}
      type="url"
      dir="ltr"
      bind:value
      placeholder="https://example.com/video.mp4"
      spellcheck="false"
      autocomplete="off"
      disabled={busy}
      oninput={() => {
        error = "";
        autoFilled = false;
      }}
      {onkeydown}
    />
    {#if value}
      <button class="inline-icon" type="button" aria-label={t("Clear")} title={t("Clear")} onclick={clear} disabled={busy}>
        <Icon name="x" size={14} />
      </button>
    {:else}
      <button class="paste" type="button" onclick={pasteFromClipboard} disabled={busy}>
        {t("Paste")}
      </button>
    {/if}
  </div>

  {#if error}
    <div class="msg err">
      <Icon name="triangle-alert" size={13} />
      <span>{error}</span>
    </div>
  {:else}
    <div class="msg muted">
      {autoFilled ? t("Pasted from clipboard — press Enter to play") : t("Direct video, audio, playlist (.m3u8) or stream URL")}
    </div>
  {/if}

  <div class="foot">
    <button class="btn secondary sm" type="button" disabled={!normalized || busy} onclick={() => submit("append")}>
      <Icon name="list-plus" size={15} />{t("Add to queue")}
    </button>
    <button class="btn primary sm" type="button" disabled={!value.trim() || busy} onclick={() => submit("replace")}>
      {#if busy}
        <Icon name="loader-circle" size={15} class="spin" />
      {:else}
        <Icon name="play" size={14} />
      {/if}
      {t("Play")}
    </button>
  </div>
</div>

<style>
  .link-popover {
    position: absolute;
    top: calc(100% + 8px);
    inset-inline-end: 0;
    z-index: 600;
    width: min(440px, calc(100vw - 48px));
    padding: 14px 14px 12px;
    border-radius: var(--r-l);
    background: var(--glass-strong);
    backdrop-filter: blur(28px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    gap: 10px;
    transform-origin: top right;
    animation: pop var(--t) var(--ease);
  }
  :global([dir="rtl"]) .link-popover {
    transform-origin: top left;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.98);
    }
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text-primary);
  }
  .close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: var(--r-s);
    color: var(--text-secondary);
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
  .input-box {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 6px 0 12px;
    border-radius: var(--r-m);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    transition: border-color var(--t-fast) var(--ease), background var(--t-fast) var(--ease);
  }
  :global([dir="rtl"]) .input-box {
    padding: 0 12px 0 6px;
  }
  .input-box:hover {
    border-color: #474747;
  }
  .input-box:focus-within {
    border-color: var(--accent-primary);
    background: var(--bg-elevated);
  }
  .input-box.invalid {
    border-color: var(--danger);
  }
  .input-box input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: 0;
    color: var(--text-primary);
    font-size: 13px;
    text-align: left;
  }
  .input-box input::placeholder {
    color: var(--text-disabled);
  }
  .inline-icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: var(--r-s);
    color: var(--text-secondary);
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .inline-icon:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
  .paste {
    flex: none;
    height: 26px;
    padding: 0 10px;
    border-radius: var(--r-s);
    background: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 500;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .paste:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
  .msg {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    line-height: 1.4;
    padding: 0 2px;
  }
  .msg.err {
    color: var(--danger);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 2px;
  }
  .foot :global(.spin) {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
