import { invoke } from "@tauri-apps/api/core";

export interface WatchItem {
  id: number;
  market: string;
  symbol: string;
  display_name?: string | null;
  sort_order: number;
  enabled: number;
}

export type QuoteStatus =
  | "fresh"
  | "stale"
  | "closed"
  | "loading"
  | "unsupported"
  | "invalid_symbol"
  | "error";

export interface Quote {
  market: string;
  symbol: string;
  name?: string | null;
  price?: number | null;
  change?: number | null;
  change_pct?: number | null;
  prev_close?: number | null;
  currency?: string | null;
  quote_time?: string | null;
  fetched_at: string;
  source: string;
  status: QuoteStatus;
}

export const api = {
  watchList: () => invoke<WatchItem[]>("watch_list"),
  watchAdd: (market: string, symbol: string, displayName?: string) =>
    invoke<number>("watch_add", { market, symbol, displayName }),
  watchRemove: (id: number) => invoke<void>("watch_remove", { id }),
  watchRename: (id: number, displayName?: string) =>
    invoke<void>("watch_rename", { id, displayName }),
  watchReorder: (ids: number[]) => invoke<void>("watch_reorder", { ids }),
  settingGet: (key: string) => invoke<string | null>("setting_get", { key }),
  settingSet: (key: string, value: string) =>
    invoke<void>("setting_set", { key, value }),
  fetchQuotes: (force?: boolean) => invoke<Quote[]>("fetch_quotes", { force: force ?? false }),
  openSettingsWindow: () => invoke<void>("open_settings_window"),
  minimizeWindow: () => invoke<void>("minimize_window"),
  toggleMaximizeWindow: () => invoke<void>("toggle_maximize_window"),
  getAlwaysOnTop: () => invoke<boolean>("get_always_on_top"),
  toggleAlwaysOnTop: () => invoke<boolean>("toggle_always_on_top"),
  closeWindow: () => invoke<void>("close_window"),
};
