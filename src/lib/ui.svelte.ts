// Interface state shared by components: toasts, menus, navigation.

export interface MenuItem {
  label?: string;
  icon?: string;
  hint?: string; // shortcut or value shown on the trailing side
  checked?: boolean;
  radio?: boolean;
  disabled?: boolean;
  danger?: boolean;
  separator?: boolean;
  header?: string;
  submenu?: MenuItem[] | (() => MenuItem[]);
  onSelect?: () => void;
  keepOpen?: boolean;
}

export type MenuSource = MenuItem[] | (() => MenuItem[]);

export interface MenuRequest {
  items: MenuSource;
  x: number;
  y: number;
  anchor?: DOMRect;
  align?: "start" | "end" | "center";
  above?: boolean;
  minWidth?: number;
  id: number;
}

export interface Toast {
  id: number;
  text: string;
  icon?: string;
  action?: { label: string; run: () => void };
  ms: number;
}

export const ui = $state({
  menu: null as MenuRequest | null,
  toasts: [] as Toast[],
  /** The "Open link" dialog, with the text it starts with. */
  link: null as null | { text: string },
});

let seq = 1;

export function openMenu(items: MenuSource, at: { x: number; y: number } | { anchor: DOMRect; align?: "start" | "end" | "center"; above?: boolean }, minWidth?: number) {
  if ("anchor" in at) {
    ui.menu = { items, x: 0, y: 0, anchor: at.anchor, align: at.align ?? "start", above: at.above, minWidth, id: seq++ };
  } else {
    ui.menu = { items, x: at.x, y: at.y, minWidth, id: seq++ };
  }
}

export function closeMenu() {
  ui.menu = null;
}

export function toast(text: string, opts: { icon?: string; action?: Toast["action"]; ms?: number } = {}) {
  const t: Toast = { id: seq++, text, icon: opts.icon, action: opts.action, ms: opts.ms ?? 3200 };
  ui.toasts = [...ui.toasts.slice(-2), t];
  setTimeout(() => dismissToast(t.id), t.ms);
}

export function dismissToast(id: number) {
  ui.toasts = ui.toasts.filter((t) => t.id !== id);
}

// ---- links ------------------------------------------------------------------------

export function openLinkDialog(text = "") {
  closeMenu();
  ui.link = { text };
}

export function closeLinkDialog() {
  ui.link = null;
}

/** Whether pasted text holds a link worth opening. */
export function hasLink(text: string | null | undefined): boolean {
  return !!text && /(?:^|[^a-z0-9])(?:(?:https?|ftp|rtmps?|rtsps?|rtp|srt|udp|mmsh?):\/\/|www\.)[^\s]/i.test(text);
}

export async function copyText(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.cssText = "position:fixed;opacity:0;pointer-events:none";
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
  toast(done, { icon: "check" });
}
